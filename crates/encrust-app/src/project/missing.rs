//! A scene that only names the files of its models, held back while the user finds one that is not
//! where the scene says nor beside it.

use std::path::Path;

use core_engine::project::ProjectError;
use core_mesh_io::{read_beside, read_relative};

use super::{put_down, reading};
use crate::files::{self, Handed, Wanted};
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
    /// Why the scene does not open, said when the user gives it up.
    error: anyhow::Error,
    /// The dialog runs on the next frame: opened from under our own modal it never comes back.
    picking: bool,
}

/// Holds `scene` back when `error` is about a file the user can find; any other is handed back.
pub(super) fn hold_back(
    window: &mut Window,
    scene: &Handed,
    found: Vec<Found>,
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
        error,
        picking: false,
    });
    None
}

/// Asks where the file of a model is, for as long as a scene waits for one.
pub fn ask(ui: &egui::Ui, window: &mut Window) {
    let Some(missing) = &mut window.doc.project.missing else {
        return;
    };
    if std::mem::take(&mut missing.picking) {
        if let Some(file) = files::pick(Wanted::SceneModel) {
            take(window, file);
        }
        return;
    }
    let mut given_up = false;
    egui::Modal::new(egui::Id::new("missing-model")).show(ui.ctx(), |ui| {
        ui.label(&missing.question);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr!("project-find-model")).clicked() {
                missing.picking = true;
                ui.ctx().request_repaint();
            }
            given_up = ui.button(tr!("common-cancel")).clicked();
        });
    });
    if given_up {
        give_up(window);
    }
}

/// Leaves the plate as it is and says why the scene did not open.
fn give_up(window: &mut Window) {
    if let Some(missing) = window.doc.project.missing.take() {
        put_down(window, &missing.scene, Err(missing.error));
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
        ..
    } = missing;
    found.retain(|one| one.name != name);
    found.push(Found { name, file });
    reading::start(window, scene, found);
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
