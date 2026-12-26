use std::collections::BTreeMap;

use core_geometry::{Bvh, FastMap, Mesh, Ray, Scalar, Vec3};
use core_supports::{Landing, SupportPoint, SupportTree, TreeNode};
use printer_profiles::Raft;
use scene_chitubox::{Part, PartKind, Supports};

use super::feet::Feet;
use super::frame::{Frame, SAME_JOINT_MM, Way};
use super::groups::{Groups, Sizes, hundredths};

/// How much further out than it was asked to go in the surface over a contact may be, mm.
const SURFACE_WITHIN_MM: Scalar = 0.5;
/// How deep a contact may be drawn that says less, mm: the deepest a profile takes.
const DEEPEST_MM: Scalar = 1.0;

/// How far under the top of a trunk a branch may join and be of one tree with it, mm. A trunk is
/// braced up to its lowest branch, so one lower stands on it as a support of its own (ADR 0431).
const NEAR_TOP_MM: Scalar = 5.0;

/// A model's supports before the project's groups have numbers, in the model's own space.
#[derive(Default)]
pub(super) struct Standing {
    trees: Vec<Tree>,
    /// Contacts whose support comes down to nothing, for Encrust to grow again.
    loose: Vec<Contact>,
    /// How thick each pillar no contact comes down by is, mm.
    pub left_out_mm: Vec<Scalar>,
}

/// Where a support meets the model, and the sizes it was made with.
#[derive(Clone, Copy)]
pub(super) struct Contact {
    pub at: Vec3,
    pub sizes: Sizes,
    /// How long its cone is.
    pub head_mm: Scalar,
}

/// One support: its joints, those of them that are contacts, and what it stands on.
pub(super) struct Tree {
    pub nodes: Vec<TreeNode>,
    pub tips: Vec<(usize, Contact)>,
    pub landing: Landing,
    /// The sizes of one that has no tip to have them from.
    pub prop: Option<Sizes>,
}

impl Standing {
    pub(super) fn of(supports: &Supports, mesh: &Mesh, plate_z: Scalar, raft: Raft) -> Self {
        if supports.parts.is_empty() {
            return Self::default();
        }
        let frame = Frame::of(&supports.parts);
        let feet = Feet::of(&supports.parts, plate_z, raft);
        let ways = frame.ways_down(&feet.grounds(&frame));
        let builder = Builder {
            balls: balls(&supports.parts, &frame),
            bvh: Bvh::build(mesh),
            frame: &frame,
            ways: &ways,
            feet,
        };
        builder.standing()
    }

    pub(super) fn contacts(&self) -> impl Iterator<Item = &Contact> {
        let stood = self.trees.iter().flat_map(|tree| &tree.tips);
        stood.map(|(_, contact)| contact).chain(&self.loose)
    }

    /// The supports and the points to grow one at, in the `groups` their sizes became.
    pub(super) fn numbered(self, groups: &Groups) -> (Vec<SupportTree>, Vec<SupportPoint>) {
        let trees = (self.trees.into_iter())
            .filter_map(|mut tree| {
                let tip = tree.tips.first().map(|(_, contact)| contact.sizes);
                let trunk = groups.number(&tip.or(tree.prop)?);
                for (node, contact) in &tree.tips {
                    let group = groups.number(&contact.sizes);
                    tree.nodes[*node].head = (group != trunk).then_some(group);
                }
                SupportTree::standing(tree.nodes, 0, tree.landing, trunk)
            })
            .collect();
        let points = (self.loose.iter())
            .map(|contact| SupportPoint::new(contact.at).in_group(groups.number(&contact.sizes)))
            .collect();
        (trees, points)
    }
}

/// How wide the ball at a contact is, by the joint, mm.
fn balls(parts: &[Part], frame: &Frame) -> FastMap<usize, Scalar> {
    (parts.iter().filter(|part| part.kind == PartKind::Ball))
        .filter_map(|ball| {
            let joint = frame.near(ball.ends[0].midpoint(ball.ends[1]), true)?;
            Some((joint, ball.radii_mm[0]))
        })
        .collect()
}

/// What a support holds the model with.
struct Tip {
    /// The joint that is the contact.
    joint: usize,
    contact: Contact,
}

pub(super) struct Builder<'a> {
    pub frame: &'a Frame,
    ways: &'a [Way],
    balls: FastMap<usize, Scalar>,
    bvh: Bvh,
    pub feet: Feet,
}

impl Builder<'_> {
    fn standing(&self) -> Standing {
        let mut standing = Standing::default();
        let mut used = vec![false; self.frame.struts.len()];
        let mut rooted: BTreeMap<usize, Vec<Tip>> = BTreeMap::new();
        for (strut, tip) in self.tips() {
            match self.root(tip, &mut used) {
                Some((root, lowest)) => {
                    let contact = self.contact(strut, tip, lowest, Some(root));
                    let tip = Tip {
                        joint: tip,
                        contact,
                    };
                    rooted.entry(root).or_default().push(tip);
                }
                None => (standing.loose).push(self.contact(strut, tip, strut, None)),
            }
        }
        for (root, mut tips) in rooted {
            if !self.frame.joints[root].is_contact {
                let least_z = self.feet.least_z(&tips[0].contact.sizes) + SAME_JOINT_MM;
                let sunk = tips.extract_if(.., |tip| tip.contact.at.z < least_z);
                standing.loose.extend(sunk.map(|tip| tip.contact));
            }
            if !tips.is_empty() {
                standing.trees.extend(self.trees(root, &tips));
            }
        }
        let props = self.props(&standing.trees, &mut used);
        standing.trees.extend(props);
        standing.left_out_mm = (self.frame.struts.iter().zip(used))
            .filter(|(strut, used)| !used && strut.leans())
            .map(|(strut, _)| strut.radius_mm() * 2.0)
            .collect();
        standing
    }

    /// Every strut that holds the model, with its joint there.
    fn tips(&self) -> impl Iterator<Item = (usize, usize)> {
        (self.frame.struts.iter().enumerate()).filter_map(|(at, strut)| {
            let [first, second] = strut.ends;
            match strut.part.kind {
                PartKind::Twig if self.ways[first] == Way::Ground => Some((at, second)),
                PartKind::Tip | PartKind::Twig => Some((at, first)),
                _ => None,
            }
        })
    }

    /// What `tip` comes down to and the last strut on the way, all of which are then `used`.
    fn root(&self, tip: usize, used: &mut [bool]) -> Option<(usize, usize)> {
        let mut joint = tip;
        let mut lowest = None;
        loop {
            match self.ways[joint] {
                Way::Nowhere => return None,
                Way::Ground => return Some((joint, lowest?)),
                Way::Down { to, strut } => {
                    used[strut] = true;
                    lowest = Some(strut);
                    joint = to;
                }
            }
        }
    }

    /// The contact of `strut` at its joint `tip`, of a support whose `lowest` strut is its trunk
    /// and stands on `root`.
    fn contact(&self, strut: usize, tip: usize, lowest: usize, root: Option<usize>) -> Contact {
        let part = &self.frame.struts[strut].part;
        let ball_mm = self.balls.get(&tip).copied();
        let at = self.surface(strut, tip);
        let depth_mm = if part.depth_mm > 0.0 {
            part.depth_mm
        } else {
            // To a tenth, so that contacts of one preset stay in one group.
            let drawn_mm = self.frame.joints[tip].at.distance(at) + ball_mm.unwrap_or(0.0);
            (drawn_mm * 10.0).round() / 10.0
        };
        let pillar = hundredths(self.frame.struts[lowest].radius_mm() * 2.0);
        let root = root.map(|root| &self.frame.joints[root]);
        let foot = root
            .filter(|root| !root.is_contact)
            .map_or(self.feet.commonest, |root| self.feet.under(root.at));
        let contact = hundredths(ball_mm.unwrap_or(part.radii_mm[0]) * 2.0);
        let cone = part.radii_mm.map(|radius_mm| hundredths(radius_mm * 2.0));
        Contact {
            at,
            sizes: Sizes {
                contact,
                contact_depth: hundredths(depth_mm),
                has_ball: ball_mm.is_some(),
                cone: if cone[0] < contact {
                    cone
                } else {
                    [contact; 2]
                },
                pillar,
                flare: self.feet.flared.get(&pillar).copied().unwrap_or(pillar),
                foot,
            },
            head_mm: part.ends[0].distance(part.ends[1]),
        }
    }

    /// Where `strut` goes into the model at its joint `tip`, which is deeper; that joint itself
    /// where no surface is near.
    fn surface(&self, strut: usize, tip: usize) -> Vec3 {
        let strut = &self.frame.struts[strut];
        let [first, second] = strut.part.ends;
        let (inside, out) = if strut.ends[0] == tip {
            (first, second)
        } else {
            (second, first)
        };
        let reach_mm = (strut.part.depth_mm + SURFACE_WITHIN_MM).min(inside.distance(out));
        let outward = (out - inside).normalize_or_zero();
        let from = inside + outward * reach_mm;
        let ray = Ray::new(from, inside - from);
        if let Some(hit) = self.bvh.raycast_within(&ray, reach_mm) {
            return ray.at(hit.t);
        }
        // Drawn deeper than that, it is under the first surface on its way out.
        let ray = Ray::new(inside, outward);
        let deepest_mm = DEEPEST_MM.min(inside.distance(out));
        (self.bvh.raycast_within(&ray, deepest_mm)).map_or(inside, |hit| ray.at(hit.t))
    }

    /// The joints right over each joint that `tips` come down by.
    fn held_up(&self, tips: &[Tip]) -> FastMap<usize, Vec<usize>> {
        let mut over: FastMap<usize, Vec<usize>> = FastMap::default();
        for tip in tips {
            let mut joint = tip.joint;
            while let Way::Down { to, .. } = self.ways[joint] {
                let above = over.entry(to).or_default();
                above.push(joint);
                // The way down from a joint that already held something is known.
                if above.len() > 1 {
                    break;
                }
                joint = to;
            }
        }
        over
    }

    /// The support that holds `tips` up from `root`, and those that stand low on its trunk.
    fn trees(&self, root: usize, tips: &[Tip]) -> Vec<Tree> {
        let foot = self.frame.joints[root].at;
        let sizes = &tips[0].contact.sizes;
        let limbs = Limbs {
            builder: self,
            over: self.held_up(tips),
            tips: tips.iter().map(|tip| (tip.joint, tip)).collect(),
            trunk_mm: sizes.pillar as Scalar / 200.0,
        };
        // On the model only the joint over the contact is one of the support's own.
        let on_model = (limbs.above(root).first())
            .filter(|_| self.frame.joints[root].is_contact)
            .and_then(|above| Some((*above, self.strut_under(*above)?)));
        if let Some((above, strut)) = on_model {
            let start = limbs.lowest_fork(&limbs.trunk(above, foot), Scalar::NEG_INFINITY);
            let landing = Landing::on_part(self.surface(strut, root));
            return vec![limbs.tree(start, landing, Scalar::NEG_INFINITY)];
        }
        let least_z = self.feet.least_z(sizes);
        let trunk = limbs.trunk(root, foot);
        let near_top_z = self.frame.joints[trunk[trunk.len() - 1]].at.z - NEAR_TOP_MM;
        let landing = Landing {
            on_model: false,
            ..Landing::on_part(foot.with_z(self.feet.plate_z))
        };
        let start = limbs.lowest_fork(&trunk, near_top_z);
        let mut trees = vec![limbs.tree(start, landing, least_z)];
        for ends in (trunk.windows(2)).take_while(|ends| ends[0] != start) {
            let at = self.frame.joints[ends[0]].at;
            let seat = at.with_z(at.z.max(least_z));
            let landing = Landing {
                on_support: true,
                ..Landing::on_part(seat)
            };
            let apart = limbs
                .above(ends[0])
                .iter()
                .filter(|joint| **joint != ends[1]);
            trees.extend(apart.map(|joint| limbs.tree(*joint, landing, seat.z)));
        }
        trees
    }

    fn strut_under(&self, joint: usize) -> Option<usize> {
        match self.ways[joint] {
            Way::Down { strut, .. } => Some(strut),
            Way::Ground | Way::Nowhere => None,
        }
    }
}

/// What stands on one foot or contact.
struct Limbs<'a> {
    builder: &'a Builder<'a>,
    /// The joints each joint holds up.
    over: FastMap<usize, Vec<usize>>,
    tips: FastMap<usize, &'a Tip>,
    trunk_mm: Scalar,
}

impl Limbs<'_> {
    fn above(&self, joint: usize) -> &[usize] {
        self.over.get(&joint).map_or(&[], Vec::as_slice)
    }

    /// The joints of the trunk from `joint` up, for as far as it runs plumb over `foot` and of
    /// one width.
    fn trunk(&self, joint: usize, foot: Vec3) -> Vec<usize> {
        let frame = self.builder.frame;
        let goes_on = |joint: &usize| {
            let strut = self.builder.strut_under(*joint);
            let at = frame.joints[*joint].at.truncate();
            at.distance(foot.truncate()) <= SAME_JOINT_MM
                && strut.is_some_and(|strut| {
                    let strut = &frame.struts[strut];
                    strut.part.kind == PartKind::Pillar
                        && (strut.radius_mm() - self.trunk_mm).abs() < SAME_JOINT_MM
                })
        };
        let next = |joint: &usize| self.above(*joint).iter().copied().find(goes_on);
        std::iter::successors(Some(joint), next).collect()
    }

    /// The lowest joint of `trunk` over `least_z` that holds more than the trunk, else its top: a
    /// trunk ends at its first node, and is braced no higher.
    fn lowest_fork(&self, trunk: &[usize], least_z: Scalar) -> usize {
        let top = trunk[trunk.len() - 1];
        let fork = |joint: &&usize| {
            self.above(**joint).len() > 1 && self.builder.frame.joints[**joint].at.z > least_z
        };
        trunk.iter().find(fork).copied().unwrap_or(top)
    }

    /// The support that starts at `start`, none of it lower than `least_z`.
    fn tree(&self, start: usize, landing: Landing, least_z: Scalar) -> Tree {
        let mut growing = Growing {
            limbs: self,
            least_z,
            nodes: Vec::new(),
            contacts: Vec::new(),
        };
        growing.grow(start);
        let frame = self.builder.frame;
        let trunk = (self.builder.strut_under(start)).map(|strut| &frame.struts[strut]);
        if let Some(trunk) =
            trunk.filter(|it| !landing.on_model && it.part.kind == PartKind::Pillar)
        {
            // Ours widens from here to the pillar's width at its foot, which its group has.
            growing.nodes[0].radius_mm = trunk.radius_at_mm(frame.joints[start].at);
        }
        Tree {
            nodes: growing.nodes,
            tips: growing.contacts,
            landing,
            prop: None,
        }
    }
}

/// A support being put together from its root up.
struct Growing<'a> {
    limbs: &'a Limbs<'a>,
    least_z: Scalar,
    nodes: Vec<TreeNode>,
    contacts: Vec<(usize, Contact)>,
}

impl Growing<'_> {
    /// Stands `start` and all it holds up.
    fn grow(&mut self, start: usize) {
        let mut next = vec![(start, None)];
        while let Some((joint, parent)) = next.pop() {
            let node = self.node(joint, parent);
            let above = self.limbs.above(joint).iter();
            next.extend(above.map(|above| (*above, Some(node))));
        }
    }

    /// The node `joint` becomes over `parent`, which is `parent` itself where no strut ends.
    fn node(&mut self, joint: usize, parent: Option<usize>) -> usize {
        let builder = self.limbs.builder;
        let strut = builder.strut_under(joint);
        let radius_mm = strut.map_or(self.limbs.trunk_mm, |strut| {
            builder.frame.struts[strut].radius_mm()
        });
        let tip = self.limbs.tips.get(&joint);
        let at = builder.frame.joints[joint].at;
        let position = tip.map_or(at.with_z(at.z.max(self.least_z)), |tip| tip.contact.at);
        if let Some(parent) = parent.filter(|_| tip.is_none()) {
            let above = self.limbs.above(joint);
            // A brace that ends on a strut leaves a joint where the strut merely goes on.
            let goes_on = above.len() == 1 && builder.strut_under(above[0]) == strut;
            if goes_on || self.nodes[parent].position.distance(position) <= SAME_JOINT_MM {
                return parent;
            }
        }
        let node = self.nodes.len();
        if let Some(tip) = tip {
            self.contacts.push((node, tip.contact));
        }
        self.nodes.push(TreeNode {
            position,
            radius_mm,
            parent,
            point: tip.map(|_| 0),
            head: None,
        });
        node
    }
}
