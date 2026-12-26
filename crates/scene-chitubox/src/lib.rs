//! Chitubox projects (`.chitubox`, `.ctp`) read into plain data; see `docs/formats/chitubox.md`.

mod ctp;
mod error;
mod part;
mod raft;
mod scene;

pub use error::ChituboxError;
pub use part::{Part, PartKind, Supports};
pub use raft::{Raft, RaftKind};
pub use scene::{EXTENSIONS, Model, is_scene, read};
