use core_geometry::{Aabb, BoundingVolume, Mesh, Transform, placed_aabb, transform_mesh};
use rayon::prelude::*;
use scene_lychee::Model;

use super::super::ProjectError;
use super::bodies::Body;

/// The body of each of `models` that stands in one that is a hole, with that taken out of it: with
/// no faces where nothing is left. A model is its one of `bodies` at its one of `transforms`.
pub(super) fn cut(
    models: &[Model],
    transforms: &[Transform],
    bodies: &[&Body],
) -> Result<Vec<Option<Body>>, ProjectError> {
    let holes: Vec<(usize, Mesh, Aabb)> = (models.iter().zip(transforms).zip(bodies))
        .filter(|((model, _), _)| model.is_hole)
        .filter_map(|((model, at), body)| {
            let hole = transform_mesh(&body.source, *at);
            let bounds = hole.aabb().filter(|_| at.inverse_matrix().is_some())?;
            Some((model.plate, hole, bounds))
        })
        .collect();
    (models.par_iter().zip(transforms).zip(bodies))
        .map(|((model, at), body)| {
            let stands = (!holes.is_empty() && !model.is_hole)
                .then(|| placed_aabb(&body.source, *at))
                .flatten();
            let Some(stands) = stands else {
                return Ok(None);
            };
            let taken: Vec<Mesh> = (holes.iter())
                .filter(|(plate, _, bounds)| *plate == model.plate && bounds.intersects(&stands))
                .filter_map(|(_, hole, _)| in_space_of(*at, hole))
                .collect();
            if taken.is_empty() {
                return Ok(None);
            }
            (body.without(taken).map(Some)).map_err(|source| ProjectError::NotCut {
                model: model.name.clone(),
                source,
            })
        })
        .collect()
}

/// `placed`, a mesh on the plate, in the space of a model standing at `at`.
fn in_space_of(at: Transform, placed: &Mesh) -> Option<Mesh> {
    let back = at.inverse_matrix()?;
    let mut mesh = placed.clone();
    for vertex in &mut mesh.vertices {
        *vertex = back.transform_point3(*vertex);
    }
    if at.is_mirrored() {
        for face in &mut mesh.faces {
            face.swap(1, 2);
        }
    }
    Some(mesh)
}

#[cfg(test)]
mod tests {
    use core_geometry::{Vec3, cuboid, signed_volume};

    use super::super::tests::made_box;
    use super::*;

    /// A cube of 10 mm standing at `at` on plate 0, and one of 4 mm that is a hole `off` its
    /// middle on `plate`: how much of the cube is left, mm3.
    fn left(at: Transform, off: Vec3, plate: usize) -> Result<Option<f32>, ProjectError> {
        let cube = |half_mm: f32| cuboid(Vec3::splat(-half_mm), Vec3::splat(half_mm));
        let (solid, tool) = (Body::sound(&cube(5.0)), Body::sound(&cube(2.0)));
        let mut hole = Model {
            is_hole: true,
            ..made_box()
        };
        hole.plate = plate;
        let hole_at = Transform::from_translation(at.translation + off);
        let cut = cut(&[made_box(), hole], &[at, hole_at], &[&solid, &tool])?;
        assert!(cut[1].is_none(), "a hole is not cut itself");
        Ok(cut[0].as_ref().map(|body| signed_volume(&body.source)))
    }

    #[test]
    fn a_hole_is_taken_out_of_the_model_it_stands_in() {
        let at = Transform::from_translation(Vec3::new(30.0, 0.0, 5.0));
        let on_top = Vec3::Z * 4.0;
        let volume = left(at, on_top, 0).expect("it cuts").expect("they meet");
        assert!((volume - 952.0).abs() < 1e-2, "less 4 x 4 x 3 mm: {volume}");
        assert!(matches!(left(at, on_top, 1), Ok(None)), "another plate");
        assert!(matches!(left(at, Vec3::Z * 8.0, 0), Ok(None)), "beside it");
    }

    #[test]
    fn a_hole_keeps_its_size_in_a_model_printed_mirrored_at_double() {
        let at = Transform {
            scale: Vec3::new(-2.0, 2.0, 2.0),
            ..Transform::default()
        };
        let volume = left(at, Vec3::ZERO, 0)
            .expect("it cuts")
            .expect("they meet");
        assert!((volume - 992.0).abs() < 1e-2, "less 2 mm cubed: {volume}");
    }

    #[test]
    fn nothing_is_left_of_a_model_all_within_a_hole() {
        let at = Transform {
            scale: Vec3::splat(0.1),
            ..Transform::default()
        };
        assert_eq!(left(at, Vec3::ZERO, 0).expect("it cuts"), Some(0.0));
    }

    #[test]
    fn a_model_that_cannot_be_cut_is_refused_by_name() {
        let solid = cuboid(Vec3::splat(-5.0), Vec3::splat(5.0));
        let no_surface = Mesh::new(solid.vertices.clone(), Vec::new());
        let hole = Model {
            is_hole: true,
            ..made_box()
        };
        let (solid, tool) = (Body::sound(&solid), Body::sound(&no_surface));
        let stood = [Transform::default(); 2];
        let refused = cut(&[made_box(), hole], &stood, &[&solid, &tool]).map(|_| ());
        assert!(
            matches!(refused, Err(ProjectError::NotCut { .. })),
            "{refused:?}"
        );
    }
}
