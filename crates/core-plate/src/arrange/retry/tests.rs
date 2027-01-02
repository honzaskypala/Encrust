use core_geometry::{Mesh, Scalar, Transform, Vec2, Vec3, cuboid, extrude};

use super::*;
use crate::arrange::{Placed, arrange, best_packing};

fn footprint(mesh: &Mesh) -> Footprint {
    Footprint::of(mesh, Transform::default(), 1.0).expect("a solid has a footprint")
}

fn boxes(sizes: &[(u32, u32)]) -> Vec<Mesh> {
    (sizes.iter())
        .map(|&(x, y)| cuboid(Vec3::ZERO, Vec3::new(x as Scalar, y as Scalar, 5.0)))
        .collect()
}

/// The box from above `mesh` stands in once `placed`.
fn stands(mesh: &Mesh, placed: &Placed) -> (Vec2, Vec2) {
    let matrix = placed.turn.to_matrix();
    (mesh.vertices.iter())
        .map(|vertex| matrix.transform_point3(*vertex).truncate() + placed.offset_mm)
        .fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(low, high), at| {
            (low.min(at), high.max(at))
        })
}

/// The gap between two boxes, negative where they overlap.
fn gap_mm(a: (Vec2, Vec2), b: (Vec2, Vec2)) -> Scalar {
    (b.0 - a.1).max(a.0 - b.1).max_element()
}

/// `count` boxes 15 to 60 mm a side, the sizes picked by `seed`.
fn mixed(seed: u64, count: u64) -> Vec<Footprint> {
    let side = |number: u64| 15 + (scattered(seed << 16 | number) % 46) as u32;
    let sizes: Vec<(u32, u32)> = (1..=count)
        .map(|at| (side(2 * at), side(2 * at + 1)))
        .collect();
    boxes(&sizes).iter().map(footprint).collect()
}

const PLATE_MM: Vec2 = Vec2::new(153.4, 87.0);

#[test]
fn a_plate_with_room_holds_every_model_though_largest_first_leaves_some_out() {
    // Three columns 35, 59 and 53 mm wide, 3 mm apart: 153 mm; two deep in each: 87 mm.
    let meshes = boxes(&[(35, 55), (35, 29), (59, 26), (59, 58), (53, 41), (53, 43)]);
    let footprints: Vec<Footprint> = meshes.iter().map(footprint).collect();
    let (area, settings) = (PlateArea::whole(PLATE_MM), ArrangeSettings::default());
    let before = best_packing(&footprints, area, &settings);
    assert!(!before.left_out.is_empty(), "largest first is not enough");

    let arranged = arrange(&footprints, area, &settings);
    assert_eq!(arranged.left_out, Vec::<usize>::new(), "all six have room");
    let stood: Vec<_> = (arranged.placed.iter())
        .map(|placed| stands(&meshes[placed.index], placed))
        .collect();
    for (at, one) in stood.iter().enumerate() {
        assert!(
            one.0.min_element() >= -1e-3 && (PLATE_MM - one.1).min_element() >= -1e-3,
            "{one:?} is on the 153.4 by 87 mm plate"
        );
        for other in &stood[at + 1..] {
            let gap = gap_mm(*one, *other);
            assert!(gap >= 3.0 - 1e-3, "3 mm between models, got {gap}");
        }
    }
}

#[test]
fn two_wedges_share_a_plate_only_one_of_them_turned_half_round() {
    // Two right triangles 60 by 40 mm close to a rectangle, 3 mm wider for the cells both
    // slants cross.
    let corners = [Vec2::ZERO, Vec2::new(60.0, 0.0), Vec2::new(0.0, 40.0)];
    let lift = |point: Vec2, height| point.extend(height);
    let wedge = extrude(&corners, &[[0, 1, 2]], lift, &[0.0; 3], &[5.0; 3]);
    let footprints = [footprint(&wedge), footprint(&wedge)];
    let settings = ArrangeSettings {
        clearance_mm: 0.0,
        ..ArrangeSettings::default()
    };
    let area = PlateArea::whole(Vec2::new(63.0, 40.0));
    let before = best_packing(&footprints, area, &settings);
    assert_eq!(before.left_out.len(), 1, "a quarter turn is too deep");

    let arranged = arrange(&footprints, area, &settings);
    assert_eq!(arranged.placed.len(), 2, "both fit, one turned half round");
    for placed in &arranged.placed {
        let (low, high) = stands(&wedge, placed);
        assert!(
            low.min_element() >= -1e-3 && high.x <= 63.0 + 1e-3 && high.y <= 40.0 + 1e-3,
            "on the 63 by 40 mm plate, got {low} to {high}"
        );
    }
}

#[test]
fn a_full_plate_never_holds_fewer_than_before_and_repeats_itself() {
    let (area, settings) = (PlateArea::whole(PLATE_MM), ArrangeSettings::default());
    let single = (rayon::ThreadPoolBuilder::new().num_threads(1).build())
        .expect("one thread can be started");
    let mut gained = 0;
    for seed in 1..=40 {
        let footprints = mixed(seed, 9);
        let before = best_packing(&footprints, area, &settings);
        let arranged = arrange(&footprints, area, &settings);
        assert!(
            arranged.left_out.len() <= before.left_out.len(),
            "plate {seed} left out {} and now {}",
            before.left_out.len(),
            arranged.left_out.len()
        );
        assert_eq!(
            arranged.placed.len() + arranged.left_out.len(),
            footprints.len(),
            "every model of plate {seed} is placed or left out"
        );
        gained += usize::from(arranged.left_out.len() < before.left_out.len());
        let alone = single.install(|| arrange(&footprints, area, &settings));
        assert_eq!(arranged, alone, "plate {seed} by one thread and by many");
    }
    assert!(gained > 0, "some of forty plates hold more than before");
}

#[test]
fn a_plate_that_fits_is_laid_as_the_first_packing_lays_it() {
    let (area, settings) = (PlateArea::whole(PLATE_MM), ArrangeSettings::default());
    let footprints = mixed(1, 4);
    let first = best_packing(&footprints, area, &settings);
    assert!(first.left_out.is_empty(), "four small boxes fit");
    assert_eq!(arrange(&footprints, area, &settings), first);
}

#[test]
fn a_model_too_big_for_the_plate_does_not_cost_the_others_their_room() {
    let sizes = [
        (35, 55),
        (200, 20),
        (35, 29),
        (59, 26),
        (59, 58),
        (53, 41),
        (53, 43),
    ];
    let footprints: Vec<Footprint> = boxes(&sizes).iter().map(footprint).collect();
    let (area, settings) = (PlateArea::whole(PLATE_MM), ArrangeSettings::default());
    let arranged = arrange(&footprints, area, &settings);
    assert_eq!(
        arranged.left_out,
        vec![1],
        "only the 200 mm box has no room"
    );
    assert_eq!(arranged.aside.len(), 1, "and it is set aside");
}

#[test]
fn every_order_names_each_model_once_and_the_first_is_largest_first() {
    let footprints = mixed(3, 9);
    let indices: Vec<usize> = (0..9).collect();
    let orders = orders(&footprints, &indices, MOST_TRIES);
    assert_eq!(orders[0], largest_first(&footprints, indices.clone()));
    assert!(orders.len() > MOST_TRIES / 2, "got {} orders", orders.len());
    for order in &orders {
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, indices);
    }
}

#[test]
fn copies_of_one_model_have_one_order() {
    let footprints: Vec<Footprint> = boxes(&[(20, 30); 12]).iter().map(footprint).collect();
    let indices: Vec<usize> = (0..12).collect();
    assert_eq!(orders(&footprints, &indices, MOST_TRIES).len(), 1);
}

#[test]
fn a_bigger_plate_of_more_models_is_tried_less() {
    assert_eq!(tries(6, (153, 87)), MOST_TRIES);
    assert!((1..MOST_TRIES).contains(&tries(30, (218, 122))));
    assert_eq!(tries(400, (330, 185)), 0, "past the limit on work");
}
