use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;

use core_geometry::Scalar;
use printer_profiles::ranges::support as ranges;
use printer_profiles::{Raft, SupportProfile};
use scene_lychee::{End, Support};

use super::super::Group;
use super::trees::is_buttress;

/// Nothing of a support is built thinner than this, mm: a profile refuses a size of nought.
pub(super) const LEAST_MM: Scalar = 0.05;

/// The most groups a scene makes, far past the few it has presets for: each is meshed on its own.
const MOST_GROUPS: usize = 1000;

/// The sizes one support was made with, in hundredths of a millimetre: supports of one preset
/// differ by rounding alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Sizes {
    contact: u32,
    contact_depth: u32,
    head: u32,
    column: u32,
    foot: u32,
    foot_thickness: u32,
}

impl Sizes {
    fn of(support: &Support) -> Self {
        let hundredths = |mm: Scalar| (mm * 100.0).round() as u32;
        Self {
            contact: hundredths(support.contact_diameter_mm),
            contact_depth: hundredths(support.contact_depth_mm),
            head: hundredths(support.head_mm),
            column: hundredths(support.column_diameter_mm),
            foot: hundredths(support.foot_diameter_mm),
            foot_thickness: hundredths(support.foot_thickness_mm),
        }
    }
}

/// The support groups of a scene, one for each set of sizes, the commonest first.
#[derive(Debug)]
pub(super) struct Groups {
    sizes: Vec<Sizes>,
    numbers: HashMap<Sizes, u16>,
    /// How thick the scene's braces are, mm, where it has any.
    brace_mm: Option<Scalar>,
}

impl Groups {
    pub(super) fn of<'a>(supports: impl Iterator<Item = &'a Support>) -> Self {
        let mut counts: BTreeMap<Sizes, usize> = BTreeMap::new();
        let mut braces: BTreeMap<u32, usize> = BTreeMap::new();
        for support in supports {
            if matches!(support.upper, End::Model { .. }) || is_buttress(support) {
                *counts.entry(Sizes::of(support)).or_default() += 1;
            } else {
                let hundredths = (support.pillar_diameter_mm * 100.0).round() as u32;
                *braces.entry(hundredths).or_default() += 1;
            }
        }
        let mut sizes: Vec<(Sizes, usize)> = counts.into_iter().collect();
        sizes.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        sizes.truncate(MOST_GROUPS);
        let sizes: Vec<Sizes> = sizes.into_iter().map(|(sizes, _)| sizes).collect();
        let numbers = (sizes.iter().enumerate())
            .map(|(number, sizes)| (*sizes, number as u16))
            .collect();
        let brace_mm = (braces.into_iter())
            .max_by_key(|(_, count)| *count)
            .map(|(hundredths, _)| mm(hundredths));
        Self {
            sizes,
            numbers,
            brace_mm,
        }
    }

    pub(super) fn number(&self, support: &Support) -> u16 {
        (self.numbers.get(&Sizes::of(support)).copied()).unwrap_or(0)
    }

    /// How high the foot of `support`, or the `raft` under it, reaches, mm.
    pub(super) fn footing_mm(&self, support: &Support, raft: Raft) -> Scalar {
        let profile = SupportProfile {
            raft,
            ..self.profile("", Sizes::of(support))
        };
        profile.footing_height_mm()
    }

    /// The groups as a project lists them; never none, since a plate has a first group.
    pub(super) fn table(&self) -> Vec<Group> {
        if self.sizes.is_empty() {
            return super::super::SupportState::default().groups;
        }
        (self.sizes.iter().enumerate())
            .map(|(number, sizes)| {
                let name = format!("Lychee {} ({} mm)", number + 1, mm(sizes.contact));
                Group {
                    profile: self.profile(&name, *sizes),
                    name,
                    link: None,
                }
            })
            .collect()
    }

    fn profile(&self, name: &str, sizes: Sizes) -> SupportProfile {
        let mut profile = SupportProfile {
            name: name.to_owned(),
            ..SupportProfile::default()
        };
        let pillar_mm = held(sizes.column, ranges::PILLAR_DIAMETER);
        let foot_mm = held(sizes.foot, ranges::FOOT_DIAMETER).max(pillar_mm);
        profile.tip.contact_diameter_mm = held(sizes.contact, ranges::CONTACT_DIAMETER);
        profile.tip.contact_depth_mm = held(sizes.contact_depth, ranges::BITE);
        profile.top.length_mm = held(sizes.head, ranges::TOP_LENGTH);
        profile.middle.diameter_mm = pillar_mm;
        profile.bottom.lower_diameter_mm = pillar_mm;
        profile.bottom.platform_diameter_mm = foot_mm;
        profile.bottom.platform_thickness_mm = held(sizes.foot_thickness, ranges::FOOT_THICKNESS);
        let trunk_mm = profile.branching.max_trunk_diameter_mm;
        profile.branching.max_trunk_diameter_mm = trunk_mm.max(pillar_mm).min(foot_mm);
        // A pillar between two walls was given its width by hand, and buttresses were not there.
        profile.small_pillar.enabled = false;
        profile.small_pillar.diameter_mm = profile.small_pillar.diameter_mm.min(pillar_mm);
        profile.bracing.buttress.enabled = false;
        profile.bracing.enabled = self.brace_mm.is_some();
        if let Some(brace_mm) = self.brace_mm {
            let range = ranges::BRACE_DIAMETER;
            profile.bracing.diameter_mm =
                brace_mm.clamp(*range.start(), *range.end()).min(pillar_mm);
        }
        profile
    }
}

/// The nearest size to that of a scene which a profile takes.
fn held(hundredths: u32, range: RangeInclusive<Scalar>) -> Scalar {
    (hundredths as Scalar / 100.0).clamp(*range.start(), *range.end())
}

fn mm(hundredths: u32) -> Scalar {
    (hundredths as Scalar / 100.0).max(LEAST_MM)
}
