use std::path::PathBuf;
use std::sync::Arc;

use super::*;
use crate::panels::fixtures::Parts;
use crate::project::open;
use crate::project::tests::finish_reading;
use crate::state::Doc;
use crate::workspace::Tool;

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../scene-lychee/tests/fixtures/"
);

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(FIXTURES).join(name)).expect("the fixture reads")
}

/// A scene handed over without the file of its models.
fn alone() -> Handed {
    Handed::bytes("named.lyt", Arc::from(fixture("named.lyt")))
}

fn cube() -> Handed {
    Handed::Path(PathBuf::from(FIXTURES).join("open-cube.obj"))
}

#[test]
fn a_scene_waits_for_the_file_the_user_finds() {
    let mut parts = Parts::of(Doc::default(), Tool::Supports);
    let mut window = parts.window();
    open(&mut window, &alone());
    finish_reading(&mut window);
    let waiting = window.doc.project.missing.as_ref().expect("it asks");
    assert!(waiting.question.contains("open-cube.obj"));
    assert!(!window.machine.status.is_error(), "nothing has failed yet");

    let other = b"v 0 0 0\nv 9 0 0\nv 0 9 9\nf 1 2 3\n";
    take(
        &mut window,
        Handed::bytes("other.obj", Arc::from(&other[..])),
    );
    finish_reading(&mut window);
    assert!(window.doc.project.missing.is_some(), "it asks again");

    take(&mut window, cube());
    finish_reading(&mut window);
    assert!(window.doc.project.missing.is_none());
    assert_eq!(window.doc.scene.objects().len(), 3);
}

#[test]
fn a_scene_given_up_says_what_it_lacks() {
    let mut parts = Parts::of(Doc::default(), Tool::Supports);
    let mut window = parts.window();
    open(&mut window, &alone());
    finish_reading(&mut window);

    give_up(&mut window);

    assert!(window.doc.project.missing.is_none());
    assert!(window.machine.status.is_error());
    assert!(window.doc.scene.is_empty());
}

/// A dialog asked for under another is never shown, and its scene would wait for ever.
#[test]
fn a_scene_asks_once_the_dialog_already_open_is_answered() {
    let mut parts = Parts::of(Doc::default(), Tool::Supports);
    let mut window = parts.window();
    open(&mut window, &alone());
    finish_reading(&mut window);
    crate::dialogs::show(|| None, |_, _| {});

    ask(&mut window);

    let waiting = window.doc.project.missing.as_ref().expect("it still waits");
    assert!(!waiting.asked, "nothing was shown to answer");
    #[cfg(target_os = "macos")]
    crate::dialogs::run_waiting();
    crate::dialogs::take(&mut window, &egui::Context::default());
    assert!(!crate::dialogs::is_open(), "it asks on the next frame");
}

#[test]
fn another_model_is_taken_from_the_folder_of_the_one_found() {
    let found = [Found {
        name: "../bust.stl".to_owned(),
        file: cube(),
    }];
    let bytes = |name| bytes_of(&alone(), &found, name);
    assert_eq!(bytes("../bust.stl"), Some(fixture("open-cube.obj")));
    assert_eq!(bytes("../cube.lys"), Some(fixture("cube.lys")));
    assert_eq!(bytes("../hand.stl"), None);
}
