use std::cmp::Reverse;
use std::collections::BinaryHeap;

use core_geometry::{FastMap, Scalar, Vec3, cell_of_point, cells_around};
use printer_profiles::ranges::support::TRUNK_DIAMETER;
use scene_chitubox::{Part, PartKind};

/// How far apart two bodies that meet may end, mm: Chitubox lets them overlap by hundredths.
pub(super) const SAME_JOINT_MM: Scalar = 0.05;
/// The side of a cell joints are looked up by, and how far apart a strut is searched for them, mm.
const CELL_MM: Scalar = 2.0;
/// A pillar further off plumb than this is a limb or a brace, mm.
const PLUMB_MM: Scalar = 0.3;

/// The most joints looked for along one strut, far past any support: a file may lay all of its
/// struts on one line, and the work would grow with the square of them.
const MOST_MET: usize = 1_000;

/// Where bodies of supports meet, or where one touches the model.
pub(super) struct Joint {
    pub at: Vec3,
    pub is_contact: bool,
}

/// A body of a support between two joints.
pub(super) struct Strut {
    pub part: Part,
    pub ends: [usize; 2],
}

/// How a joint is held up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// By nothing.
    Nowhere,
    /// By the plate or the model itself.
    Ground,
    /// By the joint `to`, through a strut.
    Down { to: usize, strut: usize },
}

/// The bodies of a model's supports joined where they meet: a brace is not told from a limb.
#[derive(Default)]
pub(super) struct Frame {
    pub joints: Vec<Joint>,
    pub struts: Vec<Strut>,
    cells: FastMap<[i32; 3], Vec<usize>>,
}

/// A stretch of a strut from one joint to the next, as its nearer joint sees it.
pub(super) struct Link {
    pub to: usize,
    pub strut: usize,
    length_mm: Scalar,
}

impl Frame {
    pub(super) fn of(parts: &[Part]) -> Self {
        let mut frame = Self::default();
        for part in parts {
            let contacts = match part.kind {
                PartKind::Tip | PartKind::Stand => [true, false],
                PartKind::Twig => [true, true],
                PartKind::Pillar => [false, false],
                PartKind::Flare | PartKind::Foot | PartKind::Raft | PartKind::Ball => continue,
            };
            let [from, to] = part.ends;
            if from.distance(to) > SAME_JOINT_MM {
                let ends = [frame.joint(from, contacts[0]), frame.joint(to, contacts[1])];
                // Wider than any support of ours it would be a body of its own.
                let radii_mm = (part.radii_mm).map(|mm| mm.min(TRUNK_DIAMETER.end() / 2.0));
                let part = Part { radii_mm, ..*part };
                frame.struts.push(Strut { part, ends });
            }
        }
        frame
    }

    /// The joint at `at`, a new one unless bodies meet there; nothing else ends on a contact.
    fn joint(&mut self, at: Vec3, is_contact: bool) -> usize {
        let met = (!is_contact).then(|| self.near(at, false)).flatten();
        met.unwrap_or_else(|| {
            self.joints.push(Joint { at, is_contact });
            let joint = self.joints.len() - 1;
            let cell = cell_of_point(at, CELL_MM);
            self.cells.entry(cell).or_default().push(joint);
            joint
        })
    }

    /// The joint nearest `at` that is the same place, among the contacts or among the others.
    pub(super) fn near(&self, at: Vec3, is_contact: bool) -> Option<usize> {
        (self.around(at))
            .filter(|joint| self.joints[*joint].is_contact == is_contact)
            .map(|joint| (joint, self.joints[joint].at.distance(at)))
            .filter(|(_, apart_mm)| *apart_mm <= SAME_JOINT_MM)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(joint, _)| joint)
    }

    fn around(&self, at: Vec3) -> impl Iterator<Item = usize> {
        cells_around(cell_of_point(at, CELL_MM))
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .copied()
    }

    /// How every joint comes down to one of `grounds`: over as little of leaning pillars as it
    /// can, so by a brace only where nothing else holds it, then the shortest way.
    pub(super) fn ways_down(&self, grounds: &[usize]) -> Vec<Way> {
        let links = self.links();
        let mut ways = vec![Way::Nowhere; self.joints.len()];
        let mut next: BinaryHeap<_> = (grounds.iter())
            .map(|ground| Reverse(((0, 0), *ground, None)))
            .collect();
        while let Some(Reverse(((leaning_um, length_um), joint, under))) = next.pop() {
            if ways[joint] != Way::Nowhere {
                continue;
            }
            ways[joint] = under.map_or(Way::Ground, |(to, strut)| Way::Down { to, strut });
            if self.joints[joint].is_contact && under.is_some() {
                continue;
            }
            for link in &links[joint] {
                let um = (link.length_mm * 1000.0) as u64;
                let leaning = if self.struts[link.strut].leans() {
                    um
                } else {
                    0
                };
                let cost = (leaning_um + leaning, length_um + um);
                next.push(Reverse((cost, link.to, Some((joint, link.strut)))));
            }
        }
        ways
    }

    /// The stretches that leave each joint.
    pub(super) fn links(&self) -> Vec<Vec<Link>> {
        let mut links: Vec<Vec<Link>> = (self.joints.iter()).map(|_| Vec::new()).collect();
        for (strut, chain) in self
            .struts
            .iter()
            .map(|strut| self.chain(strut))
            .enumerate()
        {
            for pair in chain.windows(2) {
                let length_mm = self.joints[pair[0]].at.distance(self.joints[pair[1]].at);
                for (from, to) in [(pair[0], pair[1]), (pair[1], pair[0])] {
                    links[from].push(Link {
                        to,
                        strut,
                        length_mm,
                    });
                }
            }
        }
        links
    }

    /// The joints along `strut`: its own two, and between them those of bodies that end on it.
    fn chain(&self, strut: &Strut) -> Vec<usize> {
        let [from, to] = strut.part.ends;
        let length_mm = from.distance(to);
        let along = (to - from) / length_mm;
        let steps = (length_mm / CELL_MM).ceil();
        let mut met: Vec<(Scalar, usize)> = (0..=steps as usize)
            .flat_map(|step| self.around(from.lerp(to, step as Scalar / steps)))
            .filter(|joint| !strut.ends.contains(joint) && !self.joints[*joint].is_contact)
            .map(|joint| ((self.joints[joint].at - from).dot(along), joint))
            .filter(|(reach_mm, joint)| {
                let on_axis = from + along * *reach_mm;
                (0.0..=length_mm).contains(reach_mm)
                    && self.joints[*joint].at.distance(on_axis) <= SAME_JOINT_MM
            })
            .take(MOST_MET)
            .collect();
        met.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        met.dedup();
        let between = met.into_iter().map(|(_, joint)| joint);
        (std::iter::once(strut.ends[0]))
            .chain(between)
            .chain([strut.ends[1]])
            .collect()
    }
}

impl Strut {
    /// Whether it is a pillar that does not stand upright.
    pub(super) fn leans(&self) -> bool {
        let [from, to] = self.part.ends;
        self.part.kind == PartKind::Pillar && from.truncate().distance(to.truncate()) > PLUMB_MM
    }

    /// How wide it is at its wider end, mm across the middle to a side.
    pub(super) fn radius_mm(&self) -> Scalar {
        let [first, second] = self.part.radii_mm;
        first.max(second)
    }

    /// How wide it is beside `at`, mm across the middle to a side.
    pub(super) fn radius_at_mm(&self, at: Vec3) -> Scalar {
        let [from, to] = self.part.ends;
        let [first, second] = self.part.radii_mm;
        let axis = to - from;
        let along = (at - from).dot(axis) / axis.length_squared().max(Scalar::MIN_POSITIVE);
        first + (second - first) * along.clamp(0.0, 1.0)
    }
}
