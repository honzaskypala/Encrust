use core_geometry::{Scalar, Vec2, Vec3, cuboid};
use core_supports::SupportTree;
use printer_profiles::{ContactShape, PlatformShape, SupportProfile};
use scene_chitubox::{ChituboxError, Part};

use super::super::{OPENS, load, read_from, save, write_to};
use super::*;

const SCENE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../scene-chitubox/tests/fixtures/cube.chitubox"
);

/// The fixture: a cube of 10 mm on two supports with a brace between them, and a tile.
fn opened() -> Project {
    load(std::path::Path::new(SCENE)).expect("the fixture opens as a project")
}

fn near(a: Vec3, b: Vec3) -> bool {
    a.distance(b) < 1e-3
}

/// The joints of `tree`, from the one that stands lowest up.
fn joints(tree: &SupportTree) -> Vec<Vec3> {
    let mut joints: Vec<Vec3> = tree.nodes().iter().map(|node| node.position).collect();
    joints.sort_by(|a, b| a.z.total_cmp(&b.z));
    joints
}

#[track_caller]
fn assert_joints(tree: &SupportTree, expected: &[Vec3]) {
    let joints = joints(tree);
    assert!(
        joints.len() == expected.len() && joints.iter().zip(expected).all(|(a, b)| near(*a, *b)),
        "{joints:?} rather than {expected:?}"
    );
}

fn part(kind: PartKind, from: Vec3, to: Vec3, radii_mm: [Scalar; 2]) -> Part {
    Part {
        kind,
        ends: [from, to],
        radii_mm,
        depth_mm: 0.0,
        is_square: false,
    }
}

/// A pillar of 1 mm from `top` down to a plate at -10 mm, with its flare and foot.
fn pillar(top: Vec3) -> [Part; 3] {
    pillar_on(-10.0, top)
}

fn pillar_on(plate_z: Scalar, top: Vec3) -> [Part; 3] {
    let at = |up_mm| top.with_z(plate_z + up_mm);
    [
        part(PartKind::Pillar, top, at(1.8), [0.5, 0.5]),
        part(PartKind::Flare, at(1.8), at(0.8), [0.5, 1.5]),
        part(PartKind::Foot, at(0.8), at(0.0), [3.0, 2.0]),
    ]
}

/// A tip 0.1 mm into a face at `contact`, its cone ending on `socket`.
fn tip(contact: Vec3, socket: Vec3) -> Part {
    let inside = contact + (contact - socket).normalize() * 0.1;
    part(PartKind::Tip, inside, socket, [0.15, 0.4])
}

/// `mesh` standing `lift_mm` over the plate on supports of `parts`.
fn stood(
    mesh: Mesh,
    lift_mm: Scalar,
    parts: Vec<Part>,
    raft: Option<scene_chitubox::Raft>,
) -> ObjectState {
    let body = body(mesh, lift_mm, parts, raft);
    let groups = Groups::of(std::iter::once(&body.standing));
    body.stood(&groups).0
}

fn body(mesh: Mesh, lift_mm: Scalar, parts: Vec<Part>, raft: Option<scene_chitubox::Raft>) -> Body {
    Body::of(Model {
        name: "made.stl".to_owned(),
        mesh,
        position: Vec2::ZERO,
        lift_mm,
        supports: Supports {
            parts,
            unknown: 0,
            raft,
        },
    })
}

fn drawn_raft(kind: RaftKind, thickness_mm: Scalar) -> scene_chitubox::Raft {
    scene_chitubox::Raft { kind, thickness_mm }
}

/// A cube of 10 mm about the origin.
fn cube() -> Mesh {
    cuboid(Vec3::splat(-5.0), Vec3::splat(5.0))
}

/// Two slabs with 6 mm between them, the lower one's top at -3 mm.
fn shelves() -> Mesh {
    let mut mesh = cuboid(Vec3::new(-5.0, -5.0, -5.0), Vec3::new(5.0, 5.0, -3.0));
    mesh.append(&cuboid(Vec3::new(-5.0, -5.0, 3.0), Vec3::splat(5.0)));
    mesh
}

#[test]
fn a_model_stands_as_far_from_the_middle_of_any_plate() {
    let mut project = opened();
    let bounds = |project: &Project| {
        let object = &project.manifest.objects[0];
        placed_aabb(&project.models[0].source, object.transform).expect("a cube")
    };
    let about_middle = bounds(&project);
    assert!(near(about_middle.mins, Vec3::new(5.0, -10.0, 5.0)));

    project.stand_on([80.0, 60.0]);
    project.stand_on([80.0, 60.0]);

    let on_plate = bounds(&project);
    assert!(
        near(on_plate.mins, Vec3::new(45.0, 20.0, 5.0)),
        "{on_plate:?}"
    );
    assert!(
        near(on_plate.maxs, Vec3::new(55.0, 30.0, 15.0)),
        "{on_plate:?}"
    );
}

#[test]
fn supports_stand_where_they_stood_without_the_brace_between_them() {
    let project = opened();
    let supports = &project.manifest.objects[0].supports;
    let [straight, bent] = supports.frozen.as_slice() else {
        panic!("two supports, not {}", supports.frozen.len());
    };
    assert!(supports.points.is_empty());
    let at = |z| Vec3::new(-3.0, -3.0, z);
    assert_joints(straight, &[at(-7.0), at(-5.0)]);
    assert!(near(straight.landing().base, at(-10.0)));
    assert!(!straight.landing().on_model);
    assert_joints(
        bent,
        &[
            Vec3::new(5.0, 3.0, -7.5),
            Vec3::new(3.0, 3.0, -6.0),
            Vec3::new(3.0, 3.0, -5.0),
        ],
    );
    let widths: Vec<Scalar> = bent.nodes().iter().map(|node| node.radius_mm).collect();
    assert_eq!(widths, [0.5, 0.4, 0.4]);
}

#[test]
fn a_support_is_in_a_group_of_the_sizes_it_was_drawn_with() {
    let project = opened();
    let manifest = &project.manifest;
    let straight = &manifest.objects[0].supports.frozen[0];
    let profile = &manifest.supports.groups[usize::from(straight.group())].profile;
    assert_eq!(profile.tip.shape, ContactShape::Sphere);
    assert_eq!(profile.bottom.shape, PlatformShape::Cube);
    for (size, expected) in [
        (profile.tip.contact_diameter_mm, 0.5),
        (profile.tip.contact_depth_mm, 0.4),
        (profile.top.length_mm, 2.15),
        (profile.middle.diameter_mm, 1.0),
        (profile.bottom.lower_diameter_mm, 3.0),
        (profile.bottom.platform_diameter_mm, 6.0),
        (profile.bottom.platform_thickness_mm, 0.8),
        (profile.bracing.diameter_mm, 0.6),
    ] {
        assert!(
            (size - expected).abs() < 1e-3,
            "{size} rather than {expected}"
        );
    }
    assert!(profile.bracing.enabled);
    let raft = manifest.objects[0].own_raft.expect("its own");
    assert!(!raft.enabled, "no raft was laid");
}

/// The profile of a tip whose cone is `cone_mm` across in the middle of a ball of 0.5 mm and
/// 0.8 mm across at its joint, 2 mm down, on a pillar of 1 mm.
fn profile_with_cone(cone_mm: Scalar) -> SupportProfile {
    let at = |z| Vec3::new(0.0, 0.0, z);
    let mut cone = tip(at(-5.0), at(-6.9));
    cone.radii_mm = [cone_mm / 2.0, 0.4];
    let middle = cone.ends[0];
    let half = Vec3::Z * 0.25;
    let mut parts = vec![
        cone,
        part(PartKind::Ball, middle + half, middle - half, [0.25; 2]),
    ];
    parts.extend(pillar(at(-6.9)));
    let body = body(cube(), 10.0, parts, None);
    let groups = Groups::of(std::iter::once(&body.standing)).table();
    groups[0].profile.clone()
}

#[test]
fn a_ball_is_left_as_wide_as_its_cone_comes_out_of_it() {
    for (cone_mm, neck_mm) in [(0.3, 0.345), (0.1, 0.182), (0.5, 0.5), (0.8, 0.5)] {
        let profile = profile_with_cone(cone_mm);
        assert_eq!(profile.tip.shape, ContactShape::Sphere);
        let neck = profile.tip.neck_diameter_mm.expect("a neck");
        assert!(
            (neck - neck_mm).abs() < 2e-3,
            "a cone of {cone_mm} mm has a neck of {neck} mm rather than {neck_mm}"
        );
    }
}

#[test]
fn a_tip_that_says_no_depth_is_as_deep_as_it_is_drawn() {
    let at = |x, z| Vec3::new(x, 0.0, z);
    let mut parts = vec![
        part(PartKind::Tip, at(-3.0, -4.7), at(-3.0, -7.0), [0.15, 0.4]),
        part(PartKind::Tip, at(3.0, -4.9), at(3.0, -7.0), [0.15, 0.4]),
        part(PartKind::Ball, at(3.0, -4.7), at(3.0, -5.1), [0.2, 0.2]),
    ];
    parts.extend([-3.0, 3.0].iter().flat_map(|x| pillar(at(*x, -7.0))));

    let body = body(cube(), 5.0, parts, None);

    // The disc ends 0.3 mm in; the ball's middle is 0.1 mm in and its top 0.2 mm further.
    let depths: Vec<u32> = (body.standing.contacts())
        .map(|contact| contact.sizes.contact_depth)
        .collect();
    assert_eq!(depths, [30, 30]);
}

#[test]
fn a_tip_drawn_deep_that_says_no_depth_touches_the_surface() {
    // Chitubox draws some 0.6 mm in and says zero.
    let at = |z| Vec3::new(0.0, 0.0, z);
    let mut parts = vec![part(PartKind::Tip, at(-4.4), at(-7.0), [0.15, 0.4])];
    parts.extend(pillar(at(-7.0)));

    let body = body(cube(), 5.0, parts, None);

    let contact = body.standing.contacts().next().expect("it stands");
    assert_eq!(contact.sizes.contact_depth, 60);
    assert!((contact.at.z + 5.0).abs() < 1e-3, "{}", contact.at);
}

#[test]
fn a_seam_with_corners_on_one_side_alone_is_closed() {
    // Chitubox meshes a cavity and its infill so: a corner on an edge the next face has whole.
    let mut mesh = cube();
    let [a, b, c] = mesh.faces[0];
    let middle = mesh.vertices.len() as u32;
    mesh.vertices
        .push((mesh.vertices[a as usize] + mesh.vertices[b as usize]) * 0.5);
    mesh.faces[0] = [a, middle, c];
    mesh.faces.push([middle, b, c]);
    assert!(!diagnose(&mesh).is_closed());
    let summary = stood(mesh, 0.0, Vec::new(), None).summary;
    assert_eq!(summary.seams_stitched, 1);
    assert!(summary.diagnostics.is_closed(), "{summary:?}");
}

#[test]
fn every_group_is_a_profile_encrust_takes() {
    let nought = Vec3::new(0.0, 0.0, -10.0);
    let mut parts = pillar(Vec3::new(0.0, 0.0, -7.0)).to_vec();
    parts.push(tip(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, -7.0)));
    parts.push(part(PartKind::Foot, nought, nought, [0.0, 0.0]));
    // As drawn, and with every size at nought or huge, which a file may hold and a profile may not.
    for (part, (size, along)) in (parts.clone().into_iter())
        .flat_map(|part| [(0.0, 3.0), (500.0, 6.0)].map(|other| (part, other)))
    {
        parts.push(Part {
            radii_mm: [size, size],
            ends: part.ends.map(|end| end + Vec3::X * along),
            ..part
        });
    }
    let body = Body::of(Model {
        name: "made.stl".to_owned(),
        mesh: cube(),
        position: Vec2::ZERO,
        lift_mm: 5.0,
        supports: Supports {
            parts,
            ..Supports::default()
        },
    });
    let groups = Groups::of(std::iter::once(&body.standing)).table();
    assert_eq!(groups.len(), 3);
    for (mut group, raft_mm) in groups.into_iter().zip([0.0, 1.0, 500.0]) {
        group.profile.raft = raft(&Supports {
            raft: Some(drawn_raft(RaftKind::Slab, raft_mm)),
            ..Supports::default()
        });
        let path = std::path::Path::new(&group.name);
        let text = group.profile.to_toml_string(path).expect("it writes");
        SupportProfile::from_toml_str(&text, path).expect("it is valid");
    }
}

#[test]
fn a_slanted_strut_is_a_limb_where_nothing_else_holds_what_is_over_it() {
    let (over, held) = (Vec3::new(3.0, 0.0, -7.0), Vec3::new(0.0, 0.0, -7.0));
    let mut parts = pillar(held).to_vec();
    parts.extend([
        tip(held.with_z(-5.0), held),
        tip(over.with_z(-5.0), over),
        part(PartKind::Pillar, over, held.with_z(-8.0), [0.3, 0.3]),
    ]);
    let object = stood(cube(), 5.0, parts, None);
    let [tree] = object.supports.frozen.as_slice() else {
        panic!("one support holds both");
    };
    assert_eq!(tree.tip_count(), 2);
    assert!(joints(tree).iter().any(|at| near(*at, held.with_z(-8.0))));
}

#[test]
fn a_stub_of_a_pillar_in_its_foot_is_no_brace() {
    // A tip so near the plate that its cone ends in the foot, and the pillar under it with it.
    let at = |z| Vec3::new(0.0, 0.0, z);
    let parts = vec![
        tip(at(-5.0), at(-6.7)),
        part(PartKind::Pillar, at(-6.7), at(-6.5), [0.5, 0.5]),
        part(PartKind::Foot, at(-6.5), at(-7.5), [3.0, 4.0]),
    ];
    let body = body(cube(), 2.5, parts, None);
    let groups = Groups::of(std::iter::once(&body.standing));
    assert_eq!(body.stood(&groups).0.supports.frozen.len(), 1);
    assert!(!groups.table()[0].profile.bracing.enabled);
}

#[test]
fn a_branch_low_on_a_tall_trunk_stands_on_it_so_the_trunk_is_braced_to_its_top() {
    let at = |x, z| Vec3::new(x, 0.0, z);
    let mut parts = pillar_on(-30.0, at(0.0, -7.0)).to_vec();
    parts.extend([
        tip(at(0.0, -5.0), at(0.0, -7.0)),
        part(PartKind::Pillar, at(3.0, -15.0), at(0.0, -20.0), [0.3, 0.3]),
        part(PartKind::Pillar, at(3.0, -7.0), at(3.0, -15.0), [0.3, 0.3]),
        tip(at(3.0, -5.0), at(3.0, -7.0)),
        part(PartKind::Pillar, at(-2.0, -7.0), at(0.0, -9.0), [0.3, 0.3]),
        tip(at(-2.0, -5.0), at(-2.0, -7.0)),
    ]);

    let object = stood(cube(), 25.0, parts, None);

    let [trunk, branch] = object.supports.frozen.as_slice() else {
        panic!("a trunk and a branch on it");
    };
    assert!(near(trunk.root().position, at(0.0, -9.0)), "near its top");
    assert_eq!(trunk.tip_count(), 2, "its own and the branch near its top");
    assert!(near(trunk.landing().base, at(0.0, -30.0)));
    assert!(branch.landing().on_support);
    assert!(near(branch.landing().base, at(0.0, -20.0)));
    assert_joints(branch, &[at(3.0, -15.0), at(3.0, -7.0), at(3.0, -5.0)]);
}

#[test]
fn a_pillar_that_only_props_another_stands_though_it_holds_no_tip() {
    let at = |x, z| Vec3::new(x, 0.0, z);
    let mut parts = pillar_on(-30.0, at(0.0, -7.0)).to_vec();
    parts.push(tip(at(0.0, -5.0), at(0.0, -7.0)));
    parts.extend(pillar_on(-30.0, at(5.0, -12.0)));
    parts.extend([
        part(PartKind::Pillar, at(5.0, -26.0), at(0.0, -22.0), [0.3, 0.3]),
        part(PartKind::Pillar, at(5.0, -14.0), at(0.0, -10.0), [0.3, 0.3]),
        // Comes down by the last strut, to the other support as the nearer: the prop ends there.
        tip(at(1.0, -5.0), at(1.0, -10.8)),
    ]);
    // Nothing is tied to this one.
    parts.extend(pillar_on(-30.0, at(20.0, -12.0)));

    let object = stood(cube(), 25.0, parts, None);

    let [_, prop] = object.supports.frozen.as_slice() else {
        panic!("a support and what props it");
    };
    assert_eq!(prop.tip_count(), 0);
    assert!(near(prop.landing().base, at(5.0, -30.0)));
    assert!(near(prop.root().position, at(5.0, -14.0)));
    assert_joints(prop, &[at(5.0, -14.0), at(1.0, -10.8)]);
}

#[test]
fn a_support_may_stand_on_the_model() {
    let at = |x, z| Vec3::new(x, 0.0, z);
    let parts = vec![
        tip(at(0.0, 3.0), at(0.0, 1.5)),
        part(PartKind::Pillar, at(0.0, 1.5), at(0.0, -1.5), [0.4, 0.4]),
        part(PartKind::Stand, at(0.0, -3.1), at(0.0, -1.5), [0.15, 0.4]),
        part(PartKind::Twig, at(2.0, 3.1), at(2.0, -3.1), [0.2, 0.2]),
        tip(at(-2.0, 3.0), at(-2.0, 1.5)),
        part(PartKind::Pillar, at(-2.0, 1.5), at(-2.0, -1.5), [0.4, 0.4]),
        part(PartKind::Stand, at(-3.0, -3.1), at(-2.0, -1.5), [0.15, 0.4]),
    ];
    let object = stood(shelves(), 5.0, parts, None);
    let [pillar, twig, leant] = object.supports.frozen.as_slice() else {
        panic!("a pillar, a twig, and a pillar on a slanted cone");
    };
    assert_joints(pillar, &[at(0.0, 1.5), at(0.0, 3.0)]);
    assert_joints(twig, &[at(2.0, 3.0)]);
    assert_joints(leant, &[at(-2.0, -1.5), at(-2.0, 1.5), at(-2.0, 3.0)]);
    // The cone comes in at 1.6 mm up for 1 mm across, and its end is 0.1 mm under the surface.
    for (tree, x) in [(pillar, 0.0), (twig, 2.0), (leant, -2.9375)] {
        assert!(tree.landing().on_model);
        assert!(near(tree.landing().base, at(x, -3.0)));
    }
}

#[test]
fn a_pillar_wider_at_its_foot_stays_as_thin_at_its_top() {
    // As CHITUBOX One draws its own presets.
    let mut parts = pillar(Vec3::new(0.0, 0.0, -7.0)).to_vec();
    parts[0].radii_mm = [0.6, 1.0];
    parts.push(tip(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, -7.0)));
    let body = body(cube(), 5.0, parts, None);
    let groups = Groups::of(std::iter::once(&body.standing));
    let object = body.stood(&groups).0;
    let trunk = object.supports.frozen[0].root();
    assert!((trunk.radius_mm - 0.6).abs() < 1e-6, "{trunk:?}");
    let profile = &groups.table()[0].profile;
    let foot_mm = profile.trunk_base_radius_mm(trunk.position.z, 1);
    assert!((foot_mm - 1.0).abs() < 1e-6, "{foot_mm}");
}

#[test]
fn a_pillar_with_no_foot_stands_on_the_raft() {
    let at = |z| Vec3::new(0.0, 0.0, z);
    let parts = vec![
        tip(at(-5.0), at(-7.0)),
        part(PartKind::Pillar, at(-7.0), at(-9.0), [0.4, 0.4]),
        part(PartKind::Raft, at(-1e8), at(-1e9), [1.0, 1.0]),
    ];
    let object = stood(cube(), 5.0, parts, Some(drawn_raft(RaftKind::Slab, 1.0)));
    assert_eq!(object.supports.frozen.len(), 1);
    let raft = object.own_raft.expect("its own");
    assert!(raft.enabled && raft.style == RaftStyle::Skates);
    assert!((raft.thickness_mm - 1.0).abs() < 1e-6);
}

#[test]
fn a_raft_has_its_part_of_the_height_a_model_stands_at() {
    let on = |raft| {
        let at = |z| Vec3::new(0.0, 0.0, z);
        let pillar = part(PartKind::Pillar, at(-7.0), at(-9.0), [0.4, 0.4]);
        let parts = vec![tip(at(-5.0), at(-7.0)), pillar];
        let object = stood(cube(), 5.0, parts, raft);
        (object.supports.raft_lift_mm, object.lift_mm)
    };
    assert_eq!(on(None), (0.0, Some(5.0)));
    assert_eq!(on(Some(drawn_raft(RaftKind::Slab, 1.0))), (1.0, Some(4.0)));
}

#[test]
fn a_raft_with_less_than_a_slab_is_no_slab() {
    let style = |kind| {
        raft(&Supports {
            raft: Some(drawn_raft(kind, 1.0)),
            ..Supports::default()
        })
        .style
    };
    assert_eq!(style(RaftKind::Grid), RaftStyle::Grid);
    assert_eq!(style(RaftKind::Strips), RaftStyle::Connected);
}

#[test]
fn a_pillar_wider_than_any_support_is_as_wide_as_one_may_be() {
    let mut parts = pillar(Vec3::new(0.0, 0.0, -7.0));
    parts[0].radii_mm = [900.0, 900.0];
    let parts = [
        &[tip(Vec3::new(0.0, 0.0, -5.0), parts[0].ends[0])],
        &parts[..],
    ]
    .concat();
    let object = stood(cube(), 5.0, parts, None);
    let widest = (object.supports.frozen.iter())
        .flat_map(SupportTree::nodes)
        .fold(0.0, |widest: Scalar, node| widest.max(node.radius_mm));
    assert_eq!(widest, 5.0, "a trunk is 10 mm across at most");
}

#[test]
fn struts_all_on_one_line_are_not_each_linked_to_all() {
    let strut = |at: usize| {
        let z = at as Scalar * 0.1;
        let top = Vec3::new(0.0, 0.0, z + 400.0);
        part(PartKind::Pillar, top, top.with_z(z), [0.5, 0.5])
    };
    let struts: Vec<Part> = (0..3_000).map(strut).collect();
    let links = frame::Frame::of(&struts).links();
    let links: usize = links.iter().map(Vec::len).sum();
    assert!(links <= 3_000 * 2 * 1_001, "{links} links");
}

#[test]
fn a_support_that_cannot_stand_is_left_to_grow_again() {
    // One with nothing under it, and one whose contact is inside its own foot.
    let hangs = tip(Vec3::new(3.0, 0.0, -5.0), Vec3::new(3.0, 0.0, -7.0));
    let object = stood(cube(), 5.0, vec![hangs], None);
    assert!(object.supports.frozen.is_empty());
    assert!(near(
        object.supports.points[0].contact,
        Vec3::new(3.0, 0.0, -5.0)
    ));

    let at = |z| Vec3::new(0.0, 0.0, z);
    let low = vec![
        tip(at(-5.0), at(-5.2)),
        part(PartKind::Foot, at(-5.2), at(-6.0), [3.0, 2.0]),
    ];
    let object = stood(cube(), 1.0, low, None);
    assert_eq!(object.supports.frozen.len(), 0);
    assert_eq!(object.supports.points.len(), 1);
}

#[test]
fn a_chitubox_project_saved_as_ours_comes_back_the_same() {
    let project = opened();
    let mut file = std::io::Cursor::new(Vec::new());
    write_to(&mut file, &project).expect("it writes");
    let back = read_from(file).expect("it reads");
    let supports = |project: &Project| project.manifest.objects[0].supports.frozen.clone();
    assert_eq!(supports(&back), supports(&project));
    assert_eq!(back.models[0].source, project.models[0].source);
}

#[test]
fn a_project_is_not_written_over_a_chitubox_one() {
    let path = std::env::temp_dir().join("encrust-chitubox-on-disk.chitubox");
    std::fs::copy(SCENE, &path).expect("a copy of the fixture");
    let refused = save(&path, &opened());
    assert!(matches!(refused, Err(ProjectError::SceneOnDisk { .. })));
    let kept = std::fs::read(&path).expect("it is still there");
    assert_eq!(kept, std::fs::read(SCENE).expect("the fixture"));
    std::fs::remove_file(&path).expect("it was ours");
}

#[test]
fn a_damaged_chitubox_project_says_what_is_wrong() {
    let bytes = std::fs::read(SCENE).expect("the fixture");
    let refused = read_from(std::io::Cursor::new(&bytes[..1000]));
    assert!(matches!(
        refused,
        Err(ProjectError::Chitubox(ChituboxError::Truncated { .. }))
    ));
}

#[test]
fn both_formats_of_chitubox_make_the_same_project() {
    let [older, newer] = ["chitubox", "ctp"].map(|extension| {
        assert!(OPENS.contains(&extension));
        let path = std::path::Path::new(SCENE).with_extension(extension);
        let project = load(&path).expect("the fixture is a project");
        serde_json::to_value(project.manifest).expect("it is saved so")
    });
    assert_eq!(newer, older);
}
