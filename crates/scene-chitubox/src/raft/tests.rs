use core_geometry::{Vec2, Vec3, cuboid, extrude};

use super::*;

/// A slab 1 mm thick, its underside at -23 mm, with `holes` square holes in a row.
fn slab(holes: u32) -> Mesh {
    // Two rows of corners inside two more: every other cell between the inner rows is open.
    let columns = 2 * holes + 2;
    let points: Vec<Vec2> = (0..4)
        .flat_map(|row| (0..columns).map(move |column| Vec2::new(column as Scalar, row as Scalar)))
        .collect();
    let cap: Vec<[u32; 3]> = (0..3)
        .flat_map(|row| (0..columns - 1).map(move |column| (row, column)))
        .filter(|(row, column)| *row != 1 || column % 2 == 0)
        .flat_map(|(row, column)| {
            let corner = row * columns + column;
            let above = corner + columns;
            [[corner, corner + 1, above + 1], [corner, above + 1, above]]
        })
        .collect();
    let level = |z| vec![z; points.len()];
    extrude(&points, &cap, Vec2::extend, &level(-23.0), &level(-22.0))
}

#[test]
fn a_raft_is_as_thick_as_its_slab_without_the_lip() {
    let mut lipped = cuboid(Vec3::new(0.0, 0.0, -23.0), Vec3::new(9.0, 9.0, -22.0));
    lipped.append(&cuboid(
        Vec3::new(0.0, 0.0, -22.0),
        Vec3::new(9.0, 1.0, -21.2),
    ));
    let raft = Raft::drawn(&lipped, 1).expect("it is not flat");
    assert_eq!(raft.kind, RaftKind::Slab);
    assert!((raft.thickness_mm - 1.0).abs() < 1e-4, "{raft:?}");
}

#[test]
fn a_slab_with_holes_through_it_is_a_grid() {
    let kind = |mesh: &Mesh, bodies| Raft::drawn(mesh, bodies).expect("it is not flat").kind;
    assert_eq!(kind(&slab(0), 1), RaftKind::Slab);
    assert_eq!(kind(&slab(5), 1), RaftKind::Grid);
    assert_eq!(kind(&slab(0), 3), RaftKind::Strips);
}

#[test]
fn a_flat_raft_is_none() {
    let flat = Mesh::new(vec![Vec3::ZERO, Vec3::X, Vec3::Y], vec![[0, 1, 2]]);
    assert_eq!(Raft::drawn(&flat, 1), None);
}
