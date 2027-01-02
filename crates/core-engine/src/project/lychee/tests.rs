use core_geometry::{Vec3, cuboid, signed_volume};
use core_mesh_io::{ExportPart, MeshFormat, mesh_bytes};
use core_supports::{Profiles, SupportTree, standing_on};
use scene_lychee::End;

use super::super::{OPENS, load};
use super::*;

const SCENE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../scene-lychee/tests/fixtures/cube.lys"
);

/// The fixture: a hollow cube of 10 mm turned 90 degrees, its underside at 6 mm.
fn opened() -> Project {
    let mut project = load(std::path::Path::new(SCENE)).expect("the fixture opens as a project");
    project.stand_on([80.0, 60.0]);
    project
}

fn on_plate_of_80_by_60(model: &Model, scene: &Scene<std::fs::File>, mesh: &Mesh) -> Transform {
    let mut transform = placement(model, scene.plates().get(model.plate), mesh);
    transform.translation += Vec3::new(40.0, 30.0, 0.0);
    transform
}

fn near(a: Vec3, b: Vec3) -> bool {
    a.distance(b) < 1e-3
}

/// The joints of `tree` on the plate, bottom up from what it stands on.
fn on_plate(project: &Project, tree: &SupportTree) -> (Vec3, Vec<Vec3>) {
    let placed = tree.moved(project.manifest.objects[0].transform.to_matrix());
    let joints = placed.nodes().iter().map(|node| node.position).collect();
    (placed.landing().base, joints)
}

/// A cube of 10 mm Lychee made itself, on the first plate.
pub(super) fn made_box() -> Model {
    let file = std::fs::File::open(SCENE.replace("cube.lys", "named.lyt")).expect("the fixture");
    let mut made = Scene::open(file).expect("opens").models()[2].clone();
    made.plate = 0;
    made
}

#[test]
fn a_model_stands_as_far_from_the_middle_of_its_plate_as_in_lychee() {
    let project = opened();
    let object = &project.manifest.objects[0];
    let bounds = placed_aabb(&project.models[0].source, object.transform).expect("a cube");
    // 10 mm right of the middle of a plate of 80 by 60 mm.
    assert!(near(bounds.mins, Vec3::new(45.0, 25.0, 6.0)), "{bounds:?}");
    assert!(near(bounds.maxs, Vec3::new(55.0, 35.0, 16.0)), "{bounds:?}");
    assert_eq!((object.plate, project.manifest.plates.len()), (1, 2));
    let lift_mm = object.lift_mm.expect("it stands over its raft");
    let raft_mm = object.supports.raft_lift_mm;
    assert!(
        raft_mm > 0.0 && (raft_mm + lift_mm - 6.0).abs() < 1e-3,
        "{raft_mm} and {lift_mm} mm"
    );
}

#[test]
fn a_trunk_and_the_branch_on_it_are_one_tree_standing_where_they_stood() {
    let project = opened();
    let trees = &project.manifest.objects[0].supports.frozen;
    assert_eq!(
        trees.len(),
        2,
        "two trunks, the brace between them left out"
    );
    assert_eq!(trees[0].tip_count(), 2);
    let named: Vec<usize> = trees[0].points().collect();
    assert_ne!(named[0], named[1], "a drag finds its tip by this");
    assert_eq!(trees[1].tip_count(), 1);

    // The foot at (3, 0) before the turn about z is at (0, 3) after it.
    let (base, joints) = on_plate(&project, &trees[0]);
    assert!(near(base, Vec3::new(50.0, 33.0, 0.0)), "{base}");
    for joint in [
        Vec3::new(50.0, 33.0, 2.0),
        Vec3::new(50.0, 33.0, 4.0),
        Vec3::new(50.0, 33.0, 6.0),
        Vec3::new(49.0, 33.0, 2.0),
        Vec3::new(47.0, 33.0, 4.0),
        Vec3::new(47.0, 33.0, 6.0),
    ] {
        assert!(
            joints.iter().any(|at| near(*at, joint)),
            "no joint at {joint} among {joints:?}"
        );
    }
}

/// Bracing ends at a trunk's lowest branch, which would leave a tall one free to sway.
#[test]
fn a_branch_low_on_a_tall_trunk_stands_on_it_so_the_trunk_is_braced_to_its_top() {
    let mut scene = Scene::open(std::fs::File::open(SCENE).expect("it is there")).expect("opens");
    let mut model = scene.models()[0].clone();
    let mesh = (scene.mesh(&model).expect("it reads")).expect("the cube");
    model.position.z += 20.0;
    let End::Plate { column_mm, .. } = &mut model.supports[0].lower else {
        panic!("the first support is a trunk");
    };
    *column_mm += 20.0;
    let End::Support { at, .. } = &mut model.supports[3].lower else {
        panic!("the fourth stands on it");
    };
    at.z -= 12.0;
    let transform = on_plate_of_80_by_60(&model, &scene, &mesh);
    let groups = Groups::of(model.supports.iter());
    let stood = stand(&model, transform, Raft::default(), &groups);

    let placed: Vec<SupportTree> = (stood.trees.iter())
        .map(|tree| tree.moved(transform.to_matrix()))
        .collect();
    let top = placed[0].root().position;
    assert!(
        near(top, Vec3::new(50.0, 33.0, 24.0)),
        "the trunk's top, not {top}"
    );
    let seat = placed[1].landing();
    assert!(
        seat.on_support && near(seat.base, Vec3::new(50.0, 33.0, 10.0)),
        "{seat:?}"
    );
    let table: Vec<_> = groups
        .table()
        .into_iter()
        .map(|group| group.profile)
        .collect();
    let profiles = Profiles::new(&table).expect("the profiles hold");
    assert_eq!(
        standing_on(&placed, 0, profiles),
        [1],
        "it goes where the trunk is carried"
    );
}

/// Lychee's column is one width up to where it leans, and all above that is a pillar's.
#[test]
fn a_column_wider_than_its_pillar_stands_as_wide() {
    let mut scene = Scene::open(std::fs::File::open(SCENE).expect("it is there")).expect("opens");
    let mut model = scene.models()[0].clone();
    let mesh = (scene.mesh(&model).expect("it reads")).expect("the cube");
    model.supports[0].column_diameter_mm = 2.4;
    let transform = on_plate_of_80_by_60(&model, &scene, &mesh);
    let groups = Groups::of(model.supports.iter());
    let stood = stand(&model, transform, Raft::default(), &groups);

    let nodes = stood.trees[0].nodes();
    // Its foot is right under its neck, at 4 mm: there is no leaning part.
    let column =
        |node: &&core_supports::TreeNode| node.position.truncate() == nodes[0].position.truncate();
    let top = nodes
        .iter()
        .filter(column)
        .rfind(|node| node.point.is_none());
    for node in [&nodes[0], top.expect("its neck")] {
        assert!((node.radius_mm - 1.2).abs() < 1e-6, "its column: {node:?}");
    }
    let tip = nodes.iter().find(|node| node.point.is_some());
    let pillar_mm = model.supports[0].pillar_diameter_mm;
    assert!((tip.expect("a contact").radius_mm - pillar_mm / 2.0).abs() < 1e-6);
    let group = groups.number(&model.supports[0]);
    let profile = &groups.table()[usize::from(group)].profile;
    assert!(
        (profile.trunk_base_radius_mm(2.0, 1) - 1.2).abs() < 1e-6,
        "its foot"
    );
}

#[test]
fn a_strut_that_leans_down_from_its_column_is_no_wider_than_a_pillar() {
    let mut scene = Scene::open(std::fs::File::open(SCENE).expect("it is there")).expect("opens");
    let mut model = scene.models()[0].clone();
    let mesh = (scene.mesh(&model).expect("it reads")).expect("the cube");
    model.supports.truncate(1);
    model.supports[0].column_diameter_mm = 2.4;
    let pillar_mm = model.supports[0].pillar_diameter_mm;
    let End::Plate { at, column_mm } = &mut model.supports[0].lower else {
        panic!("the first support is a trunk");
    };
    // The neck is at 4 mm, under the top of the column beside it.
    at.x += 3.0;
    *column_mm = 5.0;
    let transform = on_plate_of_80_by_60(&model, &scene, &mesh);
    let groups = Groups::of(model.supports.iter());
    let stood = stand(&model, transform, Raft::default(), &groups);
    let widths = (stood.trees[0].nodes().iter()).map(|node| 2.0 * node.radius_mm);
    assert_eq!(widths.collect::<Vec<_>>(), [2.4, pillar_mm, pillar_mm]);
}

#[test]
fn a_buttress_stands_where_it_stood_though_it_holds_no_tip() {
    let mut scene = Scene::open(std::fs::File::open(SCENE).expect("it is there")).expect("opens");
    let mut model = scene.models()[0].clone();
    let mesh = (scene.mesh(&model).expect("it reads")).expect("the cube");
    let buttress = (model.supports.iter_mut())
        .find(|support| !matches!(support.upper, End::Model { .. }))
        .expect("the brace between the trunks");
    let End::Support { at: held, .. } = buttress.upper else {
        panic!("it ends on a trunk");
    };
    buttress.lower = End::Plate {
        at: Vec3::new(3.0, -5.0, 0.0),
        column_mm: 1.5,
    };
    let transform = on_plate_of_80_by_60(&model, &scene, &mesh);

    let stood = stand(
        &model,
        transform,
        Raft::default(),
        &Groups::of(model.supports.iter()),
    );

    assert_eq!((stood.trees.len(), stood.left_out), (3, 0));
    let buttress = (stood.trees.iter())
        .find(|tree| tree.tip_count() == 0)
        .expect("the buttress")
        .moved(transform.to_matrix());
    let (foot, column) = (buttress.landing().base, buttress.root().position);
    assert!(near(foot, Vec3::new(55.0, 33.0, 0.0)), "{foot}");
    assert!(near(column, Vec3::new(55.0, 33.0, 1.5)), "{column}");
    let held = transform.to_matrix().transform_point3(held);
    let top = buttress.nodes().last().expect("its joints").position;
    assert!(near(top, held), "{top} rather than {held}");
}

#[test]
fn a_support_too_low_for_a_trunk_is_left_to_grow_again() {
    let mut scene = Scene::open(std::fs::File::open(SCENE).expect("it is there")).expect("opens");
    let mut model = scene.models()[0].clone();
    let mesh = (scene.mesh(&model).expect("it reads")).expect("the cube");
    // The contacts under the cube come to 0.5 mm, inside its raft of 0.7 mm.
    model.position.z = 0.5;
    let transform = placement(&model, None, &mesh);
    let groups = Groups::of(model.supports.iter());

    let stood = stand(&model, transform, raft(&model.raft), &groups);

    assert!(stood.trees.is_empty(), "no trunk runs up from the raft");
    assert_eq!((stood.points.len(), stood.left_out), (4, 1));
}

#[test]
fn every_group_of_a_scene_is_a_profile_encrust_takes() {
    let scene = Scene::open(std::fs::File::open(SCENE).expect("it is there")).expect("opens");
    let supports = &scene.models()[0].supports;
    // As drawn, and with every size at nought or huge, which a scene may hold and a profile may not.
    let [none, huge] = [0.0, 500.0].map(|size| scene_lychee::Support {
        contact_diameter_mm: size,
        contact_depth_mm: size,
        head_mm: size,
        pillar_diameter_mm: size,
        column_diameter_mm: size,
        foot_diameter_mm: size,
        foot_thickness_mm: size,
        ..supports[0]
    });
    let thick = raft(&scene_lychee::Raft {
        enabled: true,
        style: "cube".to_owned(),
        thickness_mm: 500.0,
    });
    for mut group in Groups::of(supports.iter().chain([&none, &huge])).table() {
        group.profile.raft = thick;
        let path = std::path::Path::new(&group.name);
        let text = group.profile.to_toml_string(path).expect("it writes");
        printer_profiles::SupportProfile::from_toml_str(&text, path).expect("it is valid");
    }
}

#[test]
fn a_support_whose_host_is_gone_is_left_to_grow_again() {
    let project = opened();
    let points = &project.manifest.objects[0].supports.points;
    assert_eq!(points.len(), 1);
    assert!(near(points[0].contact, Vec3::new(-3.0, -3.0, -5.0)));
}

#[test]
fn a_cavity_is_kept_as_lychee_built_it() {
    let project = opened();
    let built = (project.manifest.objects[0].hollow.built.as_ref()).expect("it is hollow");
    assert_eq!(built.cavity_faces, 12..24);
    assert!((built.cavity_mm3 - 216.0).abs() < 1e-2, "6 mm cubed");
    assert!((built.wall.thickness_mm - 2.0).abs() < 1e-6);
    let shell = project.models[0].shell.as_ref().expect("its mesh");
    assert!((signed_volume(shell) - 784.0).abs() < 1e-2, "1000 less 216");
}

#[test]
fn a_scene_brings_its_groups_raft_and_holes_and_no_plugs() {
    let project = opened();
    let manifest = &project.manifest;
    let group = &manifest.supports.groups[0].profile;
    assert!((group.tip.contact_diameter_mm - 0.3).abs() < 1e-6);
    assert!((group.top.length_mm - 2.0).abs() < 1e-6);
    assert!(group.bracing.enabled && !group.bracing.buttress.enabled);
    assert!((group.bracing.diameter_mm - 0.8).abs() < 1e-6);
    let raft = manifest.objects[0].own_raft.expect("a raft of its own");
    assert!(raft.enabled && (raft.thickness_mm - 0.7).abs() < 1e-6);
    assert_eq!(manifest.objects[0].hollow.drains.len(), 1);
    assert!(!manifest.drain.plugs);
}

/// Two copies at half size of a cube of 10 mm, open at the top, which the scene only names.
#[test]
fn a_model_named_by_its_file_is_read_mended_and_hollowed() {
    let mut project = load(std::path::Path::new(
        &SCENE.replace("cube.lys", "named.lyt"),
    ))
    .expect("its model lies beside it");
    project.stand_on([80.0, 60.0]);
    let [first, second, made] = &project.models[..] else {
        panic!("three models, not {}", project.models.len());
    };
    assert!(std::sync::Arc::ptr_eq(&first.source, &second.source));
    assert!(
        (signed_volume(&first.source) - 1000.0).abs() < 1e-2,
        "closed"
    );

    let object = &project.manifest.objects[0];
    let bounds = placed_aabb(&first.source, object.transform).expect("a cube");
    // In the middle of a plate of 80 by 60 mm, 5 mm wide.
    assert!(near(bounds.mins, Vec3::new(37.5, 27.5, 4.0)), "{bounds:?}");
    let (_, joints) = on_plate(&project, &object.supports.frozen[0]);
    let tip = Vec3::new(41.5, 30.0, 4.0);
    assert!(joints.iter().any(|at| near(*at, tip)), "{joints:?}");

    let built = object.hollow.built.as_ref().expect("it is hollowed");
    let asked = object.own_hollow.as_ref().expect("numbers of its own");
    assert!(
        (asked.thickness_mm - 1.0).abs() < 1e-6,
        "not the 2 mm of a new plate"
    );
    // Within a wall of 1 mm lies a cube of 3 mm, whose edges the lattice rounds off.
    assert!(
        (18.0..=27.0).contains(&built.cavity_mm3),
        "a cavity of {} mm3",
        built.cavity_mm3
    );
    // 2 mm across a side on the plate is 4 mm in the model, and that over its corners.
    let across = object.hollow.drains[0].diameter_mm;
    assert!(
        (across - 4.0 * std::f32::consts::SQRT_2).abs() < 1e-4,
        "{across}"
    );

    // A ball of 3 mm in radius at half size takes 1.5 mm of the second cavity.
    let kept = &project.manifest.objects[1].hollow;
    let kept_mm3 = kept.built.as_ref().expect("it is hollowed").cavity_mm3;
    assert_eq!(kept.blockers.len(), 1);
    assert!(
        built.cavity_mm3 - kept_mm3 > 8.0,
        "a blocker leaves {kept_mm3} mm3"
    );

    let bounds = placed_aabb(&made.source, project.manifest.objects[2].transform).expect("a box");
    let size = bounds.maxs - bounds.mins;
    assert!(near(size, Vec3::new(10.0, 5.0, 2.0)), "{size:?}");
}

#[test]
fn a_mesh_with_seams_is_stitched_as_it_is_read() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../encrust-cli/tests/fixtures/seamed-box.stl"
    );
    let bytes = std::fs::read(file).expect("the fixture reads");
    let model = Model {
        file: Some("seamed-box.stl".into()),
        relative: None,
        size: None,
        ..made_box()
    };
    let mesh = bodies::from_file(&[&model], &|_| Some(bytes.clone())).expect("a box");

    let body = Body::sound(&mesh);

    assert_eq!(body.summary.seams_stitched, 4);
    assert!(body.summary.diagnostics.is_sound());
}

#[test]
fn a_mini_support_runs_straight_between_its_ends() {
    let mut scene = Scene::open(std::fs::File::open(SCENE).expect("it is there")).expect("opens");
    let mut model = scene.models()[0].clone();
    let mesh = (scene.mesh(&model).expect("it reads")).expect("the cube");
    let transform = on_plate_of_80_by_60(&model, &scene, &mesh);
    // The branch on the first trunk, whose ends face down and sideways.
    model.supports[3].mini = true;
    let groups = Groups::of(model.supports.iter());
    let stood = stand(&model, transform, Raft::default(), &groups);
    let placed = stood.trees[0].moved(transform.to_matrix());
    let (low, tip) = (Vec3::new(50.0, 33.0, 2.0), Vec3::new(47.0, 33.0, 6.0));
    let along = (tip - low).normalize();
    let bends = (placed.nodes().iter().map(|node| node.position))
        .filter(|at| at.x < 49.9)
        .inspect(|at| {
            let off = (*at - low).cross(along).length();
            assert!(off < 1e-3, "{at} is {off} mm off the line");
        });
    assert_eq!(bends.count(), 3, "two bends and the contact");
}

#[test]
fn a_raft_is_a_slab_of_the_outline_it_had_and_a_net_of_lines_joins_the_feet() {
    let taken = |style: &str| {
        let taken = raft(&scene_lychee::Raft {
            enabled: true,
            thickness_mm: 1.0,
            style: style.to_owned(),
        });
        (taken.style, taken.shape)
    };
    let shaped = (RaftStyle::Skates, RaftShape::Hull);
    for style in [
        "vectoriel",
        "vectorielWall",
        "pixelate",
        "pixelateRound",
        "cylinder",
    ] {
        assert_eq!(taken(style), shaped, "{style}");
    }
    for style in ["cube", "rectangle"] {
        assert_eq!(
            taken(style),
            (RaftStyle::Skates, RaftShape::Rectangle),
            "{style}"
        );
    }
    assert_eq!(taken("grid"), (RaftStyle::Grid, RaftShape::Rectangle));
    assert_eq!(taken("triangle").0, RaftStyle::Connected);
}

/// A text is drawn by Lychee, so a scene without meshes says nothing of its shape.
#[test]
fn a_model_with_neither_mesh_nor_file_is_refused() {
    let file = std::fs::File::open(SCENE.replace("cube.lys", "named.lyt")).expect("the fixture");
    let mut scene = Scene::open(file).expect("opens");
    let mut text = scene.models()[2].clone();
    text.primitive = None;
    let refused = bodies(&mut scene, &[text], &|_| None).map(|_| ());
    assert!(
        matches!(refused, Err(ProjectError::ModelNotKept { .. })),
        "{refused:?}"
    );
}
#[test]
fn a_model_that_is_nowhere_is_asked_for_by_name() {
    let bytes = std::fs::read(SCENE.replace("cube.lys", "named.lyt")).expect("the fixture");
    let refused = super::super::read_from(std::io::Cursor::new(&bytes[..]));
    assert!(
        matches!(&refused, Err(ProjectError::ModelNotFound { file, .. }) if file == "open-cube.obj"),
        "{:?}",
        refused.err()
    );
    let with = |file: &'static [u8]| {
        super::super::read_with(std::io::Cursor::new(&bytes[..]), &|_| Some(file.to_vec()))
    };
    let garbled = with(b"f 1 2 3");
    assert!(
        matches!(garbled, Err(ProjectError::Model(_))),
        "no vertices"
    );
    let other = with(b"v 0 0 0\nv 9 0 0\nv 0 9 9\nf 1 2 3\n");
    assert!(
        matches!(other, Err(ProjectError::OtherModel { .. })),
        "9 mm is not the 10 mm the scene was made with"
    );
    // As large as the cube, but 3.5 mm from the contact on its underside.
    let slanted = with(b"v 0 0 10\nv 10 0 10\nv 0 10 0\nf 1 2 3\n");
    assert!(
        matches!(slanted, Err(ProjectError::OtherModel { .. })),
        "no support meets it"
    );
}

#[test]
fn a_model_is_looked_for_where_the_scene_says_and_then_beside_it() {
    let file = std::fs::File::open(SCENE.replace("cube.lys", "named.lyt")).expect("the fixture");
    let cube = std::fs::read(SCENE.replace("cube.lys", "open-cube.obj")).expect("its model");
    let other = b"v 0 0 0\nv 9 0 0\nv 0 9 9\nf 1 2 3\n".to_vec();
    let mut scene = Scene::open(file).expect("opens");
    let mut models = scene.models()[..1].to_vec();
    models[0].relative = Some("../open-cube.obj".to_owned());
    let mut read = |there: Option<&Vec<u8>>, beside: Option<&Vec<u8>>| {
        let asked = std::cell::RefCell::new(Vec::new());
        let found = bodies(&mut scene, &models, &|name| {
            asked.borrow_mut().push(name.to_owned());
            (if name.starts_with("..") {
                there
            } else {
                beside
            })
            .cloned()
        });
        (found.map(|_| ()), asked.into_inner())
    };
    let both = ["../open-cube.obj", "open-cube.obj"];

    let (found, asked) = read(Some(&cube), Some(&other));
    assert!(found.is_ok() && asked == both[..1], "{found:?} {asked:?}");
    let (found, asked) = read(None, Some(&cube));
    assert!(found.is_ok() && asked == both, "{found:?} {asked:?}");
    let (found, _) = read(Some(&other), Some(&cube));
    assert!(found.is_ok(), "another model is passed over: {found:?}");
    let (found, _) = read(Some(&other), None);
    assert!(
        matches!(&found, Err(ProjectError::OtherModel { file, .. }) if file == both[0]),
        "{found:?}"
    );
    let (found, _) = read(None, None);
    assert!(
        matches!(&found, Err(ProjectError::ModelNotFound { file, .. }) if file == both[0]),
        "{found:?}"
    );
}

#[test]
fn the_files_beside_a_scene_are_those_of_the_models_it_has_no_mesh_of() {
    use super::super::files_beside;
    let named = SCENE.replace("cube.lys", "named.lyt");
    let model = std::path::PathBuf::from(SCENE.replace("cube.lys", "open-cube.obj"));
    let beside = files_beside(std::path::Path::new(&named)).expect("the fixture opens");
    assert!(!beside.is_empty() && beside.iter().all(|file| *file == model));
    let whole = files_beside(std::path::Path::new(SCENE)).expect("the fixture opens");
    assert_eq!(whole, Vec::<std::path::PathBuf>::new());
}

#[test]
fn boxes_under_one_name_keep_their_own_sizes() {
    let file = std::fs::File::open(SCENE.replace("cube.lys", "named.lyt")).expect("the fixture");
    let mut scene = Scene::open(file).expect("opens");
    let small = scene.models()[2].clone();
    let mut large = small.clone();
    let size = Vec3::splat(20.0);
    large.size = Some(size);
    large.primitive = Some(scene_lychee::Primitive::Box { size });
    let models = [small, large];
    let bodies = bodies(&mut scene, &models, &|_| None).expect("a box needs no file");
    let volume = |model| signed_volume(&bodies[&key(model)].source);
    assert!((volume(&models[0]) - 1000.0).abs() < 1e-2, "10 mm cubed");
    assert!((volume(&models[1]) - 8000.0).abs() < 1e-1, "20 mm cubed");
}

#[test]
fn a_hole_stands_nowhere_but_in_what_it_was_taken_out_of() {
    let body = Body::sound(&core_geometry::cuboid(Vec3::splat(-5.0), Vec3::splat(5.0)));
    let solid = Model {
        scale: Vec3::ONE,
        rotation_deg: Vec3::ZERO,
        ..made_box()
    };
    let hole = Model {
        is_hole: true,
        scale: Vec3::new(0.4, 0.4, 2.0),
        ..solid.clone()
    };
    let groups = Groups::of(std::iter::empty());
    let (objects, meshes) =
        stood(&[solid, hole], &[], &[&body, &body], &groups).expect("they are sound");
    assert_eq!((objects.len(), meshes.len()), (1, 1));
    let volume = signed_volume(&meshes[0].source);
    assert!(
        (volume - 840.0).abs() < 1e-2,
        "less 4 x 4 x 10 mm: {volume}"
    );
}

#[test]
fn a_lattice_is_the_scaffold_of_struts_of_the_same_section() {
    let said = r#"{"enabled": true, "outer": 1.0, "infillEnabled": true,
        "infillStrut": {"mm": 2.0, "interval": 8.0}}"#;
    let hollowing = serde_json::from_str(said).expect("it reads");
    let infill = infill(&hollowing).expect("it is filled");
    assert_eq!(infill.pattern, core_volume::InfillPattern::Scaffold);
    let section_mm2 = infill.wall_mm().powi(2);
    let round_mm2 = std::f32::consts::PI;
    assert!((section_mm2 - round_mm2).abs() < 1e-2, "{section_mm2} mm2");
}

#[test]
fn a_cell_no_infill_may_have_is_taken_to_the_nearest_it_may() {
    let filled = |interval: f32| {
        let said = format!(
            r#"{{"enabled": true, "outer": 1.0, "infillEnabled": true,
                "infillStrut": {{"mm": 0.5, "interval": {interval}}}}}"#
        );
        let hollowing = serde_json::from_str(&said).expect("it reads");
        infill(&hollowing).expect("it is filled")
    };
    let [least, within, most] = [1.0, 8.0, 1e6].map(filled);
    assert_eq!(
        [least.cell_mm, within.cell_mm, most.cell_mm],
        [2.0, 8.0, 40.0]
    );
    let off_mm = (most.wall_mm() - within.wall_mm()).abs();
    assert!(off_mm < 1e-2, "struts as thick, not {off_mm} mm off");
}

#[test]
fn props_inside_the_cavity_do_not_speak_against_the_file() {
    let file = std::fs::File::open(SCENE.replace("cube.lys", "named.lyt")).expect("the fixture");
    let cube = std::fs::read(SCENE.replace("cube.lys", "open-cube.obj")).expect("its model");
    let mut scene = Scene::open(file).expect("opens");
    let mut model = scene.models()[0].clone();
    let inside = End::Model {
        at: Vec3::ZERO,
        normal: Vec3::Z,
        head_mm: 1.0,
    };
    let mut prop = model.supports[0];
    (prop.upper, prop.lower) = (inside, inside);
    model.supports.extend([prop; 3]);
    let models = [model];
    assert!(bodies(&mut scene, &models, &|_| Some(cube.clone())).is_ok());
}

/// The first model of the fixture, whose file is 10 mm across, on trunks that touch it `at`, named as an STL.
fn touched(at: &[Vec3]) -> Model {
    let file = std::fs::File::open(SCENE.replace("cube.lys", "named.lyt")).expect("the fixture");
    let mut model = Scene::open(file).expect("opens").models()[0].clone();
    let trunk = model.supports[0];
    let on = |at: &Vec3| scene_lychee::Support {
        upper: End::Model {
            at: *at,
            normal: Vec3::NEG_Z,
            head_mm: 1.0,
        },
        ..trunk
    };
    model.supports = at.iter().map(on).collect();
    (model.file, model.relative) = (Some("model.stl".into()), None);
    model
}

/// A step as large as the cube of the fixture, high towards `-x` or, mirrored, towards `+x`.
fn step(mirrored: bool) -> Vec<u8> {
    let left = if mirrored { 0.0 } else { -5.0 };
    let mut step = cuboid(Vec3::splat(-5.0), Vec3::new(5.0, 5.0, 0.0));
    let (from, to) = (Vec3::new(left, -5.0, 0.0), Vec3::new(left + 5.0, 5.0, 5.0));
    step.append(&cuboid(from, to));
    stl(&step)
}

fn stl(mesh: &Mesh) -> Vec<u8> {
    let part = ExportPart::bare("model", mesh);
    mesh_bytes(MeshFormat::Stl, &[part]).expect("it is written")
}

#[test]
fn a_file_mirrored_since_is_another_model_though_most_contacts_lie_on_its_flat_side() {
    let floor = [-3.0, 0.0, 3.0].map(|x| Vec3::new(x, 0.0, -5.0));
    let top = [-4.0, -2.0].map(|x| Vec3::new(x, 0.0, 5.0));
    let mut model = touched(&[&floor[..], &top[..]].concat());
    model.file_bytes = Some(step(false).len() as u64);
    let read = |file: Vec<u8>| bodies::from_file(&[&model], &|_| Some(file.clone()));
    assert!(read(step(false)).is_ok());
    assert_eq!(step(true).len(), step(false).len());
    let mirrored = read(step(true));
    assert!(matches!(mirrored, Err(ProjectError::OtherModel { .. })));
}

#[test]
fn a_contact_in_ten_may_miss_the_very_file_and_none_one_saved_again() {
    let floor = (0..9).map(|x| Vec3::new(x as f32 - 4.0, 0.0, -5.0));
    let mut model = touched(&floor.chain([Vec3::Z * 9.0]).collect::<Vec<_>>());
    let long = step(false).len() as u64;
    let mut read = |said: u64| {
        model.file_bytes = Some(said);
        bodies::from_file(&[&model], &|_| Some(step(false))).is_ok()
    };
    assert_eq!([long, long + 1].map(&mut read), [true, false]);
}

#[test]
fn a_model_on_no_supports_is_told_by_the_length_of_its_file() {
    let read = |said: Option<u64>| {
        let mut model = touched(&[]);
        model.file_bytes = said;
        bodies::from_file(&[&model], &|_| Some(step(false))).is_ok()
    };
    let long = step(false).len() as u64;
    assert_eq!(
        [Some(long), Some(long + 1), None].map(read),
        [true, false, true]
    );
}

#[test]
fn a_model_modelled_in_metres_is_held_against_its_size_as_printed() {
    let mut model = touched(&[]);
    (model.size, model.scale) = (Some(Vec3::splat(0.01)), Vec3::splat(1000.0));
    let read = |across: f32| {
        let file = stl(&cuboid(Vec3::ZERO, Vec3::splat(across)));
        bodies::from_file(&[&model], &|_| Some(file.clone())).is_ok()
    };
    assert!(read(0.01) && !read(0.02), "20 mm as printed is not 10 mm");
}

#[test]
fn a_wall_that_cannot_be_built_is_refused() {
    let scene = std::fs::File::open(SCENE.replace("cube.lys", "named.lyt")).expect("the fixture");
    let cube = std::fs::read(SCENE.replace("cube.lys", "open-cube.obj")).expect("its model");
    let mut scene = Scene::open(scene).expect("opens");
    let mut models = scene.models()[..1].to_vec();
    models[0].hollowing.wall_mm = 0.0;
    let bodies = bodies(&mut scene, &models, &|_| Some(cube.clone())).expect("the cube reads");
    let refused = shells(
        &models,
        &[Transform::default()],
        &[&bodies[&key(&models[0])]],
    );
    assert!(matches!(refused, Err(ProjectError::NotHollowed { .. })));
}

#[test]
fn a_scene_saved_as_a_project_comes_back_the_same() {
    let was = opened();
    let mut bytes = std::io::Cursor::new(Vec::new());
    super::super::write_to(&mut bytes, &was).expect("it writes in memory");
    bytes.set_position(0);
    let back = super::super::read_from(bytes).expect("it reads back");
    assert_eq!(
        back.manifest.objects[0].supports.frozen,
        was.manifest.objects[0].supports.frozen
    );
    assert_eq!(back.models[0].source, was.models[0].source);
}

#[test]
fn a_project_is_not_written_over_a_scene() {
    let path = std::env::temp_dir().join("encrust-lychee-on-disk.lys");
    std::fs::copy(SCENE, &path).expect("the temporary directory is writable");

    let refused = super::super::save(&path, &opened());

    assert!(matches!(refused, Err(ProjectError::SceneOnDisk { .. })));
    let kept = std::fs::read(&path).expect("it is still there");
    assert_eq!(kept, std::fs::read(SCENE).expect("the fixture reads"));
    std::fs::remove_file(&path).expect("the copy was ours");
}

#[test]
fn a_protected_scene_is_refused_by_the_project_reader() {
    let refused = load(std::path::Path::new(&SCENE.replace("cube", "protected")));
    assert!(matches!(
        refused,
        Err(ProjectError::Lychee(
            scene_lychee::LycheeError::Protected { .. }
        ))
    ));
    assert!(OPENS.contains(&"lys"));
}
