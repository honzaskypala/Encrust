#![expect(
    clippy::expect_used,
    reason = "a broken fixture must fail the run loudly"
)]

use core_geometry::{Mesh, Scalar, Transform, Vec2, Vec3, cuboid};
use core_plate::{ArrangeSettings, Footprint, PlateArea, arrange, place};
use criterion::{Criterion, criterion_group, criterion_main};

/// A star-shaped footprint: concave, so packing cannot fall back on bounding boxes.
fn star(radius_mm: Scalar, points: usize) -> Mesh {
    let mut vertices = vec![Vec3::ZERO, Vec3::new(0.0, 0.0, 10.0)];
    for index in 0..points * 2 {
        let angle = std::f32::consts::TAU * index as Scalar / (points * 2) as Scalar;
        let reach = if index % 2 == 0 {
            radius_mm
        } else {
            radius_mm / 2.5
        };
        vertices.push(Vec3::new(reach * angle.cos(), reach * angle.sin(), 0.0));
        vertices.push(Vec3::new(reach * angle.cos(), reach * angle.sin(), 10.0));
    }

    let mut faces = Vec::new();
    let corners = points * 2;
    for index in 0..corners {
        let low = 2 + 2 * index as u32;
        let next_low = 2 + 2 * ((index + 1) % corners) as u32;
        faces.push([0, next_low, low]);
        faces.push([1, low + 1, next_low + 1]);
        faces.push([low, next_low, low + 1]);
        faces.push([next_low, next_low + 1, low + 1]);
    }
    Mesh::new(vertices, faces)
}

fn packing(c: &mut Criterion) {
    let mesh = star(18.0, 5);
    let settings = ArrangeSettings::default();
    let footprints: Vec<Footprint> = (0..8)
        .map(|_| {
            Footprint::of(&mesh, Transform::default(), settings.cell_mm)
                .expect("a star has a footprint")
        })
        .collect();

    let mut group = c.benchmark_group("arrange");
    group.bench_function("eight-stars-on-a-mars-4-plate", |b| {
        b.iter(|| {
            arrange(
                &footprints,
                PlateArea::whole(Vec2::new(153.4, 77.0)),
                &settings,
            )
        });
    });
    group.finish();
}

/// `count` stars 16 to 44 mm across, no two alike in turn.
fn stars(count: usize) -> Vec<Footprint> {
    (0..count)
        .map(|at| {
            let mesh = star(8.0 + ((at * 7) % 15) as Scalar, 3 + at % 4);
            Footprint::of(&mesh, Transform::default(), 1.0).expect("a star has a footprint")
        })
        .collect()
}

/// Plates that cannot hold all they are given, so every retry is paid for: what sets the limits
/// of `arrange/retry.rs`.
fn too_full(c: &mut Criterion) {
    let settings = ArrangeSettings::default();
    let small = cuboid(Vec3::ZERO, Vec3::new(14.0, 11.0, 5.0));
    let small = Footprint::of(&small, Transform::default(), 1.0).expect("a box has a footprint");
    let (little, medium, large) = (
        Vec2::new(153.4, 87.0),
        Vec2::new(218.9, 122.9),
        Vec2::new(330.0, 185.0),
    );
    let mut group = c.benchmark_group("too full");
    group.sample_size(10);
    for (name, footprints, plate_mm) in [
        ("20 stars", stars(20), little),
        ("40 stars", stars(40), medium),
        ("100 stars", stars(100), large),
        ("200 copies", vec![small; 200], medium),
    ] {
        let area = PlateArea::whole(plate_mm);
        assert!(
            !arrange(&footprints, area, &settings).left_out.is_empty(),
            "{name} do not fit"
        );
        group.bench_function(name, |b| b.iter(|| arrange(&footprints, area, &settings)));
    }
    group.finish();
}

/// A plug asked for in the middle of four hundred models packed too close to take it.
fn free_spot(c: &mut Criterion) {
    let settings = ArrangeSettings::default();
    let model = cuboid(Vec3::ZERO, Vec3::new(8.0, 8.0, 5.0));
    let mut footprints: Vec<Footprint> = (0..20)
        .flat_map(|row| (0..20).map(move |column| (row, column)))
        .map(|(row, column)| {
            let at = Vec3::new(
                30.0 + 12.0 * column as Scalar,
                30.0 + 12.0 * row as Scalar,
                0.0,
            );
            Footprint::of(&model, Transform::from_translation(at), settings.cell_mm)
                .expect("a box has a footprint")
        })
        .collect();
    let plug = cuboid(Vec3::splat(148.0), Vec3::new(152.0, 152.0, 4.0));
    footprints.push(
        Footprint::of(&plug, Transform::default(), settings.cell_mm).expect("a plug has one"),
    );
    let plate = PlateArea::whole(Vec2::splat(300.0));
    c.bench_function("nearest free spot among four hundred models", |b| {
        b.iter(|| {
            let placed = place(&footprints, &[400], plate, &settings);
            assert!(
                placed.left_out.is_empty(),
                "the plate has room round the models"
            );
        });
    });
}

/// Two hundred copies of one model on a plate with room for some fifty: each search left with
/// no room walks the whole plate unless the one before it is remembered.
fn copies(c: &mut Criterion) {
    let settings = ArrangeSettings::default();
    let model = cuboid(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0));
    let copy = Footprint::of(&model, Transform::default(), settings.cell_mm)
        .expect("a box has a footprint");
    let footprints = vec![copy; 200];
    let asked: Vec<usize> = (0..footprints.len()).collect();
    let plate = PlateArea::whole(Vec2::new(153.4, 77.0));
    let mut group = c.benchmark_group("place");
    group.sample_size(10);
    group.bench_function("two hundred copies on a plate for fifty", |b| {
        b.iter(|| place(&footprints, &asked, plate, &settings));
    });
    group.finish();
}

criterion_group!(benches, packing, too_full, free_spot, copies);
criterion_main!(benches);
