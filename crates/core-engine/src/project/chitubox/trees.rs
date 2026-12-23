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
struct Tree {
    nodes: Vec<TreeNode>,
    tips: Vec<(usize, Contact)>,
    landing: Landing,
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
                let trunk = groups.number(&tree.tips.first()?.1.sizes);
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

struct Builder<'a> {
    frame: &'a Frame,
    ways: &'a [Way],
    balls: FastMap<usize, Scalar>,
    bvh: Bvh,
    feet: Feet,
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
                standing.trees.push(self.tree(root, &tips));
            }
        }
        standing.left_out_mm = (self.frame.struts.iter().zip(used))
            .filter(|(strut, used)| !used && strut.part.kind == PartKind::Pillar)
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
        Contact {
            at,
            sizes: Sizes {
                contact: hundredths(ball_mm.unwrap_or(part.radii_mm[0]) * 2.0),
                contact_depth: hundredths(depth_mm),
                has_ball: ball_mm.is_some(),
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
        let from = inside + (out - inside).normalize_or_zero() * reach_mm;
        let ray = Ray::new(from, inside - from);
        (self.bvh.raycast_within(&ray, reach_mm)).map_or(inside, |hit| ray.at(hit.t))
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

    /// The support that holds `tips` up from `root`.
    fn tree(&self, root: usize, tips: &[Tip]) -> Tree {
        let foot = self.frame.joints[root].at;
        let sizes = &tips[0].contact.sizes;
        let mut growing = Growing {
            builder: self,
            over: self.held_up(tips),
            tips: tips.iter().map(|tip| (tip.joint, tip)).collect(),
            trunk_mm: sizes.pillar as Scalar / 200.0,
            least_z: self.feet.least_z(sizes),
            nodes: Vec::new(),
            contacts: Vec::new(),
        };
        // On the model only the joint over the contact is one of the support's own.
        let on_model = (growing.over.get(&root).and_then(|above| above.first()))
            .filter(|_| self.frame.joints[root].is_contact)
            .and_then(|above| Some((*above, self.strut_under(*above)?)));
        let landing = if let Some((above, strut)) = on_model {
            growing.least_z = Scalar::NEG_INFINITY;
            growing.grow(growing.trunk_top(above, foot));
            Landing::on_part(self.surface(strut, root))
        } else {
            growing.grow(growing.trunk_top(root, foot));
            Landing {
                on_model: false,
                ..Landing::on_part(foot.with_z(self.feet.plate_z))
            }
        };
        Tree {
            nodes: growing.nodes,
            tips: growing.contacts,
            landing,
        }
    }

    fn strut_under(&self, joint: usize) -> Option<usize> {
        match self.ways[joint] {
            Way::Down { strut, .. } => Some(strut),
            Way::Ground | Way::Nowhere => None,
        }
    }
}

/// A support being put together from its root up.
struct Growing<'a> {
    builder: &'a Builder<'a>,
    /// The joints each joint holds up.
    over: FastMap<usize, Vec<usize>>,
    tips: FastMap<usize, &'a Tip>,
    trunk_mm: Scalar,
    least_z: Scalar,
    nodes: Vec<TreeNode>,
    contacts: Vec<(usize, Contact)>,
}

impl Growing<'_> {
    /// How far up from `joint` the trunk runs plumb over `foot` and of one width, holding nothing
    /// on the way: a trunk ends at its first node, and is braced no higher.
    fn trunk_top(&self, joint: usize, foot: Vec3) -> usize {
        let frame = self.builder.frame;
        let plumb = |joint: usize| {
            let at = frame.joints[joint].at.truncate();
            at.distance(foot.truncate()) <= SAME_JOINT_MM
        };
        let mut top = joint;
        while let Some([above]) = self.over.get(&top).map(Vec::as_slice) {
            let strut = self
                .builder
                .strut_under(*above)
                .map(|strut| &frame.struts[strut]);
            let goes_on = strut.is_some_and(|strut| {
                strut.part.kind == PartKind::Pillar
                    && (strut.radius_mm() - self.trunk_mm).abs() < SAME_JOINT_MM
            });
            if !goes_on || !plumb(*above) {
                break;
            }
            top = *above;
        }
        top
    }

    /// Stands `start` and all it holds up.
    fn grow(&mut self, start: usize) {
        let mut next = vec![(start, None)];
        while let Some((joint, parent)) = next.pop() {
            let node = self.node(joint, parent);
            let above = self.over.get(&joint).into_iter().flatten();
            next.extend(above.map(|above| (*above, Some(node))));
        }
    }

    /// The node `joint` becomes over `parent`, which is `parent` itself where no strut ends.
    fn node(&mut self, joint: usize, parent: Option<usize>) -> usize {
        let builder = self.builder;
        let strut = builder.strut_under(joint);
        let radius_mm = strut.map_or(self.trunk_mm, |strut| {
            builder.frame.struts[strut].radius_mm()
        });
        let tip = self.tips.get(&joint);
        let at = builder.frame.joints[joint].at;
        let position = tip.map_or(at.with_z(at.z.max(self.least_z)), |tip| tip.contact.at);
        if let Some(parent) = parent.filter(|_| tip.is_none()) {
            let above = self.over.get(&joint).map_or(&[][..], Vec::as_slice);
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
