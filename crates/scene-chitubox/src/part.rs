use core_geometry::{Scalar, Vec3};

use crate::Raft;
use crate::scene::{FARTHEST_MM, float, is_near, vec3, word};

/// What every record of a part starts with.
const PART_TAG: u32 = 0xEA34_2389;
pub(crate) const PART_BYTES: usize = 72;
/// The number a raft goes by among the parts.
const RAFT: u32 = 6;

/// What one body of a support is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    /// A cone from its contact on the model down to a joint.
    Tip,
    /// A cone from its contact on the model up to a joint, for a support standing on the model.
    Stand,
    /// A pillar, or a slanted strut: a limb of one support and a brace between two look the same.
    Pillar,
    /// A strut from one place of the model to another.
    Twig,
    /// What widens a pillar into its foot.
    Flare,
    /// The pad on the plate.
    Foot,
    /// The slab under all of a model's supports, whose ends say nothing.
    Raft,
    /// A ball about the middle of its ends, on a joint or a contact.
    Ball,
}

impl PartKind {
    fn of(number: u32) -> Option<Self> {
        Some(match number {
            1 => Self::Tip,
            2 => Self::Stand,
            3 => Self::Pillar,
            4 => Self::Flare,
            5 => Self::Foot,
            RAFT => Self::Raft,
            7..=9 => Self::Ball,
            12 => Self::Twig,
            _ => return None,
        })
    }
}

/// One body of a support in the model's own space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub kind: PartKind,
    /// The contact first where it has one, else mostly the upper end.
    pub ends: [Vec3; 2],
    /// How wide it is at each end, mm; a square foot by its corners.
    pub radii_mm: [Scalar; 2],
    /// How deep a tip was asked to go into the model, mm; zero where the file does not say.
    pub depth_mm: Scalar,
    /// Whether it has four sides and is not round.
    pub is_square: bool,
}

/// What a model stands on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Supports {
    pub parts: Vec<Part>,
    /// How many records were of a kind this reader does not know.
    pub unknown: usize,
    /// What they stand on in place of feet, where there is one and its drawing says.
    pub raft: Option<Raft>,
}

impl Supports {
    /// Reads the records in `bytes` up to the first that is not a part; `None` where one is damaged.
    pub(crate) fn read(bytes: &[u8]) -> Option<Self> {
        let mut read = Self::default();
        for record in bytes.as_chunks::<PART_BYTES>().0 {
            if word(record, 0) != PART_TAG {
                break;
            }
            let is_square = word(record, 44) == SQUARE_BYTES;
            read.push(word(record, 4), record, is_square, float(record, 48))?;
        }
        Some(read)
    }

    /// Takes in the body numbered `kind`, whose ends and radii are in `record` from 8 on, as in
    /// either format; `None` where it is damaged.
    pub(crate) fn push(
        &mut self,
        kind: u32,
        record: &[u8],
        is_square: bool,
        depth_mm: Scalar,
    ) -> Option<()> {
        let Some(kind) = PartKind::of(kind) else {
            self.unknown += 1;
            return Some(());
        };
        let mut radii_mm = [float(record, 32), float(record, 36)];
        // A foot alone lists its width on the plate before the one at its upper end.
        if kind == PartKind::Foot {
            radii_mm.reverse();
        }
        let part = Part {
            kind,
            ends: [vec3(record, 8), vec3(record, 20)],
            radii_mm,
            depth_mm,
            is_square,
        };
        part.is_sound().then(|| self.parts.push(part))
    }
}

/// Where each body of the raft among the records in `bytes` is drawn, and in how many bytes.
pub(crate) fn rafts(bytes: &[u8]) -> impl Iterator<Item = (u32, u32)> {
    (bytes.as_chunks::<PART_BYTES>().0.iter())
        .filter(|record| (word(*record, 0), word(*record, 4)) == (PART_TAG, RAFT))
        .map(|record| (word(record, 40), word(record, 44)))
}

/// Whether `mm` is a size something can have.
pub(crate) fn is_size(mm: Scalar) -> bool {
    (0.0..=FARTHEST_MM).contains(&mm)
}

/// How many bytes a body of four sides is drawn in: 12 triangles.
const SQUARE_BYTES: u32 = 12 * 36;

impl Part {
    /// Whether its sizes are ones a support can have; a raft's ends are far below any plate.
    fn is_sound(&self) -> bool {
        let sizes = [self.radii_mm[0], self.radii_mm[1], self.depth_mm];
        sizes.into_iter().all(is_size)
            && (self.kind == PartKind::Raft || self.ends.into_iter().all(is_near))
    }
}
