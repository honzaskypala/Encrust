use std::io::{Read, Seek};

use core_geometry::{Mesh, Vec3};

use crate::part::is_size;
use crate::scene::{File, float, is_near, mesh_of, vec3, word};
use crate::{ChituboxError, Model, PartKind, Raft, RaftKind, Supports};

pub(crate) const MAGIC: u32 = 0xAB23_1253;
/// The magic, how many models and rafts there are, and where the table of each starts.
const HEADER_BYTES: usize = 40;
/// One model in the table: where it stands, and where its parts of the file are.
const ENTRY_BYTES: usize = 216;
const RAFT_BYTES: usize = 48;
/// Where the corners and the faces of a mesh are, and how many.
const MESH_BYTES: usize = 40;
const CORNER_BYTES: usize = 12;
const INDEX_BYTES: usize = 4;
/// What says where one body of a support is, and the body.
const LINK_BYTES: usize = 40;
const PART_BYTES: usize = 48;
/// The number of a body with four sides.
const SQUARE: u32 = 5;

/// Reads every model in the `.ctp` that `file` is, with its supports.
pub(crate) fn read<R: Read + Seek>(file: &mut File<R>) -> Result<Vec<Model>, ChituboxError> {
    let header = file.section("the header", 0, HEADER_BYTES as u64)?;
    let [models, rafts] = [4, 8].map(|at| u64::from(word(&header, at)));
    let table = models * ENTRY_BYTES as u64;
    let table = file.section("the table of models", long(&header, 24), table)?;
    let rafts = rafts * RAFT_BYTES as u64;
    let rafts = file.section("the table of rafts", long(&header, 32), rafts)?;

    // No two models share a mesh, so together they are no longer than the file.
    let mut unread = file.length;
    (table.as_chunks::<ENTRY_BYTES>().0.iter())
        .map(|entry| model(file, entry, &rafts, &mut unread))
        .collect()
}

fn model<R: Read + Seek>(
    file: &mut File<R>,
    entry: &[u8; ENTRY_BYTES],
    rafts: &[u8],
    unread: &mut u64,
) -> Result<Model, ChituboxError> {
    let name = file.section("the name of a model", long(entry, 184), long(entry, 176))?;
    let name = String::from_utf8_lossy(&name).into_owned();
    // Between the two, at 16, is how high the middle of the model is over its lowest point.
    let position = vec3(entry, 8).truncate();
    let lift_mm = float(entry, 20);
    let mesh = mesh(
        file,
        &format!("the mesh of {name}"),
        long(entry, 192),
        unread,
    )?
    .filter(|_| is_near(position.extend(lift_mm)))
    .ok_or_else(|| ChituboxError::BadMesh {
        model: name.clone(),
    })?;
    let mut supports =
        supports(file, &format!("the supports of {name}"), entry)?.ok_or_else(|| {
            ChituboxError::BadSupports {
                model: name.clone(),
            }
        })?;
    supports.raft = slab(rafts, word(entry, 4)).or_else(|| strips(&supports));
    Ok(Model {
        name,
        mesh,
        position,
        lift_mm,
        supports,
    })
}

/// The mesh listed at `at`, or `None` where it is none; what it takes is off `unread`, the bytes
/// all the meshes still to come have.
fn mesh<R: Read + Seek>(
    file: &mut File<R>,
    what: &str,
    at: u64,
    unread: &mut u64,
) -> Result<Option<Mesh>, ChituboxError> {
    let header = file.section(what, at, MESH_BYTES as u64)?;
    let [corners_at, corners, faces_at, indices] = [8, 16, 24, 32].map(|at| long(&header, at));
    let corners = corners.saturating_mul(CORNER_BYTES as u64);
    let indices = indices.saturating_mul(INDEX_BYTES as u64);
    *unread = unread
        .checked_sub(corners.saturating_add(indices))
        .ok_or_else(|| ChituboxError::Truncated {
            what: what.to_owned(),
        })?;
    let corners = file.section(what, corners_at, corners)?;
    let corners = corners.as_chunks::<CORNER_BYTES>().0;
    let indices = file.section(what, faces_at, indices)?;
    // Corners no face has are left in some meshes, and would count as part of the model.
    let of_faces = (indices.as_chunks::<INDEX_BYTES>().0.iter())
        .map(|index| corners.get(word(index, 0) as usize))
        .map(|corner| corner.map(|corner| vec3(corner, 0)));
    Ok(of_faces.collect::<Option<Vec<Vec3>>>().and_then(mesh_of))
}

/// The bodies listed for the model of `entry`, or `None` where one is damaged.
fn supports<R: Read + Seek>(
    file: &mut File<R>,
    what: &str,
    entry: &[u8; ENTRY_BYTES],
) -> Result<Option<Supports>, ChituboxError> {
    let links = long(entry, 208).saturating_mul(LINK_BYTES as u64);
    let links = file.section(what, long(entry, 200), links)?;
    let places: Vec<u64> = (links.as_chunks::<LINK_BYTES>().0.iter())
        .map(|link| long(link, 32))
        .collect();
    let mut supports = Supports::default();
    let (Some(first), Some(last)) = (places.iter().min(), places.iter().max()) else {
        return Ok(Some(supports));
    };
    // They lie one after another, so they are read at once.
    let length = (last - first).saturating_add(PART_BYTES as u64);
    let bytes = file.section(what, *first, length)?;
    for place in &places {
        let body = &bytes[(place - first) as usize..][..PART_BYTES];
        let is_square = word(body, 4) == SQUARE;
        if (supports.push(word(body, 0), body, is_square, float(body, 40))).is_none() {
            return Ok(None);
        }
    }
    Ok(Some(supports))
}

/// The raft in one piece listed for the model numbered `model`.
fn slab(rafts: &[u8], model: u32) -> Option<Raft> {
    let raft = (rafts.as_chunks::<RAFT_BYTES>().0.iter()).find(|raft| word(*raft, 28) == model)?;
    let thickness_mm = float(raft, 8);
    is_size(thickness_mm).then_some(Raft {
        kind: match word(raft, 0) {
            2 | 3 => RaftKind::Grid,
            _ => RaftKind::Slab,
        },
        thickness_mm,
    })
}

/// The raft whose pads and strips are among the bodies: as thick as their second size.
fn strips(supports: &Supports) -> Option<Raft> {
    let body = (supports.parts.iter()).find(|part| part.kind == PartKind::Raft)?;
    Some(Raft {
        kind: RaftKind::Strips,
        thickness_mm: body.radii_mm[1],
    })
}

fn long(bytes: &[u8], at: usize) -> u64 {
    u64::from(word(bytes, at)) | u64::from(word(bytes, at + 4)) << 32
}

#[cfg(test)]
mod tests;
