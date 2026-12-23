use core_geometry::{Buckets, FastMap, Scalar, Vec3};
use printer_profiles::{Raft, SupportProfile};
use scene_chitubox::{Part, PartKind};

use super::frame::{Frame, SAME_JOINT_MM};
use super::groups::{Foot, Sizes, commonest, hundredths};

/// How much of a trunk is left over its foot at the least, mm: a joint in the foot is no joint.
const OVER_FOOTING_MM: Scalar = 0.2;
/// How many triangles a square foot is drawn with; a round one has hundreds.
const SQUARE_FOOT_FACES: u32 = 12;

/// What a model's supports stand on the plate with.
pub(super) struct Feet {
    pub plate_z: Scalar,
    raft: Raft,
    /// Every foot by where it stands.
    at: Buckets<(Vec3, Foot)>,
    pub commonest: Foot,
    /// Where pillars widen, and by the width of a pillar how wide it gets.
    flares: Vec<Vec3>,
    pub flared: FastMap<u32, u32>,
    /// The highest a pillar standing on a foot or a raft without a flare ends.
    top_z: Scalar,
    pub stock: SupportProfile,
}

impl Feet {
    pub(super) fn of(parts: &[Part], plate_z: Scalar, raft: Raft) -> Self {
        let stock = SupportProfile::default();
        let mut at = Buckets::new(1.0);
        let mut found = Vec::new();
        let mut flares = Vec::new();
        let mut flared = FastMap::default();
        let mut height_mm = if raft.enabled { raft.thickness_mm } else { 0.0 };
        for part in parts {
            let [top, base] = part.ends;
            let [upper, lower] = part.radii_mm;
            match part.kind {
                PartKind::Foot => {
                    let foot = Foot {
                        across: hundredths(upper.max(lower) * 2.0),
                        thickness: hundredths((top.z - base.z).abs()),
                        is_square: part.faces == SQUARE_FOOT_FACES,
                    };
                    height_mm = height_mm.max(top.z.max(base.z) - plate_z);
                    at.insert(base.truncate(), (base, foot));
                    found.push(foot);
                }
                PartKind::Flare => {
                    flares.push(top);
                    let widest = flared.entry(hundredths(upper * 2.0)).or_default();
                    *widest = hundredths(lower * 2.0).max(*widest);
                }
                _ => {}
            }
        }
        Self {
            plate_z,
            raft,
            at,
            commonest: commonest(found).unwrap_or(Foot {
                across: hundredths(stock.bottom.platform_diameter_mm),
                thickness: hundredths(stock.bottom.platform_thickness_mm),
                is_square: false,
            }),
            flares,
            flared,
            top_z: plate_z + height_mm,
            stock,
        }
    }

    /// The joints of `frame` that need nothing under them: on a foot, on a raft or on the model.
    pub(super) fn grounds(&self, frame: &Frame) -> Vec<usize> {
        let on_flares = (self.flares.iter()).filter_map(|flare| frame.near(*flare, false));
        let on_feet = (frame.joints.iter().enumerate())
            .filter(|(_, joint)| !joint.is_contact && joint.at.z <= self.top_z + SAME_JOINT_MM)
            .map(|(joint, _)| joint);
        let on_model = (frame.struts.iter()).filter_map(|strut| {
            let [first, second] = strut.ends;
            let [from, to] = strut.part.ends;
            match strut.part.kind {
                PartKind::Stand => Some(first),
                PartKind::Twig => Some(if from.z <= to.z { first } else { second }),
                _ => None,
            }
        });
        on_flares.chain(on_feet).chain(on_model).collect()
    }

    /// The foot under a trunk that comes down at `at`.
    pub(super) fn under(&self, at: Vec3) -> Foot {
        let apart = |foot: Vec3| foot.truncate().distance_squared(at.truncate());
        (self.at.around(at.truncate()))
            .min_by(|a, b| apart(a.0).total_cmp(&apart(b.0)))
            .map_or(self.commonest, |(_, foot)| *foot)
    }

    /// The least height of a joint over a foot of `sizes`.
    pub(super) fn least_z(&self, sizes: &Sizes) -> Scalar {
        let profile = SupportProfile {
            raft: self.raft,
            ..sizes.profile(&self.stock)
        };
        self.plate_z + profile.footing_height_mm() + OVER_FOOTING_MM
    }
}
