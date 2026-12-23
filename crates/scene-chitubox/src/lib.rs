//! Chitubox projects (`.chitubox`) read into plain data; see `docs/formats/chitubox.md`.

mod error;
mod part;
mod scene;

pub use error::ChituboxError;
pub use part::{Part, PartKind, Supports};
pub use scene::{EXTENSION, Model, is_scene, read};
