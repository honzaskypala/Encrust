use std::f32::consts::{GOLDEN_RATIO, TAU};

use core_geometry::{Mesh, Scalar, Vec3, ball, cuboid, revolve, turns};

/// A solid Lychee makes itself, about its own middle and upright, by its diameters, mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Primitive {
    Box {
        size: Vec3,
    },
    /// A cone where one end is nothing across.
    Cylinder {
        bottom_mm: Scalar,
        top_mm: Scalar,
        height_mm: Scalar,
        sides: usize,
    },
    /// Its poles are on y.
    Ball {
        across_mm: Scalar,
        bands: usize,
        sides: usize,
    },
    /// A ring about y, measured to the middle of its tube.
    Torus {
        ring_mm: Scalar,
        tube_mm: Scalar,
        steps: usize,
        sides: usize,
    },
    Icosahedron {
        across_mm: Scalar,
    },
}

impl Primitive {
    /// The mesh Lychee makes of it, wound outward.
    pub(crate) fn mesh(self) -> Mesh {
        match self {
            Self::Box { size } => cuboid(-size / 2.0, size / 2.0),
            Self::Cylinder {
                bottom_mm,
                top_mm,
                height_mm,
                sides,
            } => {
                let outline: Vec<_> = turns(sides).collect();
                let rings = [(0.0, bottom_mm / 2.0), (height_mm, top_mm / 2.0)];
                revolve(Vec3::NEG_Z * height_mm / 2.0, Vec3::Z, &rings, &outline)
            }
            Self::Ball {
                across_mm,
                bands,
                sides,
            } => {
                let mut ball = ball(Vec3::ZERO, across_mm / 2.0, bands, sides);
                for at in &mut ball.vertices {
                    *at = Vec3::new(at.x, at.z, -at.y);
                }
                ball
            }
            Self::Torus {
                ring_mm,
                tube_mm,
                steps,
                sides,
            } => torus(ring_mm / 2.0, tube_mm / 2.0, steps, sides),
            Self::Icosahedron { across_mm } => icosahedron(across_mm / 4.0),
        }
    }
}

fn torus(ring_mm: Scalar, tube_mm: Scalar, steps: usize, sides: usize) -> Mesh {
    let turned = |at: usize, of: usize| (TAU * at as Scalar / of as Scalar).sin_cos();
    let vertices = (0..steps * sides)
        .map(|at| {
            let (rise, out) = turned(at % sides, sides);
            let (z, x) = turned(at / sides, steps);
            Vec3::new(x, 0.0, z) * (ring_mm + tube_mm * out) + Vec3::Y * tube_mm * rise
        })
        .collect();
    let at = |step: usize, side: usize| (step % steps * sides + side % sides) as u32;
    let faces = (0..steps * sides)
        .map(|at| (at / sides, at % sides))
        .flat_map(|(step, side)| {
            let (here, up) = (at(step, side), at(step, side + 1));
            let (on, on_up) = (at(step + 1, side), at(step + 1, side + 1));
            [[here, up, on_up], [here, on_up, on]]
        })
        .collect();
    Mesh::new(vertices, faces)
}

/// The corners of an icosahedron with edges of two, in the units of [`icosahedron`].
const CORNERS: [Vec3; 12] = {
    const T: Scalar = GOLDEN_RATIO;
    [
        Vec3::new(-1.0, T, 0.0),
        Vec3::new(1.0, T, 0.0),
        Vec3::new(-1.0, -T, 0.0),
        Vec3::new(1.0, -T, 0.0),
        Vec3::new(0.0, -1.0, T),
        Vec3::new(0.0, 1.0, T),
        Vec3::new(0.0, -1.0, -T),
        Vec3::new(0.0, 1.0, -T),
        Vec3::new(T, 0.0, -1.0),
        Vec3::new(T, 0.0, 1.0),
        Vec3::new(-T, 0.0, -1.0),
        Vec3::new(-T, 0.0, 1.0),
    ]
};

/// Its twenty faces, three corners each.
const FACES: [u32; 60] = [
    0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7, 1,
    8, 3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1,
];

fn icosahedron(half_edge_mm: Scalar) -> Mesh {
    let vertices = CORNERS.map(|corner| corner * half_edge_mm).to_vec();
    Mesh::new(vertices, FACES.as_chunks().0.to_vec())
}

#[cfg(test)]
mod tests {
    use core_geometry::{DEFAULT_WELD_TOLERANCE, diagnose, signed_volume, weld};

    use super::*;

    /// Each solid with the volume, mm3, and the size of the mesh Lychee 8.0.7 keeps of it.
    #[test]
    fn a_solid_is_the_one_lychee_makes() {
        let cylinder = |bottom_mm, top_mm, height_mm, sides| Primitive::Cylinder {
            bottom_mm,
            top_mm,
            height_mm,
            sides,
        };
        let ball = Primitive::Ball {
            across_mm: 14.0,
            bands: 24,
            sides: 32,
        };
        let torus = Primitive::Torus {
            ring_mm: 20.0,
            tube_mm: 4.0,
            steps: 20,
            sides: 20,
        };
        let icosahedron = Primitive::Icosahedron { across_mm: 12.0 };
        let size = Vec3::new(12.0, 16.0, 14.0);
        for (made, volume_mm3, size) in [
            (Primitive::Box { size }, 2688.0, size),
            (
                cylinder(12.0, 0.0, 20.0, 24),
                745.399,
                Vec3::new(12.0, 12.0, 20.0),
            ),
            (
                cylinder(14.0, 8.0, 15.0, 32),
                1451.472,
                Vec3::new(14.0, 14.0, 15.0),
            ),
            (ball, 1421.435, Vec3::splat(14.0)),
            (torus, 763.932, Vec3::new(24.0, 4.0, 24.0)),
            (icosahedron, 471.246, Vec3::splat(9.708_204)),
        ] {
            let mesh = weld(&made.mesh(), DEFAULT_WELD_TOLERANCE).mesh;
            let volume = signed_volume(&mesh);
            assert!(
                (volume - volume_mm3).abs() < 0.01,
                "{made:?} holds {volume}"
            );
            let bounds = mesh.aabb().expect("it has corners");
            assert!(
                bounds.maxs.distance(size / 2.0) < 1e-3,
                "{made:?}: {bounds:?}"
            );
            assert!(
                bounds.mins.distance(-size / 2.0) < 1e-3,
                "{made:?}: {bounds:?}"
            );
            let found = diagnose(&mesh);
            assert_eq!(
                (found.boundary_edges, found.unbalanced_edges, found.shells),
                (0, 0, 1),
                "{made:?} closes"
            );
        }
    }
}
