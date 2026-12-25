//! A scene that only names the files of its models, held back while the user finds one that is not
//! where the scene says nor beside it.

use std::path::Path;

use core_engine::project::ProjectError;
use core_mesh_io::{read_beside, read_relative};

use super::reading::{self, Place};
use super::{adding, put_down};
use crate::files::{self, Handed};
use crate::i18n::tr;
use crate::panels::Window;

/// A file the user found for a model of a scene.
#[derive(Debug, Clone)]
pub(super) struct Found {
    /// The file as the scene names it.
    name: String,
    file: Handed,
}

/// A scene waiting for the file of one of its models.
#[derive(Debug)]
pub(super) struct Missing {
    scene: Handed,
    /// The file as the scene names it.
    name: String,
    question: String,
    /// What was found before, for the other models of the scene.
    found: Vec<Found>,
    place: Place,
    /// Why the scene does not open, said when the user gives it up.
    error: anyhow::Error,
    /// The dialog is open.
    asked: bool,
}

impl Missing {
    pub(super) fn into_scene(self) -> (Handed, Place) {
        (self.scene, self.place)
    }
}

/// Holds `scene` back when `error` is about a file the user can find; any other is handed back.
pub(super) fn hold_back(
    window: &mut Window,
    scene: &Handed,
    (found, place): (Vec<Found>, Place),
    error: anyhow::Error,
) -> Option<anyhow::Error> {
    let (name, question) = match error.downcast_ref() {
        Some(ProjectError::ModelNotFound { model, file }) => (
            file.clone(),
            tr!(
                "project-model-missing",
                model = model.clone(),
                file = files::file_name(Path::new(file))
            ),
        ),
        Some(ProjectError::OtherModel { model, file }) => (
            file.clone(),
            tr!(
                "project-model-other",
                model = model.clone(),
                file = files::file_name(Path::new(file))
            ),
        ),
        _ => return Some(error),
    };
    window.doc.project.missing = Some(Missing {
        scene: scene.clone(),
        name,
        question,
        found,
        place,
        error,
        asked: false,
    });
    None
}

/// Asks once where the file of a model is, in the system's own dialog.
#[cfg(not(target_arch = "wasm32"))]
pub fn ask(window: &mut Window) {
    // A second dialog is never shown, so its answer would never come.
    if crate::dialogs::is_open() {
        return;
    }
    let Some(missing) = &mut window.doc.project.missing else {
        return;
    };
    if std::mem::replace(&mut missing.asked, true) {
        return;
    }
    let dialog = rfd::FileDialog::new()
        .add_filter(tr!("filter-mesh"), &files::MESHES)
        .set_title(&missing.question);
    crate::dialogs::show_and_hear(
        move || dialog.pick_file(),
        |window, path| match path {
            Some(path) => take(window, Handed::Path(path)),
            None => give_up(window),
        },
    );
}

/// A browser opens a dialog only at a press, so the scene says what to pick together with it.
#[cfg(target_arch = "wasm32")]
pub fn ask(window: &mut Window) {
    give_up(window);
}

/// Leaves the plate as it is and says why the scene did not open; the scenes after it still do.
pub(super) fn give_up(window: &mut Window) {
    let Some(missing) = window.doc.project.missing.take() else {
        return;
    };
    match missing.place {
        Place::Instead => put_down(window, &missing.scene, Err(missing.error)),
        Place::Beside(spot) => adding::join(window, &missing.scene, Err(missing.error), &spot),
    }
}

/// Reads the waiting scene again with `file` for the model it misses.
pub fn take(window: &mut Window, file: Handed) {
    let Some(missing) = window.doc.project.missing.take() else {
        return;
    };
    let Missing {
        scene,
        name,
        mut found,
        place,
        ..
    } = missing;
    found.retain(|one| one.name != name);
    found.push(Found { name, file });
    reading::start(window, scene, found, place);
}

/// The bytes of the file `scene` calls `name`: the one the user found for it, the one lying there,
/// or one of that name next to a file found for another model.
pub(super) fn bytes_of(scene: &Handed, found: &[Found], name: &str) -> Option<Vec<u8>> {
    let given = found.iter().find(|one| one.name == name);
    given
        .and_then(|one| one.file.read().ok())
        .or_else(|| match scene {
            Handed::Path(path) => read_relative(path.parent()?, name),
            Handed::Bytes { .. } => scene.beside(name),
        })
        .or_else(|| {
            let name = Path::new(name).file_name()?.to_str()?;
            (found.iter()).find_map(|one| match &one.file {
                Handed::Path(path) => read_beside(path.parent()?, name),
                Handed::Bytes { .. } => None,
            })
        })
}

#[cfg(test)]
mod tests;
