use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use core_geometry::{FastMap, Scalar};
use printer_profiles::ranges::support as ranges;
use printer_profiles::{ContactShape, PlatformShape, SupportProfile};

use super::super::Group;
use super::trees::{Contact, Standing};

/// The sizes one support was made with, in hundredths of a millimetre: supports of one preset
/// differ by rounding alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Sizes {
    pub contact: u32,
    pub contact_depth: u32,
    /// Whether it meets the model with a ball.
    pub has_ball: bool,
    /// The tip's cone in the middle of its ball and at its other end; the contact's width twice
    /// where no ball is wider than it.
    pub cone: [u32; 2],
    pub pillar: u32,
    /// Where the pillar's flare meets the foot.
    pub flare: u32,
    pub foot: Foot,
}

/// The pad of a support on the plate, in hundredths of a millimetre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Foot {
    /// Across its corners where it is square.
    pub across: u32,
    pub thickness: u32,
    pub is_square: bool,
}

pub(super) fn hundredths(mm: Scalar) -> u32 {
    (mm * 100.0).round() as u32
}

impl Sizes {
    /// `stock` made to these sizes.
    pub(super) fn profile(&self, stock: &SupportProfile) -> SupportProfile {
        let mut profile = stock.clone();
        let pillar_mm = held(self.pillar, ranges::PILLAR_DIAMETER);
        let foot_mm = held(self.foot.across, ranges::FOOT_DIAMETER).max(pillar_mm);
        profile.tip.shape = if self.has_ball {
            ContactShape::Sphere
        } else {
            ContactShape::Plane
        };
        profile.tip.contact_diameter_mm = held(self.contact, ranges::CONTACT_DIAMETER);
        profile.tip.contact_depth_mm = held(self.contact_depth, ranges::BITE);
        profile.middle.diameter_mm = pillar_mm;
        profile.bottom.shape = if self.foot.is_square {
            PlatformShape::Cube
        } else {
            PlatformShape::Cylinder
        };
        profile.bottom.lower_diameter_mm =
            held(self.flare, ranges::FLARE_DIAMETER).clamp(pillar_mm, foot_mm);
        profile.bottom.platform_diameter_mm = foot_mm;
        profile.bottom.platform_thickness_mm = held(self.foot.thickness, ranges::FOOT_THICKNESS);
        // As wide at its foot as it was drawn, whatever its height and load would ask for.
        profile.branching.max_trunk_diameter_mm = pillar_mm;
        // A pillar between two walls was given its width by hand, and buttresses were not there.
        profile.small_pillar.enabled = false;
        profile.small_pillar.diameter_mm = profile.small_pillar.diameter_mm.min(pillar_mm);
        profile.bracing.buttress.enabled = false;
        profile
    }

    /// How wide the cone comes out of the ball: it starts in the ball's middle, thinner there.
    fn neck_mm(&self, profile: &SupportProfile) -> Scalar {
        let ball_mm = profile.tip.contact_diameter_mm / 2.0;
        let [cone_mm, end_mm] = self.cone.map(|across| mm(across) / 2.0);
        if cone_mm >= ball_mm {
            return profile.tip.contact_diameter_mm;
        }
        // Where `cone_mm + widening * along` meets the ball's own circle.
        let widening = (end_mm - cone_mm) / profile.top.length_mm;
        let steep = widening.mul_add(widening, 1.0);
        let root = (steep * ball_mm * ball_mm - cone_mm * cone_mm).sqrt();
        let along_mm = (root - cone_mm * widening) / steep;
        let neck_mm = 2.0 * widening.mul_add(along_mm, cone_mm);
        neck_mm.clamp(
            *ranges::CONTACT_DIAMETER.start(),
            profile.tip.contact_diameter_mm,
        )
    }
}

/// The support groups of a project, one for each set of sizes, the commonest first.
pub(super) struct Groups {
    /// Each with how long its cones mostly are.
    sizes: Vec<(Sizes, u32)>,
    numbers: FastMap<Sizes, u16>,
    /// How thick the braces are, where there are any.
    brace: Option<u32>,
}

impl Groups {
    pub(super) fn of<'a>(standing: impl Iterator<Item = &'a Standing>) -> Self {
        let mut heads: BTreeMap<Sizes, Vec<u32>> = BTreeMap::new();
        let mut braces = Vec::new();
        for standing in standing {
            for Contact { sizes, head_mm, .. } in standing.contacts() {
                heads.entry(*sizes).or_default().push(hundredths(*head_mm));
            }
            braces.extend(standing.left_out_mm.iter().copied().map(hundredths));
        }
        let mut sizes: Vec<(Sizes, Vec<u32>)> = heads.into_iter().collect();
        sizes.sort_by_key(|(_, heads)| Reverse(heads.len()));
        sizes.truncate(usize::from(u16::MAX));
        let sizes: Vec<(Sizes, u32)> = (sizes.into_iter())
            .filter_map(|(sizes, heads)| Some((sizes, commonest(heads)?)))
            .collect();
        let numbers = (sizes.iter().enumerate())
            .map(|(number, (sizes, _))| (*sizes, number as u16))
            .collect();
        Self {
            sizes,
            numbers,
            brace: commonest(braces),
        }
    }

    pub(super) fn number(&self, sizes: &Sizes) -> u16 {
        self.numbers.get(sizes).copied().unwrap_or(0)
    }

    /// The groups as a project lists them; never none, since a plate has a first group.
    pub(super) fn table(&self) -> Vec<Group> {
        if self.sizes.is_empty() {
            return super::super::SupportState::default().groups;
        }
        let stock = SupportProfile::default();
        (self.sizes.iter().enumerate())
            .map(|(number, (sizes, head))| {
                let name = format!("Chitubox {} ({} mm)", number + 1, mm(sizes.contact));
                let mut profile = sizes.profile(&stock);
                profile.name.clone_from(&name);
                profile.top.length_mm = held(*head, ranges::TOP_LENGTH);
                profile.tip.neck_diameter_mm = sizes.has_ball.then(|| sizes.neck_mm(&profile));
                profile.bracing.enabled = self.brace.is_some();
                if let Some(brace) = self.brace {
                    profile.bracing.diameter_mm =
                        held(brace, ranges::BRACE_DIAMETER).min(profile.middle.diameter_mm);
                }
                Group {
                    profile,
                    name,
                    link: None,
                }
            })
            .collect()
    }
}

/// What most of `sizes` are, the least of those as common.
pub(super) fn commonest<T: Ord>(sizes: impl IntoIterator<Item = T>) -> Option<T> {
    let mut counts: BTreeMap<T, usize> = BTreeMap::new();
    for size in sizes {
        *counts.entry(size).or_default() += 1;
    }
    (counts.into_iter().rev())
        .max_by_key(|(_, count)| *count)
        .map(|(size, _)| size)
}

/// The nearest size to that of a project which a profile takes.
fn held(hundredths: u32, range: RangeInclusive<Scalar>) -> Scalar {
    mm(hundredths).clamp(*range.start(), *range.end())
}

fn mm(hundredths: u32) -> Scalar {
    hundredths as Scalar / 100.0
}
