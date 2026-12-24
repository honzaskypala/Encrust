use core_geometry::{Quat, Scalar, Transform, Vec3};
use core_supports::{Landing, SupportPoint, SupportTree, TreeNode};
use printer_profiles::Raft;
use scene_lychee::{End, Model, Support};

use super::groups::{Groups, LEAST_MM};

/// Two joints nearer than this are one, mm: a strut any shorter is not meshed.
const SAME_JOINT_MM: Scalar = 0.01;

/// How far over the foot or the raft a trunk's lowest joint is, mm: a trunk is meshed down from
/// it, and one joined any lower has no way down.
const OVER_FOOTING_MM: Scalar = 0.2;

/// How far under the top of a trunk a branch may join and be of one tree with it, mm. A trunk is
/// braced up to its lowest branch, so one lower stands on it as a support of its own (ADR 0431).
const NEAR_TOP_MM: Scalar = 5.0;

/// One model's supports as Encrust holds them, in the model's own space.
#[derive(Debug, Default)]
pub(super) struct Stood {
    pub trees: Vec<SupportTree>,
    /// Contacts whose support stood on something left out, for Encrust to grow again.
    pub points: Vec<SupportPoint>,
    /// The braces, which stand on supports at both ends.
    pub left_out: usize,
}

/// Every support of a model standing at `transform` over `raft`, each trunk with the branches near
/// its top as one tree and those further down as trees standing on it.
pub(super) fn stand(model: &Model, transform: Transform, raft: Raft, groups: &Groups) -> Stood {
    let supports = &model.supports;
    let Some(inverse) = transform.inverse_matrix() else {
        return Stood::default();
    };
    let space = Space {
        transform,
        yaw: Quat::from_rotation_z(model.rotation_deg.z.to_radians()),
    };
    let runs: Vec<Option<Run>> = supports.iter().map(|support| space.run(support)).collect();
    let mut riders = vec![Vec::new(); supports.len()];
    for (rider, support) in supports.iter().enumerate() {
        if let (End::Support { host, .. }, Some(_)) = (support.lower, &runs[rider]) {
            riders[host].push(rider);
        }
    }

    let forest = Forest {
        supports,
        runs: &runs,
        riders: &riders,
        groups,
        raft,
    };
    let mut stood = Stood::default();
    let mut placed = vec![false; supports.len()];
    for (root, run) in runs.iter().enumerate() {
        let Some(landing) = run.as_ref().and_then(|run| run.landing) else {
            continue;
        };
        let Some(tree) = forest.tree(root, landing, &mut placed) else {
            continue;
        };
        stood.trees.push(tree.moved(inverse));
        for &rider in &riders[root] {
            let seat = forest.seat_apart(root, rider);
            let tree = seat.and_then(|seat| forest.tree(rider, seat, &mut placed));
            stood.trees.extend(tree.map(|tree| tree.moved(inverse)));
        }
    }
    for (at, support) in supports.iter().enumerate().filter(|(at, _)| !placed[*at]) {
        match (&runs[at], support.upper) {
            (Some(_), End::Model { at, .. }) => {
                let group = groups.number(support);
                stood.points.push(SupportPoint::new(at).in_group(group));
            }
            _ => stood.left_out += 1,
        }
    }
    stood
}

/// The axis of one support in plate coordinates, bottom up, and what its bottom rests on where
/// that is not another support.
struct Run {
    points: Vec<Vec3>,
    landing: Option<Landing>,
}

/// Whether `support` holds up another from the plate and no model, as Encrust's buttresses do.
pub(super) fn is_buttress(support: &Support) -> bool {
    matches!(
        (support.upper, support.lower),
        (End::Support { .. }, End::Plate { .. })
    )
}

/// How a model's supports are carried onto the plate.
struct Space {
    transform: Transform,
    /// The turn about z alone: feet are stored in a frame the model's other turns are done in.
    yaw: Quat,
}

impl Space {
    /// A point of the model, and the end of a head `head_mm` long standing on it.
    fn head(&self, at: Vec3, normal: Vec3, head_mm: Scalar) -> [Vec3; 2] {
        let contact = self.transform.to_matrix().transform_point3(at);
        let out = (self.transform.normal_matrix() * normal).normalize_or_zero();
        [contact, contact + out * head_mm]
    }

    /// The axis of `support`, or `None` for a brace.
    fn run(&self, support: &Support) -> Option<Run> {
        let (at, normal, head_mm) = match support.upper {
            End::Model {
                at,
                normal,
                head_mm,
            } => (at, normal, head_mm),
            End::Support {
                at,
                normal,
                head_mm,
                ..
            } if is_buttress(support) => (at, normal, head_mm),
            _ => return None,
        };
        let [tip, neck] = self.head(at, normal, head_mm);
        let (bottom, landing) = match support.lower {
            End::Plate { at, column_mm } => {
                let foot = (self.yaw * at + self.transform.translation).with_z(0.0);
                let landing = Landing {
                    on_model: false,
                    ..Landing::on_part(foot)
                };
                ([foot, foot + Vec3::Z * column_mm], Some(landing))
            }
            End::Model {
                at,
                normal,
                head_mm,
            } => {
                let ends = self.head(at, normal, head_mm);
                (ends, Some(Landing::on_part(ends[0])))
            }
            End::Support {
                at,
                normal,
                head_mm,
                ..
            } => (self.head(at, normal, head_mm), None),
            End::Lost => ([neck; 2], None),
        };
        let [low, knee] = bottom;
        let straight = |end: Vec3, head: Vec3, other: Vec3| {
            let head_mm = head.distance(end).min(other.distance(end) / 2.0);
            end + (other - end).normalize_or_zero() * head_mm
        };
        let bends = if support.mini {
            [straight(low, knee, tip), straight(tip, neck, low)]
        } else {
            [knee, neck]
        };
        Some(Run {
            points: vec![low, bends[0], bends[1], tip],
            landing,
        })
    }
}

/// A model's supports, ready to be put together into trees.
struct Forest<'a> {
    supports: &'a [Support],
    runs: &'a [Option<Run>],
    /// Which supports stand on each.
    riders: &'a [Vec<usize>],
    groups: &'a Groups,
    raft: Raft,
}

impl Forest<'_> {
    /// The support `root` with everything standing on it, marked in `placed`.
    fn tree(&self, root: usize, landing: Landing, placed: &mut [bool]) -> Option<SupportTree> {
        // A contact down in the footing leaves a trunk no way to run; Encrust stands one there itself.
        let run = self.runs[root].as_ref()?;
        if run.points.last()?.z < self.least_z(root, run) {
            return None;
        }
        let group = self.groups.number(&self.supports[root]);
        let mut nodes = Vec::new();
        let mut limbs = vec![root];
        // Ends: a support stands on one other at most, so each is reached once from the root.
        let mut next = vec![(root, None)];
        while let Some((limb, below)) = next.pop() {
            let riders = self.limb(limb, below, group, &mut nodes);
            limbs.extend(riders.iter().map(|(rider, _)| *rider));
            next.extend(riders.into_iter().map(|(rider, node)| (rider, Some(node))));
        }
        let tree = SupportTree::standing(nodes, 0, landing, group)?;
        for limb in limbs {
            placed[limb] = true;
        }
        Some(tree)
    }

    /// Adds the joints of `limb` to `nodes`, bottom up from the node `below` it, and answers
    /// each support standing on it with the node it stands on.
    fn limb(
        &self,
        limb: usize,
        below: Option<usize>,
        trunk: u16,
        nodes: &mut Vec<TreeNode>,
    ) -> Vec<(usize, usize)> {
        let Some(run) = &self.runs[limb] else {
            return Vec::new();
        };
        let support = &self.supports[limb];
        let radius_mm = support.pillar_diameter_mm.max(LEAST_MM) / 2.0;
        let column_mm = matches!(support.lower, End::Plate { .. })
            .then(|| run.length_to(run.trunk_top()) + SAME_JOINT_MM);
        let mut at = below;
        let mut riders = Vec::new();
        for (along_mm, position, rider) in self.joints(limb, run) {
            let on_column = column_mm.is_some_and(|column_mm| along_mm <= column_mm);
            let radius_mm = if on_column {
                support.column_diameter_mm.max(LEAST_MM) / 2.0
            } else {
                radius_mm
            };
            let here = at.filter(|node| nodes[*node].position.distance(position) < SAME_JOINT_MM);
            let node = here.unwrap_or_else(|| {
                nodes.push(TreeNode {
                    position,
                    radius_mm,
                    parent: at,
                    point: None,
                    head: None,
                });
                nodes.len() - 1
            });
            at = Some(node);
            riders.extend(rider.map(|rider| (rider, node)));
        }
        let group = self.groups.number(support);
        nodes.push(TreeNode {
            position: run.points[run.points.len() - 1],
            radius_mm,
            parent: at,
            // Told apart by it, and past every contact the model lists.
            point: (!is_buttress(support)).then_some(self.supports.len() + limb),
            head: (group != trunk).then_some(group),
        });
        riders
    }

    /// Where on the trunk `limb` the support `rider` stands apart from its tree, if it does.
    fn seat_apart(&self, limb: usize, rider: usize) -> Option<Landing> {
        let trunk = self.runs[limb].as_ref()?;
        trunk.landing.filter(|landing| !landing.on_model)?;
        let foot = *self.runs[rider].as_ref()?.points.first()?;
        let (seat, up_mm) = trunk.nearest(foot);
        if up_mm > trunk.length_to(trunk.trunk_top()) - NEAR_TOP_MM {
            return None;
        }
        Some(Landing {
            on_support: true,
            ..Landing::on_part(seat.with_z(seat.z.max(self.least_z(limb, trunk))))
        })
    }

    /// How low a joint of `limb` may be: anywhere but on a trunk, which clears its footing.
    fn least_z(&self, limb: usize, run: &Run) -> Scalar {
        if run.landing.is_none_or(|landing| landing.on_model) {
            return Scalar::NEG_INFINITY;
        }
        self.groups.footing_mm(&self.supports[limb], self.raft) + OVER_FOOTING_MM
    }

    /// The joints of `limb` between what it stands on and its tip, bottom up, with how far along it
    /// each is, mm: its own bends, and where each of its riders stands.
    fn joints(&self, limb: usize, run: &Run) -> Vec<(Scalar, Vec3, Option<usize>)> {
        let mut joints = Vec::new();
        let least_z = self.least_z(limb, run);
        let first = run.trunk_top();
        for (index, bend) in (run.points.iter().enumerate())
            .take(run.points.len() - 1)
            .skip(first)
            .filter(|(_, bend)| bend.z >= least_z)
        {
            joints.push((run.length_to(index), *bend, None));
        }
        let near_top = |rider: &&usize| self.seat_apart(limb, **rider).is_none();
        for &rider in self.riders[limb].iter().filter(near_top) {
            let Some(foot) = self.runs[rider].as_ref().map(|rider| rider.points[0]) else {
                continue;
            };
            // On the axis, which a foot is stored up to a tenth of a millimetre off.
            let (on_axis, along_mm) = run.nearest(foot);
            let joint = on_axis.with_z(on_axis.z.max(least_z));
            joints.push((along_mm, joint, Some(rider)));
        }
        joints.sort_by(|a, b| a.0.total_cmp(&b.0));
        joints
    }
}

impl Run {
    /// Which of its points is the top of its trunk: the highest it comes straight down from, or
    /// its first bend.
    fn trunk_top(&self) -> usize {
        let foot = self.points[0];
        let bends = &self.points[1..self.points.len() - 1];
        let plumb = (bends.iter().zip(&self.points))
            .take_while(|(bend, under)| {
                bend.z >= under.z && bend.with_z(foot.z).distance(foot) < SAME_JOINT_MM
            })
            .count();
        plumb.max(1)
    }

    /// How far along the axis its point `index` is, mm.
    fn length_to(&self, index: usize) -> Scalar {
        (self.points[..=index].windows(2))
            .map(|ends| ends[0].distance(ends[1]))
            .sum()
    }

    /// The point of the axis nearest `to`, and how far along it that is, mm.
    fn nearest(&self, to: Vec3) -> (Vec3, Scalar) {
        let mut nearest = (Scalar::INFINITY, self.points[0], 0.0);
        let mut behind = 0.0;
        for ends in self.points.windows(2) {
            let (from, run) = (ends[0], ends[1] - ends[0]);
            let length = run.length();
            let share = (to - from).dot(run) / run.length_squared().max(Scalar::MIN_POSITIVE);
            let share = share.clamp(0.0, 1.0);
            let at = from + run * share;
            if at.distance(to) < nearest.0 {
                nearest = (at.distance(to), at, behind + length * share);
            }
            behind += length;
        }
        (nearest.1, nearest.2)
    }
}
