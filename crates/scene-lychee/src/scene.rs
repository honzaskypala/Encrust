mod number;
mod raw;

use std::collections::BTreeMap;

use core_geometry::{Mat4, Scalar, Vec3};
use serde::Deserialize;

use crate::{LycheeError, Primitive};

pub(crate) use number::is_within_reach;

/// What every scene is encoded with; how it reads off a file is in `docs/formats/lychee.md`.
const KEY: &[u8; 36] = b"a8ee1146-8d03-4b69-8a67-59009a3f9ee7";

/// One model on a plate: where it stands and what was done to it.
#[derive(Debug, Clone)]
pub struct Model {
    pub name: String,
    /// Which mesh of the scene it is; copies of a model share one.
    pub mesh: String,
    /// The file it was read from, by its name alone, for a scene that keeps no mesh of it.
    pub file: Option<String>,
    /// The way from the scene to that file, as `../bust.stl`, where the scene gives one.
    pub relative: Option<String>,
    /// The size of the bounding box of its mesh before scale and rotation, mm.
    pub size: Option<Vec3>,
    /// How long that file was, where the scene says.
    pub file_bytes: Option<u64>,
    /// The solid it is where Lychee made it, which a scene without meshes keeps no more of.
    pub primitive: Option<Primitive>,
    /// Whether it is taken out of the models it stands in, and not printed itself.
    pub is_hole: bool,
    /// Whether Lychee closed the holes in the surface that file holds.
    pub mended: bool,
    /// Index into the scene's plates.
    pub plate: usize,
    pub visible: bool,
    /// Where it stands in the space all plates share, its lowest point at `z`, mm.
    pub position: Vec3,
    /// Degrees about x, then y, then z.
    pub rotation_deg: Vec3,
    pub scale: Vec3,
    pub hollowing: Hollowing,
    pub blockers: Vec<Blocker>,
    pub raft: Raft,
    pub holes: Vec<Hole>,
    /// Its supports, each parent named by its place in this list.
    pub supports: Vec<Support>,
}

/// One plate, by where its middle is in the space all of them share, mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plate {
    pub middle: Vec3,
}

/// The wall a model was hollowed to.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Hollowing {
    pub enabled: bool,
    #[serde(rename = "outer", deserialize_with = "number::within_reach")]
    pub wall_mm: Scalar,
    #[serde(rename = "infillEnabled")]
    is_filled: bool,
    #[serde(rename = "infillStrut")]
    infill: Option<Lattice>,
}

impl Hollowing {
    /// What the cavity is filled with, where it is.
    pub fn lattice(&self) -> Option<Lattice> {
        self.infill.filter(|_| self.is_filled)
    }
}

/// Struts along the edges of cubes, which Lychee can leave in a cavity.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Lattice {
    #[serde(rename = "mm", deserialize_with = "number::within_reach")]
    pub strut_mm: Scalar,
    #[serde(rename = "interval", deserialize_with = "number::within_reach")]
    pub cell_mm: Scalar,
}

/// What a blocker is, 10 mm across before its matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockerShape {
    Sphere,
    /// Along its own z.
    Cylinder,
    Cube,
}

/// Where a cavity is kept out of a model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blocker {
    pub shape: BlockerShape,
    /// From its own space to the model's.
    pub matrix: Mat4,
}

/// The raft under one model.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Raft {
    pub enabled: bool,
    #[serde(rename = "size", deserialize_with = "number::within_reach")]
    pub thickness_mm: Scalar,
    #[serde(rename = "type")]
    pub style: String,
}

/// A hole into a model at a point of the model's own space, sized on the plate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hole {
    pub at: Vec3,
    /// Out of the wall it was put on: the cavity's own for a hole made from inside.
    pub normal: Vec3,
    /// How it is turned, applied as a model's; its z is then the way out, whatever `normal` says.
    pub rotation_deg: Option<Vec3>,
    /// Across the hole, along a side where it is square.
    pub diameter_mm: Scalar,
    pub depth_mm: Scalar,
    pub square: bool,
}

/// What one end of a support rests on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum End {
    /// The model at a point of its own space, the head `head_mm` long along `normal`.
    Model {
        at: Vec3,
        normal: Vec3,
        head_mm: Scalar,
    },
    /// The axis of another support at a point of the model's space; as [`End::Model`] else.
    Support {
        host: usize,
        at: Vec3,
        normal: Vec3,
        head_mm: Scalar,
    },
    /// The plate, at a point of the support frame; the column stands `column_mm` straight up.
    Plate { at: Vec3, column_mm: Scalar },
    /// No place, or on a support that is not in the scene or is another model's.
    Lost,
}

/// One support, from its upper end to its lower.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Support {
    pub upper: End,
    pub lower: End,
    /// A mini support runs straight between its ends, whatever way the surface at them faces.
    pub mini: bool,
    pub contact_diameter_mm: Scalar,
    pub contact_depth_mm: Scalar,
    pub head_mm: Scalar,
    pub pillar_diameter_mm: Scalar,
    /// Across the column that stands straight up from the plate, never less than the pillar.
    pub column_diameter_mm: Scalar,
    pub foot_diameter_mm: Scalar,
    pub foot_thickness_mm: Scalar,
}

/// The plate a scene holds, without its meshes.
#[derive(Debug, Default)]
pub(crate) struct Contents {
    pub models: Vec<Model>,
    pub plates: Vec<Plate>,
}

/// Reads `scene.bin`.
pub(crate) fn read(mut bytes: Vec<u8>) -> Result<Contents, LycheeError> {
    for (byte, key) in bytes.iter_mut().zip(KEY.iter().cycle()) {
        *byte = byte.wrapping_sub(*key);
    }
    let raw: raw::Scene = rmp_serde::from_slice(&bytes)?;
    raw.contents()
}

/// Entries by id, in the order they were made: ids are a letter or two and a counter.
fn in_order<T>(by_id: BTreeMap<String, T>) -> Vec<(String, T)> {
    let mut entries: Vec<_> = by_id.into_iter().collect();
    entries.sort_by(|(a, _), (b, _)| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
    entries
}
