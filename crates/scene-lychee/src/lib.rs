//! Lychee Slicer scenes (`.lys`, `.lyt`) read into plain data; see `docs/formats/lychee.md`.

mod archive;
mod error;
mod mesh;
mod primitive;
mod scene;

pub use archive::{EXTENSIONS, Scene, is_scene};
pub use error::LycheeError;
pub use primitive::Primitive;
pub use scene::{
    Blocker, BlockerShape, End, Hole, Hollowing, Lattice, Model, Plate, Raft, Support,
};
