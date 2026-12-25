use core_geometry::{Mesh, Vec3};

use crate::LycheeError;
use crate::scene::is_within_reach;

/// Five `u32`: version, a constant 12, index count, coordinate count, zero.
const HEADER_BYTES: usize = 20;

/// The mesh in `bytes`, the entry called `name`.
pub(crate) fn read(name: &str, bytes: &[u8]) -> Result<Mesh, LycheeError> {
    parse(bytes).ok_or_else(|| LycheeError::BadMesh {
        name: name.to_owned(),
    })
}

fn parse(bytes: &[u8]) -> Option<Mesh> {
    let (words, []) = bytes.as_chunks::<4>() else {
        return None;
    };
    let (header, body) = words.split_at_checked(HEADER_BYTES / 4)?;
    let indices = u32::from_le_bytes(header[2]) as usize;
    let coordinates = u32::from_le_bytes(header[3]) as usize;
    let whole = indices.checked_add(coordinates)? == body.len();
    if !whole || !indices.is_multiple_of(3) || !coordinates.is_multiple_of(3) {
        return None;
    }

    let (faces, vertices) = body.split_at(indices);
    let count = coordinates / 3;
    let faces = (faces.as_chunks::<3>().0.iter())
        .map(|face| face.map(u32::from_le_bytes))
        .map(|face| face.iter().all(|at| (*at as usize) < count).then_some(face))
        .collect::<Option<Vec<_>>>()?;
    let vertices = (vertices.as_chunks::<3>().0.iter())
        .map(|vertex| Vec3::from_array(vertex.map(f32::from_le_bytes)))
        .map(|vertex| {
            let is_a_place = vertex.to_array().into_iter().all(is_within_reach);
            is_a_place.then_some(vertex)
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Mesh::new(vertices, faces))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle(indices: [u32; 3], corner: f32) -> Vec<u8> {
        let header = [2u32, 12, 3, 9, 0].into_iter().chain(indices);
        let corners = [0.0, 0.0, 0.0, corner, 0.0, 0.0, 0.0, 1.0, 0.0];
        header
            .flat_map(u32::to_le_bytes)
            .chain(corners.into_iter().flat_map(f32::to_le_bytes))
            .collect()
    }

    fn is_refused(bytes: &[u8]) -> bool {
        matches!(read("m.bin", bytes), Err(LycheeError::BadMesh { name }) if name == "m.bin")
    }

    #[test]
    fn a_triangle_reads_with_its_corners_and_winding() {
        let mesh = read("m.bin", &triangle([0, 1, 2], 1.0)).expect("a whole mesh");
        assert_eq!(mesh.faces, [[0, 1, 2]]);
        assert_eq!(mesh.vertices, [Vec3::ZERO, Vec3::X, Vec3::Y]);
    }

    #[test]
    fn a_mesh_cut_short_is_refused() {
        let whole = triangle([0, 1, 2], 1.0);
        assert!((0..whole.len()).all(|length| is_refused(&whole[..length])));
    }

    #[test]
    fn a_face_of_a_vertex_that_is_not_there_is_refused() {
        assert!(is_refused(&triangle([0, 1, 3], 1.0)));
    }

    #[test]
    fn a_vertex_that_is_no_number_is_refused() {
        assert!(is_refused(&triangle([0, 1, 2], f32::NAN)));
        assert!(
            is_refused(&triangle([0, 1, 2], 5e7)),
            "no printer is so large"
        );
    }
}
