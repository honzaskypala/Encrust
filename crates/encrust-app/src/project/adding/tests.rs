use std::sync::Arc;

use core_geometry::Aabb;

use super::*;
use crate::app::open_by_what_it_is;
use crate::panels::fixtures::Parts;
use crate::project::missing;
use crate::project::tests::{
    chitubox_scene, finish_reading, lychee_scene, plate_of_one_box, saved,
};
use crate::state::Doc;
use crate::workspace::Tool;

/// A scene whose model is nowhere to be found.
fn lacking() -> Handed {
    let named = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../scene-lychee/tests/fixtures/named.lyt"
    );
    let bytes = std::fs::read(named).expect("the fixture reads");
    Handed::bytes("named.lyt", bytes.into())
}

fn clear_of_each_other(scene: &Scene) -> bool {
    let bounds: Vec<Aabb> = (scene.here())
        .filter_map(|object| object.world_bounds())
        .collect();
    let apart = |a: &Aabb, b: &Aabb| {
        a.maxs.x <= b.mins.x || b.maxs.x <= a.mins.x || a.maxs.y <= b.mins.y || b.maxs.y <= a.mins.y
    };
    (bounds.iter().enumerate()).all(|(index, a)| bounds[index + 1..].iter().all(|b| apart(a, b)))
}

#[test]
fn every_scene_dropped_on_an_empty_window_opens() {
    let mut parts = Parts::of(Doc::default(), Tool::Supports);
    let mut window = parts.window();
    for _ in 0..3 {
        open_by_what_it_is(&mut window, lychee_scene());
    }

    finish_reading(&mut window);

    assert_eq!(window.doc.scene.objects().len(), 3, "a cube of each");
    assert!(!window.machine.status.is_error());
    assert_eq!(window.doc.project.path, None, "Save has to ask where");
}

#[test]
fn a_scene_joins_unsaved_models_without_asking_and_clear_of_them() {
    let mut parts = plate_of_one_box();
    let mut window = parts.window();
    for _ in 0..2 {
        open_by_what_it_is(&mut window, lychee_scene());
    }

    finish_reading(&mut window);

    assert!(window.doc.project.asking.is_none(), "nothing is closed");
    assert_eq!(window.doc.scene.plates().len(), 1, "its one used plate");
    assert_eq!(window.doc.scene.here().count(), 3, "the box and two cubes");
    assert!(clear_of_each_other(&window.doc.scene));
}

#[test]
fn a_scene_given_up_leaves_the_others_to_open() {
    let mut parts = plate_of_one_box();
    let mut window = parts.window();
    for file in [lychee_scene(), lacking(), lychee_scene()] {
        open_by_what_it_is(&mut window, file);
    }
    finish_reading(&mut window);
    assert!(window.doc.project.missing.is_some(), "it asks for the file");

    missing::give_up(&mut window);
    finish_reading(&mut window);

    assert_eq!(window.doc.scene.objects().len(), 3, "the box and two cubes");
    assert!(
        window.machine.status.is_error(),
        "the scene opened after it does not hide what was left out"
    );
}

#[test]
fn a_scene_that_will_not_read_leaves_the_others_to_open() {
    let mut parts = plate_of_one_box();
    let mut window = parts.window();
    let broken = Handed::bytes("no.chitubox", Arc::from(&b"no scene"[..]));
    for file in [lychee_scene(), broken, chitubox_scene()] {
        open_by_what_it_is(&mut window, file);
    }

    finish_reading(&mut window);

    let standing = window.doc.scene.objects().len();
    assert_eq!(standing, 4, "the box, one cube and two");
    assert!(
        window.machine.status.is_error(),
        "the scene opened after it does not hide what was left out"
    );
}

#[test]
fn a_scene_dropped_with_a_project_joins_that_project_in_either_order() {
    let mut parts = plate_of_one_box();
    let project = saved(&parts.window());
    for scene_first in [true, false] {
        let mut parts = Parts::of(Doc::default(), Tool::Supports);
        let mut window = parts.window();
        let mut files = [project.clone(), lychee_scene()];
        if scene_first {
            files.reverse();
        }
        for file in files {
            open_by_what_it_is(&mut window, file);
        }

        finish_reading(&mut window);

        let standing = window.doc.scene.objects().len();
        assert_eq!(
            standing, 2,
            "the box and the cube, scene first: {scene_first}"
        );
    }
}

#[test]
fn a_scene_waits_while_the_window_asks_about_unsaved_work() {
    let mut parts = plate_of_one_box();
    let mut window = parts.window();
    let project = saved(&window);
    open_by_what_it_is(&mut window, lychee_scene());
    open_by_what_it_is(&mut window, project);
    finish_reading(&mut window);
    assert_eq!(window.doc.scene.objects().len(), 1, "it has not landed yet");

    window.doc.project.asking = None;
    finish_reading(&mut window);

    assert_eq!(window.doc.scene.objects().len(), 2, "backed out: it joins");
}

#[test]
fn a_scene_cancelled_while_it_is_read_leaves_the_others_to_open() {
    let mut parts = plate_of_one_box();
    let mut window = parts.window();
    for _ in 0..2 {
        open_by_what_it_is(&mut window, lychee_scene());
    }

    window.doc.project.skip_reading();
    finish_reading(&mut window);

    assert_eq!(window.doc.scene.objects().len(), 2, "the box and one cube");
}

#[test]
fn the_further_plates_of_a_scene_come_as_new_plates_behind_the_one_in_front() {
    let mut other = plate_of_one_box();
    let from = other.window();
    let second = from.doc.scene.add_plate();
    from.doc.scene.rename_plate(second, "Arms".to_owned());
    let mut project = super::super::captured(&from);
    let mut arm = project.manifest.objects[0].clone();
    (arm.plate, arm.id) = (second, ObjectId(arm.id.0 + 1));
    project.manifest.objects.push(arm);
    project.models.push(project.models[0].clone());

    let mut parts = plate_of_one_box();
    let mut window = parts.window();
    let spot = Spot {
        plate: window.doc.scene.active_key(),
        build: window.doc.plate.clone(),
    };
    join(&mut window, &lychee_scene(), Ok(project), &spot);

    let scene = &window.doc.scene;
    assert_eq!(scene.active_plate(), 0, "the plate in front stays there");
    assert_eq!(scene.on_plate(0).count(), 2);
    assert_eq!(scene.on_plate(1).count(), 1);
    assert_eq!(scene.plate_names()[1], "Arms");
}
