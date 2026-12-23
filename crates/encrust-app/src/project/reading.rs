//! A scene of another program read on a thread of its own: its models may have to be mended and
//! hollowed, which takes from a blink to many seconds. A project of ours builds nothing (ADR 0191).

use core_engine::project::{Project, digest};

use super::adding::{self, Spot};
use super::missing::{Found, hold_back};
use super::{Asking, captured, holds_unsaved_models, put_down, read};
use crate::files::Handed;
use crate::i18n::tr;
use crate::job::Worker;
use crate::panels::Window;

/// Where a scene goes once it has been read.
#[derive(Debug, Clone)]
pub(super) enum Place {
    /// In place of everything in hand.
    Instead,
    /// Beside the models in hand.
    Beside(Spot),
}

/// A scene on its way onto the plate.
#[derive(Debug)]
pub(super) struct Reading {
    job: Worker<anyhow::Result<Project>>,
    pub(super) file: Handed,
    found: Vec<Found>,
    place: Place,
    /// The digest of the plate as it was when the scene was asked for.
    before: u64,
}

impl Reading {
    pub(super) fn into_scene(self) -> (Handed, Place) {
        (self.file, self.place)
    }
}

/// Starts reading `file`, to stand where `place` says; `found` are the files the user found for its
/// models.
pub(super) fn start(window: &mut Window, file: Handed, found: Vec<Found>, place: Place) {
    let (source, given) = (file.clone(), found.clone());
    let job = Worker::spawn(
        move |_, _| read(&source, &given),
        || Err(anyhow::anyhow!(tr!("project-read-lost"))),
    );
    window.doc.project.reading = Some(Reading {
        job,
        file,
        found,
        place,
        before: digest(&captured(window).manifest),
    });
}

/// Puts a scene that has been read where it goes, asking first about models put meanwhile where it
/// takes their place, and goes on to the next. Answers whether one is still to be read.
pub fn poll(window: &mut Window) -> bool {
    // What is asked may put another project in the plate's place, which a scene then joins.
    if window.doc.project.asking.is_some() {
        return false;
    }
    let Some(reading) = &mut window.doc.project.reading else {
        return adding::next(window);
    };
    let Some(project) = reading.job.poll() else {
        return true;
    };
    let Some(Reading {
        file,
        found,
        place,
        before,
        ..
    }) = window.doc.project.reading.take()
    else {
        return false;
    };
    let project = match project {
        Ok(project) => Ok(project),
        Err(error) => match hold_back(window, &file, (found, place.clone()), error) {
            Some(error) => Err(error),
            None => return true,
        },
    };
    match place {
        Place::Beside(spot) => adding::join(window, &file, project, &spot),
        Place::Instead => {
            let moved = digest(&captured(window).manifest) != before;
            if project.is_ok() && moved && holds_unsaved_models(window) {
                window.doc.project.asking = Some(Asking::Open(file));
            } else {
                put_down(window, &file, project);
            }
        }
    }
    adding::next(window)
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
        start(
            &mut window,
            Handed::bytes("gone.lys", [].into()),
            Vec::new(),
            Place::Instead,
        );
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
