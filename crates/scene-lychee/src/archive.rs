use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};

use core_geometry::Mesh;
use serde::Deserialize;

use crate::scene::{self, Contents};
use crate::{LycheeError, Model, Plate, Primitive, mesh};

/// What a Lychee scene is called, without the dot: one with its meshes, and one naming their files.
pub const EXTENSIONS: [&str; 2] = ["lys", "lyt"];

const SCENE: &str = "scene.bin";
const PREVIEW: &str = "preview.png";

/// Four `u32` before the index: 4, its room, that less 4, its length.
const HEADER_BYTES: usize = 16;
/// Where the room for the index is counted from.
const ROOM_FROM: u64 = 8;

/// Whether a file starting with `head`, 17 bytes or more, is a Lychee scene.
pub fn is_scene(head: &[u8]) -> bool {
    room_and_length(head).is_some() && head.get(HEADER_BYTES) == Some(&b'{')
}

/// The index's room and its length, where `head` holds a header that adds up.
fn room_and_length(head: &[u8]) -> Option<(u32, u32)> {
    let (words, _) = head.get(..HEADER_BYTES)?.as_chunks::<4>();
    let [four, room, inner, length] = [0, 1, 2, 3].map(|at: usize| u32::from_le_bytes(words[at]));
    (four == 4 && room.checked_sub(4) == Some(inner) && length <= inner).then_some((room, length))
}

#[derive(Deserialize)]
struct Index {
    #[serde(rename = "mangoFiles")]
    entries: BTreeMap<String, Entry>,
}

#[derive(Deserialize)]
struct Entry {
    size: u64,
    /// Decimal text, counted from the end of the index's room.
    offset: String,
}

/// An open scene: the plate it holds, and its meshes to be read one at a time.
pub struct Scene<R> {
    source: R,
    entries: BTreeMap<String, Entry>,
    data_from: u64,
    length: u64,
    contents: Contents,
}

impl<R: Read + Seek> Scene<R> {
    /// Reads the index and the plate. A scene holding a protected model is refused whole.
    pub fn open(mut source: R) -> Result<Self, LycheeError> {
        let length = source.seek(SeekFrom::End(0))?;
        source.rewind()?;
        let mut head = [0; HEADER_BYTES];
        if length < HEADER_BYTES as u64 {
            return Err(LycheeError::NotAScene);
        }
        source.read_exact(&mut head)?;
        let (room, index) = room_and_length(&head).ok_or(LycheeError::NotAScene)?;
        let data_from = ROOM_FROM + u64::from(room);
        if data_from > length {
            return Err(LycheeError::NotAScene);
        }
        let mut text = vec![0; index as usize];
        source.read_exact(&mut text)?;
        let Index { entries } = serde_json::from_slice(&text)?;
        // Entries over one another would read into many times the size of the file.
        let kept = (entries.values()).fold(0u64, |sum, entry| sum.saturating_add(entry.size));
        if kept > length - data_from {
            return Err(LycheeError::CutShort);
        }

        let mut opened = Self {
            source,
            entries,
            data_from,
            length,
            contents: Contents::default(),
        };
        opened.contents = scene::read(opened.entry(SCENE)?)?;
        Ok(opened)
    }

    /// The models of the scene, in the order they were added.
    pub fn models(&self) -> &[Model] {
        &self.contents.models
    }

    pub fn plates(&self) -> &[Plate] {
        &self.contents.plates
    }

    /// Whether the scene has a mesh of `model`, or makes it one, and does not only name its file.
    pub fn keeps(&self, model: &Model) -> bool {
        model.primitive.is_some() || self.entries.contains_key(&format!("{}.bin", model.mesh))
    }

    /// The mesh of `model`, centred on its bounding box and neither scaled nor turned; `None` where
    /// the scene only names its file.
    pub fn mesh(&mut self, model: &Model) -> Result<Option<Mesh>, LycheeError> {
        let kept = self.mesh_at(&format!("{}.bin", model.mesh))?;
        Ok(kept.or_else(|| model.primitive.map(Primitive::mesh)))
    }

    /// The cavity of the mesh of `model` in the same space, where the scene keeps one.
    pub fn cavity(&mut self, model: &Model) -> Result<Option<Mesh>, LycheeError> {
        self.mesh_at(&format!("{}_hollowing.bin", model.mesh))
    }

    /// The picture of the plate, a PNG.
    pub fn preview(&mut self) -> Option<Vec<u8>> {
        self.entry(PREVIEW).ok()
    }

    fn mesh_at(&mut self, name: &str) -> Result<Option<Mesh>, LycheeError> {
        let kept = self.entries.contains_key(name);
        kept.then(|| mesh::read(name, &self.entry(name)?))
            .transpose()
    }

    fn entry(&mut self, name: &str) -> Result<Vec<u8>, LycheeError> {
        let named = || name.to_owned();
        let entry =
            (self.entries.get(name)).ok_or_else(|| LycheeError::Missing { name: named() })?;
        let from = (entry.offset.parse().ok())
            .and_then(|offset: u64| self.data_from.checked_add(offset))
            .filter(|from| {
                let end = from.checked_add(entry.size);
                end.is_some_and(|end| end <= self.length)
            })
            .ok_or_else(|| LycheeError::Truncated { name: named() })?;
        let mut bytes = vec![0; entry.size as usize];
        self.source.seek(SeekFrom::Start(from))?;
        self.source.read_exact(&mut bytes)?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests;
