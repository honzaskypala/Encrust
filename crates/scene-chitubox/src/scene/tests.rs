use std::io::Cursor;

use core_geometry::{Aabb, Vec2, Vec3};

use super::*;
use crate::{Part, PartKind, RaftKind};

const CUBE: &[u8] = include_bytes!("../../tests/fixtures/cube.chitubox");
/// Where the first model of the fixture is listed, and where its supports and their parts are.
const ENTRY: usize = 16;
const SUPPORTS: usize = 1808;
const PARTS: usize = SUPPORTS + 436;
/// Where the mesh of that model is.
const MESH: usize = 1376;

fn read_bytes(bytes: &[u8]) -> Result<Vec<Model>, ChituboxError> {
    read(Cursor::new(bytes))
}

/// The fixture with `value` written over the four bytes at `at`.
fn patched(at: usize, value: [u8; 4]) -> Vec<u8> {
    let mut bytes = CUBE.to_vec();
    bytes[at..at + 4].copy_from_slice(&value);
    bytes
}

#[test]
fn a_model_is_read_where_it_stands() {
    let models = read_bytes(CUBE).expect("the fixture is a project");
    let [cube, tile] = models.as_slice() else {
        panic!("two models are on the plate, not {}", models.len());
    };
    assert_eq!(
        (cube.name.as_str(), tile.name.as_str()),
        ("cube.stl", "tile.stl")
    );
    assert_eq!((cube.position, cube.lift_mm), (Vec2::new(10.0, -5.0), 5.0));
    let bounds = Aabb::new(Vec3::splat(-5.0), Vec3::splat(5.0));
    assert_eq!(cube.mesh.aabb(), Some(bounds));
    assert_eq!(cube.mesh.faces.len(), 12);
    assert_eq!(tile.supports, Supports::default());
}

#[test]
fn a_model_is_called_by_its_file_alone() {
    // An older release wrote the whole path, of a machine with either kind of slash.
    for path in [b"C:/a/b.stl\0", b"C:\\a\\b.stl\0"] {
        let mut bytes = CUBE.to_vec();
        bytes[ENTRY..ENTRY + path.len()].copy_from_slice(path);
        let models = read_bytes(&bytes).expect("only the name is another");
        assert_eq!(models[0].name, "b.stl");
    }
}

#[test]
fn a_support_is_read_a_body_at_a_time() {
    let models = read_bytes(CUBE).expect("the fixture is a project");
    let supports = &models[0].supports;
    assert_eq!((supports.parts.len(), supports.unknown), (11, 0));
    assert_eq!(
        supports.parts[1],
        Part {
            kind: PartKind::Tip,
            ends: [Vec3::new(-3.0, -3.0, -4.85), Vec3::new(-3.0, -3.0, -7.0)],
            radii_mm: [0.2, 0.5],
            depth_mm: 0.4,
            is_square: false,
        }
    );
    let foot = supports.parts[4];
    assert_eq!((foot.kind, foot.radii_mm), (PartKind::Foot, [3.0, 2.0]));
}

#[test]
fn a_raft_is_what_its_body_was_drawn_as() {
    let models = read_bytes(CUBE).expect("the fixture is a project");
    assert_eq!(models[0].supports.raft, None);
    // The first part made a raft drawn as the cube is, of 12 faces and 10 mm high.
    let mut laid = patched(PARTS + 4, 6_u32.to_le_bytes());
    laid[PARTS + 40..PARTS + 44].copy_from_slice(&(MESH as u32).to_le_bytes());
    laid[PARTS + 44..PARTS + 48].copy_from_slice(&432_u32.to_le_bytes());
    let models = read_bytes(&laid).expect("a raft is a part");
    let raft = models[0].supports.raft.expect("it has one");
    assert_eq!((raft.kind, raft.thickness_mm), (RaftKind::Slab, 10.0));
}

#[test]
fn a_part_of_an_unknown_kind_is_counted() {
    let models = read_bytes(&patched(PARTS + 4, 99_u32.to_le_bytes())).expect("it is passed over");
    let supports = &models[0].supports;
    assert_eq!((supports.parts.len(), supports.unknown), (10, 1));
}

#[test]
fn another_file_is_not_a_project() {
    for bytes in [&b"solid cube"[..], b"", &CUBE[..8]] {
        assert!(matches!(read_bytes(bytes), Err(ChituboxError::NotAScene)));
    }
}

#[test]
fn a_file_cut_short_says_so() {
    let endless = patched(4, u32::MAX.to_le_bytes());
    let meshes = patched(ENTRY + 276, u32::MAX.to_le_bytes());
    let parts = patched(SUPPORTS, u32::MAX.to_le_bytes());
    for bytes in [&CUBE[..1500], &endless, &meshes, &parts] {
        assert!(matches!(
            read_bytes(bytes),
            Err(ChituboxError::Truncated { .. })
        ));
    }
}

#[test]
fn supports_listed_over_and_over_are_refused() {
    // The supports of a model take 800 bytes and its entry 680, so all are longer than the file
    // though the mesh, cut to one face, is not.
    const MODELS: usize = 200;
    let mut bytes = CUBE.to_vec();
    let mut entry = CUBE[ENTRY..ENTRY + ENTRY_BYTES].to_vec();
    entry[NAME_BYTES + 20..NAME_BYTES + 24].copy_from_slice(&36_u32.to_le_bytes());
    bytes[4..8].copy_from_slice(&(MODELS as u32).to_le_bytes());
    bytes[8..12].copy_from_slice(&(CUBE.len() as u32).to_le_bytes());
    bytes.extend(entry.repeat(MODELS));
    let read = read_bytes(&bytes);
    assert!(matches!(read, Err(ChituboxError::Truncated { .. })));
}

#[test]
fn a_damaged_mesh_is_refused() {
    for bytes in [
        patched(ENTRY + 276, 35_u32.to_le_bytes()),
        patched(ENTRY + 276, [0; 4]),
        patched(ENTRY + 256, f32::NAN.to_le_bytes()),
        patched(MESH, f32::INFINITY.to_le_bytes()),
        patched(MESH, f32::NAN.to_le_bytes()),
    ] {
        let read = read_bytes(&bytes);
        assert!(matches!(read, Err(ChituboxError::BadMesh { model }) if model == "cube.stl"));
    }
}

#[test]
fn damaged_supports_are_refused() {
    for bytes in [
        patched(PARTS + 8, f32::NAN.to_le_bytes()),
        patched(PARTS + 32, (-1.0_f32).to_le_bytes()),
        patched(PARTS + 48, f32::NAN.to_le_bytes()),
        // A record that is no part would otherwise end them without a word.
        patched(PARTS + 72, [0; 4]),
    ] {
        let read = read_bytes(&bytes);
        assert!(matches!(read, Err(ChituboxError::BadSupports { model }) if model == "cube.stl"));
    }
}

/// A source whose bytes cannot be read.
struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

impl Seek for Broken {
    fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> {
        Ok(HEADER_BYTES as u64)
    }
}

#[test]
fn a_failing_disk_is_reported() {
    assert!(matches!(read(Broken), Err(ChituboxError::Io(_))));
}
