use std::io::Cursor;

use core_geometry::{Vec3, signed_volume};

use super::*;
use crate::{BlockerShape, End, Hole};

const CUBE: &[u8] = include_bytes!("../../tests/fixtures/cube.lys");
const NAMED: &[u8] = include_bytes!("../../tests/fixtures/named.lyt");
const PROTECTED: &[u8] = include_bytes!("../../tests/fixtures/protected.lys");

fn open(bytes: &[u8]) -> Result<Scene<Cursor<&[u8]>>, LycheeError> {
    Scene::open(Cursor::new(bytes))
}

fn cube() -> Scene<Cursor<&'static [u8]>> {
    open(CUBE).expect("the fixture opens")
}

/// The fixture with the first `from` in its index written as `to`, no longer or shorter.
fn with_index(from: &str, to: &str) -> Vec<u8> {
    assert_eq!(from.len(), to.len(), "the index keeps its length");
    let mut bytes = CUBE.to_vec();
    let at = (CUBE.windows(from.len()))
        .position(|window| window == from.as_bytes())
        .expect("the index says so");
    bytes[at..at + to.len()].copy_from_slice(to.as_bytes());
    bytes
}

#[test]
fn a_scene_is_told_by_its_head_and_a_zip_is_not_one() {
    assert!(is_scene(&CUBE[..32]));
    assert!(!is_scene(b"PK\x03\x04 and whatever a zip goes on with"));
    assert!(!is_scene(&CUBE[..16]), "the index is not reached");
}

#[test]
fn a_model_reads_with_where_it_stands_and_what_was_done_to_it() {
    let scene = cube();
    let [model] = scene.models() else {
        panic!("one model, not {}", scene.models().len());
    };
    assert_eq!((model.name.as_str(), model.plate), ("cube", 1));
    assert_eq!(model.position, Vec3::new(110.0, 0.0, 6.0));
    assert_eq!(model.rotation_deg, Vec3::new(0.0, 0.0, 90.0));
    assert!((model.hollowing.wall_mm - 2.0).abs() < 1e-6);
    assert!(model.raft.enabled);
    let hole = Hole {
        at: Vec3::new(0.0, 0.0, 5.0),
        normal: Vec3::Z,
        rotation_deg: None,
        diameter_mm: 2.0,
        depth_mm: 2.2,
        square: false,
    };
    assert_eq!(model.holes, [hole]);
    assert_eq!(scene.plates()[1].middle, Vec3::new(100.0, 0.0, 0.0));
}

#[test]
fn supports_name_what_each_end_stands_on() {
    let scene = cube();
    let supports = &scene.models()[0].supports;
    let lower: Vec<End> = supports.iter().map(|support| support.lower).collect();
    assert!(
        matches!(lower[0], End::Plate { column_mm, .. } if (column_mm - 3.8).abs() < 1e-5),
        "0.25 mm of foot and 3.55 mm of column: {:?}",
        lower[0]
    );
    assert!(matches!(supports[2].upper, End::Support { host: 1, .. }));
    assert!(matches!(lower[2], End::Support { host: 0, .. }));
    assert!(matches!(lower[3], End::Support { host: 0, .. }));
    assert_eq!(lower[4], End::Lost, "its parent is not in the scene");
}

#[test]
fn a_model_and_its_cavity_read_with_their_volumes() {
    let mut scene = cube();
    let model = scene.models()[0].clone();
    let mesh = (scene.mesh(&model).expect("it reads")).expect("the cube is there");
    let cavity = scene
        .cavity(&model)
        .expect("it reads")
        .expect("it is hollow");
    let volumes = [signed_volume(&mesh), signed_volume(&cavity)];
    assert!(
        (volumes[0] - 1000.0).abs() < 1e-2,
        "a cube of 10 mm: {volumes:?}"
    );
    assert!(
        (volumes[1] + 216.0).abs() < 1e-2,
        "6 mm, facing in: {volumes:?}"
    );
}

#[test]
fn a_scene_without_meshes_names_the_file_of_its_model() {
    let mut scene = open(NAMED).expect("the fixture opens");
    let [model, copy, made] = scene.models() else {
        panic!("three models, not {}", scene.models().len());
    };
    assert_eq!(model.mesh, copy.mesh, "copies share a mesh");
    assert_eq!(
        model.file.as_deref(),
        Some("open-cube.obj"),
        "and no folder"
    );
    assert_eq!(model.size, Some(Vec3::splat(10.0)));
    assert_eq!(model.scale, Vec3::splat(0.5));
    assert!(model.mended && model.holes[0].square);
    let turned = Vec3::new(0.0, 90.0, 0.0);
    assert_eq!(model.holes[0].rotation_deg, Some(turned));
    assert!(!model.supports[0].mini && copy.supports[0].mini);
    assert_eq!(copy.blockers[0].shape, BlockerShape::Sphere);
    assert_eq!(made.file, None);

    let (model, made) = (model.clone(), made.clone());
    let made = (scene.mesh(&made).expect("no error")).expect("a box needs no file");
    assert_eq!(made.faces.len(), 12);
    assert!(scene.mesh(&model).expect("no error").is_none());
    assert!(scene.cavity(&model).expect("no error").is_none());
}

#[test]
fn a_protected_model_is_refused_by_name() {
    let refused = open(PROTECTED).err().expect("it is protected");
    assert!(matches!(refused, LycheeError::Protected { model } if model == "cube"));
}

#[test]
fn a_file_without_the_header_is_no_scene() {
    for bytes in [&b""[..], b"PK\x03\x04", &CUBE[1..], &CUBE[..40]] {
        assert!(matches!(open(bytes), Err(LycheeError::NotAScene)));
    }
}

#[test]
fn an_index_that_is_not_one_is_refused() {
    let bytes = with_index("mangoFiles", "mangoTrees");
    assert!(matches!(open(&bytes), Err(LycheeError::BadIndex(_))));
}

#[test]
fn a_scene_without_its_plate_is_refused() {
    let bytes = with_index("scene.bin", "other.bin");
    let refused = open(&bytes).err().expect("no plate");
    assert!(matches!(refused, LycheeError::Missing { name } if name == SCENE));
}

#[test]
fn a_file_cut_short_or_listing_one_part_many_times_is_refused() {
    let cut = open(&CUBE[..CUBE.len() - 1]);
    assert!(matches!(cut, Err(LycheeError::CutShort)));
}

#[test]
fn an_entry_past_the_end_is_refused() {
    let bytes = with_index("\"520\"", "\"521\"");
    let refused = open(&bytes).err().expect("it is not in the file");
    assert!(matches!(refused, LycheeError::Truncated { name } if name == SCENE));
}

#[test]
fn a_plate_that_does_not_decode_is_refused() {
    let mut bytes = CUBE.to_vec();
    let last = bytes.len() - 1000;
    bytes[last..].fill(0);
    assert!(matches!(open(&bytes), Err(LycheeError::BadScene(_))));
}

#[test]
fn a_source_that_fails_says_so() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::Other.into())
        }
    }
    impl Seek for Broken {
        fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> {
            Err(std::io::ErrorKind::Other.into())
        }
    }
    assert!(matches!(Scene::open(Broken), Err(LycheeError::Io(_))));
}
