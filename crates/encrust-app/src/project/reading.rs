//! A scene of another program read on a thread of its own: its models may have to be mended and
//! hollowed, which takes from a blink to many seconds. A project of ours builds nothing (ADR 0191).

use core_engine::project::{Project, digest};

use super::{Asking, captured, holds_unsaved_models, put_down, read};
use crate::files::Handed;
use crate::i18n::tr;
use crate::job::Worker;
use crate::panels::Window;

/// A scene on its way onto the plate.
#[derive(Debug)]
pub(super) struct Reading {
    job: Worker<anyhow::Result<Project>>,
    pub(super) file: Handed,
    /// The digest of the plate it was asked to take the place of.
    before: u64,
}

/// Starts reading `file`, to stand in place of the plate as it is now.
pub(super) fn start(window: &mut Window, file: Handed) {
    let source = file.clone();
    let job = Worker::spawn(
        move |_, _| read(&source),
        || Err(anyhow::anyhow!(tr!("project-read-lost"))),
    );
    window.doc.project.reading = Some(Reading {
        job,
        file,
        before: digest(&captured(window).manifest),
    });
}

/// Puts a scene that has been read in the plate's place, asking first about models put there
/// meanwhile. Answers whether one is still being read.
pub fn poll(window: &mut Window) -> bool {
    let Some(reading) = &mut window.doc.project.reading else {
        return false;
    };
    let Some(project) = reading.job.poll() else {
        return true;
    };
    let Some(Reading { file, before, .. }) = window.doc.project.reading.take() else {
        return false;
    };
    let moved = digest(&captured(window).manifest) != before;
    if project.is_ok() && moved && holds_unsaved_models(window) {
        window.doc.project.asking = Some(Asking::Open(file));
    } else {
        put_down(window, &file, project);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::fixtures::Parts;
    use crate::state::Doc;
    use crate::workspace::Tool;

    /// The window settles its own printer and plate in the frames after it opens on a scene.
    #[test]
    fn a_plate_with_no_models_that_moved_meanwhile_is_taken_without_reading_again() {
        let mut parts = Parts::of(Doc::default(), Tool::Supports);
        let mut window = parts.window();
        let mut project = captured(&window);
        project.manifest.plates.truncate(1);
        start(&mut window, Handed::bytes("gone.lys", [].into()));
        let reading = window.doc.project.reading.as_mut().expect("it has begun");
        reading.job = Worker::spawn(move |_, _| Ok(project), || Err(anyhow::anyhow!("lost")));
        window.doc.scene.add_plate();

        while poll(&mut window) {
            std::thread::yield_now();
        }

        assert_eq!(window.doc.scene.plates().len(), 1, "the scene's own plate");
        assert!(!window.machine.status.is_error());
    }
}
