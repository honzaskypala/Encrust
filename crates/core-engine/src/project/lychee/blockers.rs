use core_geometry::{Scalar, Transform, Vec3};
use core_volume::Blocker;
use scene_lychee::{BlockerShape, Model};

/// Half the size of the solids a scene's matrix makes a blocker of, mm.
const HALF_MM: Scalar = 5.0;

/// No blocker comes out thinner than this, mm: one that is all wall still shows where it is.
const LEAST_MM: Scalar = 0.05;

/// The most rods one box is made of.
const MOST_ROWS: Scalar = 32.0;

/// The blockers of `model` standing at `transform`, in its own space. Encrust lays the shell's
/// wall round each (ADR 0396), so every one goes in smaller by that wall.
pub(super) fn blockers(model: &Model, transform: Transform) -> Vec<Blocker> {
    let wall_mm = model.hollowing.wall_mm / transform.least_scale();
    (model.blockers.iter())
        .flat_map(|blocker| solid(blocker, wall_mm))
        .collect()
}

/// `blocker` as balls and rods, which is all Encrust keeps a wall solid by: a box is a row of rods
/// along its longest side, and a cylinder is taken as the box around it.
fn solid(blocker: &scene_lychee::Blocker, wall_mm: Scalar) -> Vec<Blocker> {
    let middle = blocker.matrix.transform_point3(Vec3::ZERO);
    let mut sides =
        Vec3::AXES.map(|axis| (blocker.matrix.transform_vector3(axis * HALF_MM)).to_array());
    sides.sort_by(|a, b| Vec3::from(*a).length().total_cmp(&Vec3::from(*b).length()));
    let [narrow, broad, long] = sides.map(|side| {
        let side = Vec3::from(side);
        (side.normalize_or_zero(), side.length())
    });
    let radius_mm = (narrow.1 - wall_mm).max(LEAST_MM);
    if blocker.shape == BlockerShape::Sphere {
        return vec![Blocker::ball(middle, radius_mm)];
    }

    let past_radius = |side: (Vec3, Scalar)| side.0 * (side.1 - wall_mm - radius_mm).max(0.0);
    let (reach, spread) = (past_radius(long), past_radius(broad));
    let rows = (broad.1 / narrow.1).ceil().clamp(1.0, MOST_ROWS) as usize;
    (0..rows)
        .map(|row| {
            let share = (2 * row + 1) as Scalar / rows as Scalar - 1.0;
            let widened = share * rows as Scalar / (rows - 1).max(1) as Scalar;
            let at = middle + spread * widened;
            Blocker::along(at - reach, at + reach, radius_mm)
        })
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
    fn a_long_cylinder_is_one_rod_along_its_own_z() {
        let rod = walled(BlockerShape::Cylinder, Vec3::new(0.4, 0.4, 2.0));
        assert_eq!(rod.len(), 1);
        assert!(holds(&rod, Vec3::Z * 9.95) && !holds(&rod, Vec3::Z * 10.05));
        assert!(holds(&rod, Vec3::X * 1.95) && !holds(&rod, Vec3::X * 2.05));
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
