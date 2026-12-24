use std::f32::consts::TAU;
use std::iter;

use core_geometry::{Scalar, Transform, Vec3};
use core_volume::Blocker;
use scene_lychee::{BlockerShape, Model};

/// Half the size of the solids a scene's matrix makes a blocker of, mm.
const HALF_MM: Scalar = 5.0;

/// No blocker comes out thinner than this, mm: one that is all wall still shows where it is.
const LEAST_MM: Scalar = 0.05;

/// How far apart two rods of one blocker stand, in their radius: past the square root of two,
/// four of them would leave a gap.
const SPACING: Scalar = 1.2;

/// How far a rod's radius may be under half a blocker's narrow side and its broad one: finer rods
/// fill its corners better, and there are more of them.
const FINEST: [Scalar; 2] = [2.2, 10.0];

/// The most steps between the rods of a row, and half as many between rings: a sheet ends in gaps.
const MOST_STEPS: usize = 32;

/// The blockers of `model` standing at `transform`, in its own space. Encrust lays the shell's
/// wall round each (ADR 0396), so every one goes in smaller by that wall.
pub(super) fn blockers(model: &Model, transform: Transform) -> Vec<Blocker> {
    let wall_mm = model.hollowing.wall_mm / transform.least_scale();
    (model.blockers.iter())
        .flat_map(|blocker| solid(blocker, wall_mm))
        .collect()
}

/// `blocker` as balls and rods, which is all Encrust keeps a wall solid by: a box is a bundle of
/// rods along its longest side, and a cylinder one along its own z.
fn solid(blocker: &scene_lychee::Blocker, wall_mm: Scalar) -> Vec<Blocker> {
    let middle = blocker.matrix.transform_point3(Vec3::ZERO);
    let mut sides = Vec3::AXES.map(|axis| {
        let side = blocker.matrix.transform_vector3(axis * HALF_MM);
        (side.normalize_or_zero(), side.length())
    });
    let round = blocker.shape == BlockerShape::Cylinder;
    let section = if round { 2 } else { 3 };
    sides[..section].sort_by(|a, b| a.1.total_cmp(&b.1));
    let [narrow, broad, long] = sides;
    let least_mm = wall_mm + LEAST_MM;
    if blocker.shape == BlockerShape::Sphere {
        return vec![Blocker::ball(middle, narrow.1.max(least_mm) - wall_mm)];
    }

    let thin_mm = narrow.1.min(long.1);
    let radius_mm = (thin_mm / FINEST[0])
        .max(broad.1 / FINEST[1])
        .min(thin_mm)
        .max(least_mm);
    let [narrow, broad, reach] =
        [narrow, broad, long].map(|side| side.0 * (side.1 - radius_mm).max(0.0));
    let places = if round {
        rings(narrow, broad, radius_mm)
    } else {
        let (across, along) = (row(narrow, radius_mm), row(broad, radius_mm));
        (across.iter())
            .flat_map(|at| along.iter().map(move |on| *at + *on))
            .collect()
    };
    (places.into_iter())
        .map(|at| middle + at)
        .map(|at| Blocker::along(at - reach, at + reach, radius_mm - wall_mm))
        .collect()
}

/// How many steps rods of `radius_mm` take over `length_mm` with no gap between them.
fn steps(length_mm: Scalar, radius_mm: Scalar) -> usize {
    (length_mm / (SPACING * radius_mm)).ceil() as usize
}

/// Where rods stand in a row from `-half` to `half`.
fn row(half: Vec3, radius_mm: Scalar) -> Vec<Vec3> {
    let steps = steps(2.0 * half.length(), radius_mm).min(MOST_STEPS);
    (0..=steps)
        .map(|step| half * (2.0 * step as Scalar / steps.max(1) as Scalar - 1.0))
        .collect()
}

/// Where rods stand over the ellipse of the half axes `narrow` and `broad`, ring by ring.
fn rings(narrow: Vec3, broad: Vec3, radius_mm: Scalar) -> Vec<Vec3> {
    let rings = steps(broad.length(), radius_mm).min(MOST_STEPS / 2);
    let ring = |ring: usize| {
        let out = ring as Scalar / rings as Scalar;
        // A little closer along a ring than the rings are to each other.
        let count = 7 * ring;
        (0..count).map(move |step| {
            let (sin, cos) = (TAU * step as Scalar / count as Scalar).sin_cos();
            (narrow * sin + broad * cos) * out
        })
    };
    iter::once(Vec3::ZERO)
        .chain((1..=rings).flat_map(ring))
        .collect()
}

#[cfg(test)]
mod tests {
    use core_geometry::Mat4;

    use super::*;

    const WALL_MM: Scalar = 1.0;

    /// A blocker of 10 mm stretched by `scale` about (1, 2, 3), as the shell sees it.
    fn walled(shape: BlockerShape, scale: Vec3) -> Vec<Blocker> {
        let matrix = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0)) * Mat4::from_scale(scale);
        (solid(&scene_lychee::Blocker { shape, matrix }, WALL_MM).iter())
            .map(|blocker| blocker.walled(WALL_MM))
            .collect()
    }

    /// Whether the point `off` the middle is kept solid.
    fn holds(blockers: &[Blocker], off: Vec3) -> bool {
        let at = Vec3::new(1.0, 2.0, 3.0) + off;
        blockers.iter().any(|blocker| blocker.depth_at(at) > 0.0)
    }

    #[test]
    fn a_ball_keeps_its_size_with_the_wall_round_it() {
        let ball = walled(BlockerShape::Sphere, Vec3::splat(0.4));
        assert_eq!(ball.len(), 1);
        assert!(holds(&ball, Vec3::X * 1.95), "2 mm in radius");
        assert!(!holds(&ball, Vec3::X * 2.05));
    }

    #[test]
    fn a_long_cylinder_reaches_as_far_along_its_own_z_and_as_wide() {
        let rods = walled(BlockerShape::Cylinder, Vec3::new(0.4, 0.4, 2.0));
        assert!(holds(&rods, Vec3::Z * 9.95) && !holds(&rods, Vec3::Z * 10.05));
        assert!(holds(&rods, Vec3::X * 1.6) && !holds(&rods, Vec3::X * 2.05));
    }

    /// The share of the points within "inside" that is kept solid, and that of those without.
    fn shares(blockers: &[Blocker], inside: impl Fn(Vec3) -> bool) -> [Scalar; 2] {
        let mut points = [[0.0; 2]; 2];
        for at in 0..24usize.pow(3) {
            let index = [at % 24, at / 24 % 24, at / 576].map(|step| step as Scalar);
            let off = Vec3::from(index) / 2.0 - Vec3::splat(5.75);
            let of = &mut points[usize::from(!inside(off))];
            of[0] += Scalar::from(u8::from(holds(blockers, off)));
            of[1] += 1.0;
        }
        points.map(|[held, all]| held / all)
    }

    #[test]
    fn a_sheet_and_a_disc_are_no_thicker_than_they_were() {
        let sheet = walled(BlockerShape::Cube, Vec3::new(0.4, 10.0, 10.0));
        assert!(holds(&sheet, Vec3::X * 1.9) && !holds(&sheet, Vec3::X * 2.1));
        assert!(holds(&sheet, Vec3::new(0.0, 40.0, 40.0)));
        let disc = walled(BlockerShape::Cylinder, Vec3::new(8.0, 8.0, 0.4));
        assert!(holds(&disc, Vec3::Z * 1.9) && !holds(&disc, Vec3::Z * 2.1));
        assert!(holds(&disc, Vec3::X * 39.0) && !holds(&disc, Vec3::X * 41.0));
        assert!(
            sheet.len() + disc.len() < 1000,
            "{}",
            sheet.len() + disc.len()
        );
    }

    #[test]
    fn a_cube_and_a_cylinder_as_long_as_broad_are_no_balls() {
        let cube = walled(BlockerShape::Cube, Vec3::ONE);
        let [held, over] = shares(&cube, |off| off.abs().max_element() < 5.0);
        assert!(
            held > 0.8 && over == 0.0,
            "{held} of the cube, {over} past it"
        );
        let cylinder = walled(BlockerShape::Cylinder, Vec3::ONE);
        let round = |off: Vec3| off.truncate().length() < 5.0 && off.z.abs() < 5.0;
        let [held, over] = shares(&cylinder, round);
        assert!(
            held > 0.8 && over == 0.0,
            "{held} of the cylinder, {over} past it"
        );
    }

    #[test]
    fn a_flat_box_is_solid_from_side_to_side() {
        let slab = walled(BlockerShape::Cube, Vec3::new(0.4, 2.0, 3.0));
        for y in [-9.5, -5.0, -2.0, 0.0, 3.0, 9.5] {
            assert!(holds(&slab, Vec3::new(0.0, y, 0.0)), "a gap at {y}");
        }
        assert!(!holds(&slab, Vec3::Y * 10.05) && !holds(&slab, Vec3::X * 2.05));
    }

    #[test]
    fn a_blocker_flattened_to_nothing_is_harmless() {
        assert!(walled(BlockerShape::Cube, Vec3::ZERO).len() <= 1);
    }
}
