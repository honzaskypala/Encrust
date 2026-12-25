use super::*;

/// A support on the plate whose body is "across" at the foot, or says nothing of that.
fn support(across: Option<Scalar>) -> Support {
    raw_support(across).read(&HashMap::new())
}

fn raw_support(across: Option<Scalar>) -> RawSupport {
    let xyz = serde_json::json!({"x": 0.0, "y": 0.0, "z": 0.0});
    let head = serde_json::json!({"pointDiameter": 0.4, "diameter": 1.3, "length": 3.0});
    let mut base = serde_json::json!({"diameter": 9.0, "length": 0.5, "joinLength": 4.0});
    if let Some(across) = across {
        base["joinDiameter"] = across.into();
    }
    let support = serde_json::json!({
        "isBaseTip": false, "tip": xyz, "base": xyz, "settings": {"tip": head, "base": base},
    });
    serde_json::from_value(support).expect("a whole support")
}

#[test]
fn a_column_is_as_wide_as_its_base_says_and_never_under_its_pillar() {
    let across = |said| support(said).column_diameter_mm;
    assert_eq!([Some(2.5), Some(0.9), None].map(across), [2.5, 1.3, 1.3]);
}

#[test]
fn a_support_whose_end_is_no_place_ends_nowhere() {
    let mut support = raw_support(None);
    support.base.y = Scalar::NAN;
    let read = support.read(&HashMap::new());
    assert!(matches!(
        (read.upper, read.lower),
        (End::Model { .. }, End::Lost)
    ));
    support.tip.z = Scalar::NEG_INFINITY;
    assert!(matches!(support.read(&HashMap::new()).upper, End::Lost));
}

#[test]
fn a_hole_that_is_nowhere_or_goes_no_way_is_left_out() {
    let hole = || -> RawHole {
        let xyz = serde_json::json!({"x": 0.0, "y": 0.0, "z": 1.0});
        let hole = serde_json::json!({
            "tip": xyz, "tipNormal": xyz, "tipRotation": xyz,
            "settings": {"diameter": 2.0, "depth": 3.0},
        });
        serde_json::from_value(hole).expect("a whole hole")
    };
    assert!(hole().read().is_some());
    let [mut nowhere, mut no_way, mut unturned] = [hole(), hole(), hole()];
    nowhere.tip.x = Scalar::NAN;
    no_way.tip_normal.x = Scalar::NAN;
    unturned.tip_rotation = Some(Xyz {
        x: Scalar::NAN,
        ..unturned.tip
    });
    assert!(
        [nowhere, no_way, unturned]
            .iter()
            .all(|hole| hole.read().is_none())
    );
}

/// An object of Lychee's "kind" with "properties", as a scene keeps it.
fn object(kind: &str, properties: &serde_json::Value) -> Object {
    let xyz = serde_json::json!({"x": 8.0, "y": 8.0, "z": 8.0});
    let mut object = serde_json::json!({
        "name": kind, "type": kind, "properties": {"hash": kind}, "dimension": xyz,
        "position": xyz, "rotation": xyz, "scale": xyz, "isHole": kind == "cylinder",
    });
    for (name, value) in properties.as_object().expect("numbers by name") {
        object["properties"][name] = value.clone();
    }
    serde_json::from_value(object).expect("a whole object")
}

#[test]
fn a_solid_lychee_made_is_read_by_its_numbers() {
    let read = |kind, properties| object(kind, &properties).primitive();
    let size = Vec3::splat(8.0);
    assert_eq!(
        read("cube", serde_json::json!({})),
        Some(Primitive::Box { size })
    );
    let numbers = serde_json::json!({
        "diameterTop": 8, "diameterBottom": 14, "height": 15, "radialSegments": 4e9,
    });
    let cylinder = Primitive::Cylinder {
        bottom_mm: 14.0,
        top_mm: 8.0,
        height_mm: 15.0,
        sides: 256,
    };
    assert_eq!(read("cylinder", numbers), Some(cylinder));
    let numbers = serde_json::json!({
        "diameter": 20, "height": 9, "tube": 4, "widthSegments": 32, "heightSegments": 24,
        "radialSegments": 12, "tubularSegments": 30,
    });
    let kinds = ["cone", "sphere", "torus", "icosahedron", "text"];
    let [cone, ball, torus, icosahedron, text] = kinds.map(|kind| read(kind, numbers.clone()));
    assert!(matches!(
        cone,
        Some(Primitive::Cylinder {
            top_mm: 0.0,
            sides: 32,
            ..
        })
    ));
    assert!(matches!(
        ball,
        Some(Primitive::Ball {
            bands: 24,
            sides: 32,
            ..
        })
    ));
    assert!(matches!(
        torus,
        Some(Primitive::Torus {
            steps: 30,
            sides: 12,
            ..
        })
    ));
    assert!(matches!(
        icosahedron,
        Some(Primitive::Icosahedron { across_mm: 20.0 })
    ));
    assert_eq!(text, None, "its shape is not in its numbers");
    assert_eq!(read("sphere", serde_json::json!({})), None);
}

#[test]
fn a_model_that_comes_with_lychee_is_named_by_its_file() {
    let file = "/Applications/Lychee.app/stl/test.stl";
    let object = object("libraryFile", &serde_json::json!({"file": file}));
    let model = object.model(0, Vec::new(), Vec::new());
    assert_eq!(model.file.as_deref(), Some("test.stl"));
    assert_eq!((model.relative, model.is_hole), (None, false));
}

#[test]
fn a_lattice_is_one_only_where_the_cavity_is_filled() {
    let read = |filled| {
        let strut = serde_json::json!({"mm": 2, "interval": 8.7, "type": "lattice"});
        let said = serde_json::json!({"infillEnabled": filled, "infillStrut": strut});
        let hollowing: Hollowing = serde_json::from_value(said).expect("it reads");
        hollowing.lattice().map(|lattice| lattice.strut_mm)
    };
    assert_eq!([read(true), read(false)], [Some(2.0), None]);
}

#[test]
fn only_a_way_from_the_scene_is_one() {
    let way = |relative: &str| {
        let relative = Some(relative.to_owned());
        (Properties {
            relative,
            ..Properties::default()
        })
        .way()
    };
    assert_eq!(way("../bust.stl").as_deref(), Some("../bust.stl"));
    assert_eq!(
        way("..\\parts\\bust.stl").as_deref(),
        Some("../parts/bust.stl")
    );
    assert_eq!(
        way("../STL 1:35/bust.stl").as_deref(),
        Some("../STL 1:35/bust.stl")
    );
    for whole in [
        "/bust.stl",
        "C:\\bust.stl",
        "../../C:\\bust.stl",
        "\\\\host\\bust.stl",
        "",
    ] {
        assert_eq!(way(whole), None, "{whole}");
    }
}
