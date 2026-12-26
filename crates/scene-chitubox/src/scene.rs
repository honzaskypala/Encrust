use std::io::{Read, Seek, SeekFrom};

use core_geometry::{Mesh, Scalar, Vec2, Vec3};

use crate::part::{PART_BYTES, rafts};
use crate::{ChituboxError, Raft, Supports, ctp};

/// What a Chitubox project is called, without the dot: the older format, then the newer.
pub const EXTENSIONS: [&str; 2] = ["chitubox", "ctp"];

const MAGIC: u32 = 0xAB23_1243;
/// The magic, how many models there are, and where their table starts.
const HEADER_BYTES: usize = 12;
/// One model in the table: its name, then where it stands and where its parts of the file are.
const ENTRY_BYTES: usize = 680;
const NAME_BYTES: usize = 256;
/// Three corners of three coordinates; the file keeps no normals.
const FACE_BYTES: usize = 36;
/// Where the supports of a model without any are.
const NOWHERE: u32 = u32::MAX;
/// How many parts there are and where they start; what follows is up to the release.
const SUPPORTS_HEADER_BYTES: usize = 8;

/// How far from the middle of its model or plate anything may be, mm: past any resin printer.
pub(crate) const FARTHEST_MM: Scalar = 1_000.0;

/// One model on the plate.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// The file it was read from, by its name alone.
    pub name: String,
    /// In a space of its own about the middle of its bounding box, turned and sized as it
    /// stands, mm; every face has corners of its own.
    pub mesh: Mesh,
    /// Where the origin of that space stands across the plate, from the plate's middle, mm.
    pub position: Vec2,
    /// How far over the plate its lowest point is, mm.
    pub lift_mm: Scalar,
    pub supports: Supports,
}

/// Whether a file starting with `head`, four bytes or more, is a Chitubox project.
pub fn is_scene(head: &[u8]) -> bool {
    [MAGIC, ctp::MAGIC]
        .iter()
        .any(|magic| head.starts_with(&magic.to_le_bytes()))
}

/// Reads every model on the plate in `source`, with its supports.
pub fn read<R: Read + Seek>(mut source: R) -> Result<Vec<Model>, ChituboxError> {
    let length = source.seek(SeekFrom::End(0))?;
    let mut file = File {
        source,
        length,
        unread: length.saturating_mul(2),
    };
    if length < HEADER_BYTES as u64 {
        return Err(ChituboxError::NotAScene);
    }
    let header = file.section("the header", 0, HEADER_BYTES as u64)?;
    if !is_scene(&header) {
        return Err(ChituboxError::NotAScene);
    }
    if word(&header, 0) == ctp::MAGIC {
        return ctp::read(&mut file);
    }
    let [count, table_at] = [4, 8].map(|at| u64::from(word(&header, at)));
    let table = file.section("the table of models", table_at, count * ENTRY_BYTES as u64)?;
    let entries: Vec<Entry> = (table.as_chunks().0.iter()).map(Entry::of).collect();
    (entries.into_iter())
        .map(|entry| file.model(entry))
        .collect()
}

/// A model as the table lists it.
struct Entry {
    name: String,
    position: Vec2,
    lift_mm: Scalar,
    supports_at: u32,
    mesh_at: u32,
    mesh_bytes: u32,
}

impl Entry {
    fn of(bytes: &[u8; ENTRY_BYTES]) -> Self {
        let path = bytes.split(|byte| *byte == 0).next().unwrap_or_default();
        let placed = vec3(bytes, NAME_BYTES);
        Self {
            name: file_name(&path[..path.len().min(NAME_BYTES)]),
            position: placed.truncate(),
            lift_mm: placed.z,
            supports_at: word(bytes, NAME_BYTES + 12),
            mesh_at: word(bytes, NAME_BYTES + 16),
            mesh_bytes: word(bytes, NAME_BYTES + 20),
        }
    }
}

/// An open file, read a section at a time.
pub(crate) struct File<R> {
    source: R,
    length: u64,
    /// How much may still be read: no two models share a section, so all of them together are no
    /// longer than the file, and twice that leaves room for ones that overlap a little.
    unread: u64,
}

impl<R: Read + Seek> File<R> {
    /// The `length` bytes from `at`, which are `what` to whoever is told they are not there.
    pub fn section(&mut self, what: &str, at: u64, length: u64) -> Result<Vec<u8>, ChituboxError> {
        if at.saturating_add(length) > self.length || length > self.unread {
            return Err(ChituboxError::Truncated {
                what: what.to_owned(),
            });
        }
        self.unread -= length;
        self.source.seek(SeekFrom::Start(at))?;
        let mut bytes = vec![0; length as usize];
        self.source.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn model(&mut self, entry: Entry) -> Result<Model, ChituboxError> {
        let what = format!("the mesh of {}", entry.name);
        let bytes = self.section(&what, entry.mesh_at.into(), entry.mesh_bytes.into())?;
        let stands = entry.position.extend(entry.lift_mm);
        let mesh =
            mesh(&bytes)
                .filter(|_| is_near(stands))
                .ok_or_else(|| ChituboxError::BadMesh {
                    model: entry.name.clone(),
                })?;
        Ok(Model {
            mesh,
            supports: self.supports(&entry)?,
            position: entry.position,
            lift_mm: entry.lift_mm,
            name: entry.name,
        })
    }

    fn supports(&mut self, entry: &Entry) -> Result<Supports, ChituboxError> {
        if matches!(entry.supports_at, 0 | NOWHERE) {
            return Ok(Supports::default());
        }
        let what = format!("the supports of {}", entry.name);
        let header = self.section(
            &what,
            entry.supports_at.into(),
            SUPPORTS_HEADER_BYTES as u64,
        )?;
        let [count, parts_at] = [0, 4].map(|at| u64::from(word(&header, at)));
        let bytes = self.section(&what, parts_at, count * PART_BYTES as u64)?;
        let mut supports = Supports::read(&bytes).ok_or_else(|| ChituboxError::BadSupports {
            model: entry.name.clone(),
        })?;
        let mut bodies = rafts(&bytes);
        if let Some((at, length)) = bodies.next() {
            let drawn = self.section(&what, at.into(), length.into())?;
            supports.raft = mesh(&drawn).and_then(|mesh| Raft::drawn(&mesh, 1 + bodies.count()));
        }
        Ok(supports)
    }
}

/// The file alone of a `path` a model is called by, as some releases wrote it whole.
pub(crate) fn file_name(path: &[u8]) -> String {
    let path = String::from_utf8_lossy(path);
    path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned()
}

/// The faces in `bytes`, or `None` where they are no mesh.
fn mesh(bytes: &[u8]) -> Option<Mesh> {
    let (corners, rest) = bytes.as_chunks::<{ FACE_BYTES / 3 }>();
    let corners = corners.iter().map(|corner| vec3(corner, 0)).collect();
    rest.is_empty().then(|| mesh_of(corners)).flatten()
}

/// The mesh each three of whose `corners` are a face, or `None` where they are none.
pub(crate) fn mesh_of(corners: Vec<Vec3>) -> Option<Mesh> {
    let is_whole = !corners.is_empty() && corners.len().is_multiple_of(3);
    if !is_whole || !corners.iter().copied().all(is_near) {
        return None;
    }
    let faces = (0..corners.len() as u32 / 3)
        .map(|face| [face * 3, face * 3 + 1, face * 3 + 2])
        .collect();
    Some(Mesh::new(corners, faces))
}

/// Whether a point is a place on some printer, which a damaged coordinate is not.
pub(crate) fn is_near(point: Vec3) -> bool {
    point.abs().cmple(Vec3::splat(FARTHEST_MM)).all()
}

pub(crate) fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

pub(crate) fn float(bytes: &[u8], at: usize) -> Scalar {
    Scalar::from_bits(word(bytes, at))
}

pub(crate) fn vec3(bytes: &[u8], at: usize) -> Vec3 {
    Vec3::new(float(bytes, at), float(bytes, at + 4), float(bytes, at + 8))
}

#[cfg(test)]
mod tests;
