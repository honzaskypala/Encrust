use core_geometry::diagnose;

use super::*;
use crate::fixtures::profile;

/// A sphere tip 0.35 mm across sunk 0.2 mm, its cone 2 mm long, with the neck asked for.
fn sphere(neck_diameter_mm: Option<Scalar>) -> SupportProfile {
    let mut profile = profile();
    profile.tip.shape = ContactShape::Sphere;
    profile.tip.contact_diameter_mm = 0.35;
    profile.tip.contact_depth_mm = 0.2;
    profile.tip.neck_diameter_mm = neck_diameter_mm;
    profile.top.length_mm = 2.0;
    profile
}

/// The head of `profile` straight down from a face at z = 0.
fn hanging(profile: &SupportProfile) -> Mesh {
    mesh_head(Vec3::ZERO, -Vec3::Z * profile.top.length_mm, profile)
}

/// The radius of the lowest circle of the ball, the last above the cone's far end.
fn neck_mm(profile: &SupportProfile) -> Scalar {
    let mesh = hanging(profile);
    let above = mesh.vertices.iter().filter(|vertex| vertex.z > -1.0);
    let lowest = above.min_by(|a, b| a.z.total_cmp(&b.z));
    lowest.expect("a ball has rings").truncate().length()
}

#[test]
fn a_sphere_tips_cone_leaves_the_ball_at_the_neck_asked_for() {
    for (asked, want_mm) in [(None, 0.0875), (Some(0.3), 0.15), (Some(0.35), 0.175)] {
        let profile = sphere(asked);
        let got_mm = neck_mm(&profile);
        assert!(
            (got_mm - want_mm).abs() < 1e-4,
            "a neck of {asked:?} mm has a radius of {want_mm} mm, got {got_mm}"
        );
        let found = diagnose(&hanging(&profile));
        assert_eq!(found.boundary_edges, 0, "{asked:?}: it is closed");
        assert_eq!(found.degenerate_faces, 0, "{asked:?}");
    }
}

#[test]
fn a_wider_neck_leaves_the_ball_as_wide_and_as_deep() {
    let mesh = hanging(&sphere(Some(0.3)));
    let top = mesh.vertices.iter().map(|vertex| vertex.z);
    let top_mm = top.fold(Scalar::MIN, Scalar::max);
    assert!((top_mm - 0.2).abs() < 1e-5, "0.2 mm in, got {top_mm}");
    let ball = mesh.vertices.iter().filter(|vertex| vertex.z > -0.1);
    let widest_mm = ball
        .map(|vertex| vertex.truncate().length())
        .fold(0.0, Scalar::max);
    assert!(
        widest_mm > 0.173 && widest_mm < 0.17501,
        "the ball is 0.175 mm in radius, got {widest_mm}"
    );
}

#[test]
fn the_width_a_sphere_tip_holds_by_is_the_narrowest_it_is_drawn() {
    for asked in [None, Some(0.2), Some(0.3)] {
        let profile = sphere(asked);
        let (held_mm, drawn_mm) = (profile.held_radius_mm(), neck_mm(&profile));
        assert!(
            (held_mm - drawn_mm).abs() < 1e-4,
            "{asked:?}: read as {held_mm} mm, drawn {drawn_mm} mm"
        );
    }
}
