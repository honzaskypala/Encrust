use core_geometry::{Bvh, Mesh, Quat, Ray, Scalar, Transform, Vec3};
use core_volume::{DrainHole, HoleKind, HoleShape, HoleSize, lift_for};
use scene_lychee::Hole;

use super::rotation_of;

/// How near the surface a hole's point is on it, mm.
const ON_SURFACE_MM: Scalar = 0.05;

/// The holes of a model of surface `mesh` standing at `transform`, each with its mouth outside.
pub(super) fn drains(holes: &[Hole], mesh: &Mesh, transform: Transform) -> Vec<DrainHole> {
    if holes.is_empty() {
        return Vec::new();
    }
    let bvh = Bvh::build(mesh);
    (holes.iter())
        .filter(|hole| can_be_drilled(hole))
        .map(|hole| drain(in_own_space(hole, transform), mesh, &bvh))
        .collect()
}

/// A scene sizes a hole on the plate, a project in the model's own space: a stretched model makes
/// an oval of a round one, which is taken to the same area.
fn in_own_space(hole: &Hole, transform: Transform) -> Hole {
    let way = outward(hole).normalize_or_zero();
    let volume = transform.linear().determinant().abs();
    let across = (volume * (transform.normal_matrix() * way).length()).sqrt();
    Hole {
        diameter_mm: hole.diameter_mm / across,
        depth_mm: hole.depth_mm / (transform.linear() * way).length(),
        ..*hole
    }
}

/// Whether `hole` has a size and a way in: one without them would keep the rest from being drilled.
fn can_be_drilled(hole: &Hole) -> bool {
    let sizes = [hole.diameter_mm, hole.depth_mm];
    hole.at.is_finite()
        && outward(hole).try_normalize().is_some()
        && sizes.iter().all(|size| size.is_finite() && *size > 0.0)
}

/// The way out of the wall `hole` is in.
fn outward(hole: &Hole) -> Vec3 {
    (hole.rotation_deg).map_or(hole.normal, |turn| rotation_of(turn) * Vec3::Z)
}

/// The way a side of a square `hole` runs: one that was not turned has its own y swung straight
/// onto the way it is drilled.
fn side(hole: &Hole) -> Vec3 {
    let turn = hole.rotation_deg.map_or_else(
        || Quat::from_rotation_arc(Vec3::Y, -hole.normal.normalize_or_zero()),
        rotation_of,
    );
    turn * Vec3::X
}

/// Lychee drills from a point against the normal of the wall it is on, which is the cavity's for
/// a hole put in from inside; Encrust drills every hole inwards.
fn drain(hole: Hole, mesh: &Mesh, bvh: &Bvh) -> DrainHole {
    let inward = -outward(&hole).normalize_or_zero();
    let start = hole.at - inward * ON_SURFACE_MM;
    let met = bvh.raycast(&Ray::new(start, inward)).map(|hit| {
        let normal =
            (mesh.triangle(hit.face)).map_or(Vec3::ZERO, |face| face.normal_unnormalized());
        (hit.t - ON_SURFACE_MM, normal.dot(inward) > 0.0)
    });
    let (at, axis, depth_mm, kind) = match met {
        Some((off_mm, false)) if off_mm <= ON_SURFACE_MM => {
            (hole.at, inward, hole.depth_mm, HoleKind::Drain)
        }
        Some((out_mm, true)) if out_mm <= hole.depth_mm => {
            (hole.at + inward * out_mm, -inward, out_mm, HoleKind::Drain)
        }
        _ => (hole.at, inward, hole.depth_mm, HoleKind::AtDepth),
    };
    let size = sized(hole, axis, depth_mm);
    let lift_mm = match kind {
        HoleKind::Drain => lift_for(mesh, bvh, at, axis, size.diameter_mm, size.depth_mm),
        _ => 0.0,
    };
    DrainHole {
        kind,
        ..DrainHole::sized(at, axis, size, lift_mm)
    }
}

/// The outline of `hole` about `axis`: Encrust measures a square one over its corners.
fn sized(hole: Hole, axis: Vec3, depth_mm: Scalar) -> HoleSize {
    let round = HoleSize::round(hole.diameter_mm, depth_mm, 1.0);
    if !hole.square {
        return round;
    }
    let square = HoleSize {
        diameter_mm: hole.diameter_mm * std::f32::consts::SQRT_2,
        shape: HoleShape::Polygon { sides: 4 },
        ..round
    };
    let Some((unturned, _)) = DrainHole::sized(hole.at, axis, square, 0.0).corner() else {
        return square;
    };
    let side = side(&hole);
    let corner = side + axis.cross(side);
    let across = axis.cross(unturned);
    HoleSize {
        turn_deg: (corner.dot(across).atan2(corner.dot(unturned))).to_degrees(),
        ..square
    }
}

#[cfg(test)]
mod tests {
    use core_geometry::cuboid;

    use super::*;

    const DEPTH_MM: Scalar = 2.2;

    fn hole(at: Vec3, normal: Vec3) -> Hole {
        Hole {
            at,
            normal,
            rotation_deg: None,
            diameter_mm: 2.0,
            depth_mm: DEPTH_MM,
            square: false,
        }
    }

    /// `hole` in a cube of 10 mm standing at `scale`.
    fn drilled(hole: Hole, scale: Scalar) -> DrainHole {
        let transform = Transform {
            scale: Vec3::splat(scale),
            ..Transform::default()
        };
        drains(&[hole], &cuboid(Vec3::ZERO, Vec3::splat(10.0)), transform)[0]
    }

    #[test]
    fn a_hole_on_the_surface_goes_in_from_where_it_is() {
        let top = Vec3::new(5.0, 5.0, 10.0);
        let drain = drilled(hole(top, Vec3::Z), 1.0);
        assert_eq!((drain.at, drain.axis), (top, -Vec3::Z));
        assert!((drain.depth_mm - DEPTH_MM).abs() < 1e-6);
        assert_eq!(drain.kind, HoleKind::Drain);
    }

    #[test]
    fn a_hole_put_in_from_the_cavity_has_its_mouth_outside() {
        // 1.8 mm of wall over the point, whose normal looks down into the cavity.
        let drain = drilled(hole(Vec3::new(5.0, 5.0, 8.2), -Vec3::Z), 1.0);
        assert!(
            drain.at.distance(Vec3::new(5.0, 5.0, 10.0)) < 1e-3,
            "the mouth is on the top face at 10 mm, not at {}",
            drain.at
        );
        assert_eq!(drain.axis, -Vec3::Z);
        assert!((drain.depth_mm - 1.8).abs() < 1e-3, "as deep as the wall");
    }

    #[test]
    fn a_hole_of_no_size_or_direction_is_left_out_and_the_rest_drilled() {
        let good = hole(Vec3::new(5.0, 5.0, 10.0), Vec3::Z);
        let flat = Hole {
            diameter_mm: 0.0,
            ..good
        };
        let lost = Hole {
            normal: Vec3::ZERO,
            ..good
        };
        let cube = cuboid(Vec3::ZERO, Vec3::splat(10.0));
        let drilled = drains(&[flat, good, lost], &cube, Transform::default());
        assert_eq!(drilled.len(), 1);
    }

    #[test]
    fn a_hole_that_never_leaves_the_model_keeps_its_depth() {
        let drain = drilled(hole(Vec3::splat(5.0), Vec3::Z), 1.0);
        assert_eq!(drain.at, Vec3::splat(5.0));
        assert_eq!(drain.kind, HoleKind::AtDepth);
    }

    #[test]
    fn a_hole_keeps_its_size_on_the_plate_in_a_model_printed_at_half() {
        let drain = drilled(hole(Vec3::new(5.0, 5.0, 10.0), Vec3::Z), 0.5);
        assert!((drain.diameter_mm - 4.0).abs() < 1e-5, "2 mm once halved");
        assert!((drain.depth_mm - 2.0 * DEPTH_MM).abs() < 1e-5);
    }

    #[test]
    fn a_hole_in_a_model_stretched_unevenly_keeps_its_area_and_depth_on_the_plate() {
        let scale = Vec3::new(1.0, 1.5, 0.7);
        let transform = Transform {
            scale,
            ..Transform::default()
        };
        let mesh = cuboid(Vec3::ZERO, Vec3::splat(10.0));
        for (at, way) in [
            (Vec3::new(5.0, 5.0, 10.0), Vec3::Z),
            (Vec3::new(10.0, 5.0, 5.0), Vec3::X),
        ] {
            let drain = drains(&[hole(at, way)], &mesh, transform)[0];
            let across = scale.element_product() / scale.dot(way);
            let area = drain.diameter_mm.powi(2) * across;
            assert!((area - 4.0).abs() < 1e-4, "2 mm across {way}: {area}");
            let depth = drain.depth_mm * scale.dot(way);
            assert!((depth - DEPTH_MM).abs() < 1e-4, "along {way}: {depth}");
        }
    }

    #[test]
    fn a_square_hole_has_its_sides_along_the_faces_of_the_cube() {
        let square = Hole {
            square: true,
            ..hole(Vec3::new(10.0, 5.0, 5.0), Vec3::X)
        };
        let drain = drilled(square, 1.0);
        let (corner, sides) = drain.corner().expect("it has corners");
        let reach = corner * drain.diameter_mm / 2.0;
        assert_eq!(sides, 4);
        // A square of 2 mm has its corners 1 mm off its middle both ways.
        assert!(
            reach.abs().distance(Vec3::new(0.0, 1.0, 1.0)) < 1e-4,
            "a corner at {reach}"
        );
    }

    #[test]
    fn a_turned_hole_goes_along_its_own_z_and_not_its_normal() {
        // On the face x = 10, whose normal the turn makes its z; what is stored lies in the face.
        let turned = Hole {
            square: true,
            rotation_deg: Some(Vec3::new(90.0, 30.0, 90.0)),
            ..hole(Vec3::new(10.0, 5.0, 5.0), -Vec3::Z)
        };
        let drain = drilled(turned, 1.0);
        assert!(
            drain.axis.distance(-Vec3::X) < 1e-6,
            "straight in, not {}",
            drain.axis
        );
        assert_eq!(drain.kind, HoleKind::Drain);
        let (corner, _) = drain.corner().expect("it has corners");
        // Turned back by the 30 degrees, a square of 2 mm has its sides along the faces.
        let back = Quat::from_rotation_x(30_f32.to_radians());
        let reach = back * corner * drain.diameter_mm / 2.0;
        assert!(
            reach.abs().distance(Vec3::new(0.0, 1.0, 1.0)) < 1e-4,
            "a corner at {reach}"
        );
    }
}
