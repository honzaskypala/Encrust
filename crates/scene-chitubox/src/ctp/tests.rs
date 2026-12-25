use std::io::Cursor;

use super::*;

const CHITUBOX: &[u8] = include_bytes!("../../tests/fixtures/cube.chitubox");
/// What `CHITUBOX` holds, and a grid 1.5 mm thick listed for its first model but not counted.
const CTP: &[u8] = include_bytes!("../../tests/fixtures/cube.ctp");
/// Where the count of the rafts is.
const RAFTS: usize = 8;

fn read_bytes(bytes: &[u8]) -> Result<Vec<Model>, ChituboxError> {
    crate::read(Cursor::new(bytes))
}

/// Where the first model is listed, and what its entry says `at`.
fn entry() -> usize {
    long(CTP, 24) as usize
}

fn listed(at: usize) -> usize {
    long(CTP, entry() + at) as usize
}

/// The fixture with four other bytes `at`.
fn patched(at: usize, bytes: [u8; 4]) -> Vec<u8> {
    let mut patched = CTP.to_vec();
    patched[at..at + 4].copy_from_slice(&bytes);
    patched
}

#[test]
fn both_formats_hold_the_same() {
    let older = read_bytes(CHITUBOX).expect("the fixture is a project");
    let newer = read_bytes(CTP).expect("the fixture is a project");
    assert_eq!(newer, older);
}

#[test]
fn a_model_is_called_by_its_file_alone() {
    // Its name is `cube.stl`, whose first half is another's folder here.
    for (path, name) in [(*b"a/cu", "cu.stl"), (*b"C:\\u", "u.stl")] {
        let models = read_bytes(&patched(listed(184), path)).expect("only the name is another");
        assert_eq!(models[0].name, name);
    }
}

#[test]
fn a_corner_no_face_has_is_no_part_of_the_mesh() {
    // The first corner far off, and the faces that had it given the second.
    let mesh = listed(192);
    let (corners, faces) = (long(CTP, mesh + 8) as usize, long(CTP, mesh + 24) as usize);
    let mut bytes = patched(corners, 500.0_f32.to_le_bytes());
    for index in bytes[faces..faces + 36 * INDEX_BYTES].as_chunks_mut().0 {
        if *index == 0_u32.to_le_bytes() {
            *index = 1_u32.to_le_bytes();
        }
    }
    let models = read_bytes(&bytes).expect("it is a project");
    let bounds = models[0].mesh.aabb().expect("it has faces");
    assert!(bounds.maxs.x <= 5.0, "{bounds:?}");
}

#[test]
fn a_raft_in_one_piece_is_listed_for_its_model() {
    let models = read_bytes(&patched(RAFTS, [1, 0, 0, 0])).expect("it is a project");
    let grid = Raft {
        kind: RaftKind::Grid,
        thickness_mm: 1.5,
    };
    assert_eq!(models[0].supports.raft, Some(grid));
    assert_eq!(models[1].supports.raft, None);
}

#[test]
fn a_raft_of_strips_is_among_the_bodies() {
    let first = long(CTP, listed(200) + 32) as usize;
    let models = read_bytes(&patched(first, [6, 0, 0, 0])).expect("it is a project");
    let raft = models[0].supports.raft.expect("it has one");
    let body = models[0].supports.parts[0];
    assert_eq!(
        (raft.kind, raft.thickness_mm),
        (RaftKind::Strips, body.radii_mm[1])
    );
}

#[test]
fn a_file_cut_short_or_reaching_past_its_end_says_so() {
    let past = u32::MAX.to_le_bytes();
    let (mesh, links) = (listed(192), listed(200));
    // The counts of models and rafts, then the high half of a place or a count in each table.
    for at in [
        4,
        RAFTS,
        28,
        36,
        entry() + 180,
        mesh + 12,
        mesh + 20,
        mesh + 36,
        links + 36,
    ] {
        let read = read_bytes(&patched(at, past));
        assert!(
            matches!(read, Err(ChituboxError::Truncated { .. })),
            "{at}: {read:?}"
        );
    }
    let read = read_bytes(&CTP[..30]);
    assert!(
        matches!(read, Err(ChituboxError::Truncated { .. })),
        "{read:?}"
    );
}

#[test]
fn a_mesh_listed_over_and_over_is_refused() {
    // The mesh takes 240 bytes and an entry 216, so all of them are longer than the file.
    const MODELS: u8 = 200;
    let mut bytes = CTP.to_vec();
    for _ in 0..MODELS {
        bytes.extend_from_slice(&CTP[entry()..entry() + ENTRY_BYTES]);
    }
    bytes[4] = MODELS;
    bytes[24..32].copy_from_slice(&(CTP.len() as u64).to_le_bytes());
    let read = read_bytes(&bytes);
    assert!(
        matches!(read, Err(ChituboxError::Truncated { what }) if what == "the mesh of cube.stl")
    );
}

#[test]
fn a_damaged_mesh_is_refused() {
    let mesh = listed(192);
    let (corners, faces) = (long(CTP, mesh + 8) as usize, long(CTP, mesh + 24) as usize);
    for bytes in [
        patched(mesh + 32, [0; 4]),
        patched(mesh + 32, [35, 0, 0, 0]),
        patched(faces, [8, 0, 0, 0]),
        patched(corners, f32::NAN.to_le_bytes()),
        patched(entry() + 8, f32::INFINITY.to_le_bytes()),
    ] {
        let read = read_bytes(&bytes);
        assert!(matches!(read, Err(ChituboxError::BadMesh { model }) if model == "cube.stl"));
    }
}

#[test]
fn damaged_supports_are_refused() {
    let first = long(CTP, listed(200) + 32) as usize;
    for at in [first + 8, first + 32, first + 40] {
        let read = read_bytes(&patched(at, f32::NAN.to_le_bytes()));
        assert!(matches!(read, Err(ChituboxError::BadSupports { model }) if model == "cube.stl"));
    }
}
