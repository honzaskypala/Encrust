//! Scenes of another program joining the models in hand. They are read one after another, so one
//! that fails or is given up takes none of the others with it (ADR 0517).

use std::collections::{BTreeMap, VecDeque};

use core_engine::project::{Manifest, Project};

use super::reading::{self, Place, Reading};
use super::{inserted, missing, put_down, remember};
use crate::arrange::make_room_for;
use crate::files::Handed;
use crate::i18n::tr;
use crate::panels::{Window, frame_view};
use crate::plate::BuildPlate;
use crate::scene::{ObjectId, PlateKey, Scene};
use crate::status::Status;

/// The scenes still to be read, in the order they came.
#[derive(Debug, Default)]
pub(super) struct Adding {
    waiting: VecDeque<(Handed, Spot)>,
    /// Why some did not open, said until the last of them has been read.
    refused: Vec<String>,
}

impl Adding {
    pub(super) fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }
}

/// The plate in front when a scene came, which it joins whichever is in front later (#319).
#[derive(Debug, Clone)]
pub(super) struct Spot {
    plate: PlateKey,
    build: BuildPlate,
}

/// Adds the models of the scene `file` to those in hand, once the scenes before it are read.
pub fn add(window: &mut Window, file: Handed) {
    let spot = Spot {
        plate: window.doc.scene.active_key(),
        build: window.doc.plate.clone(),
    };
    let project = &mut window.doc.project;
    if !project.is_adding() {
        project.adding.refused.clear();
    }
    project.adding.waiting.push_back((file, spot));
    next(window);
}

/// Puts the scene being read or waiting for a file back in front of those to come, if it joins the
/// models in hand; one that was to take their place is forgotten.
pub(super) fn make_way(window: &mut Window) {
    let project = &mut window.doc.project;
    let missing = project.missing.take().map(missing::Missing::into_scene);
    let current = project.reading.take().map(Reading::into_scene).or(missing);
    if let Some((file, Place::Beside(spot))) = current {
        project.adding.waiting.push_front((file, spot));
    }
}

/// Starts reading the next scene unless one is read or waits for a file; answers whether it did.
pub(super) fn next(window: &mut Window) -> bool {
    let project = &mut window.doc.project;
    if !project.is_idle() {
        return false;
    }
    let Some((file, spot)) = project.adding.waiting.pop_front() else {
        return false;
    };
    reading::start(window, file, Vec::new(), Place::Beside(spot));
    true
}

/// Stands the scene `read` from `file` beside what is there, or notes why it would not read. A
/// window with nothing in it takes the scene whole, its plates and support groups as they are.
pub(super) fn join(window: &mut Window, file: &Handed, read: anyhow::Result<Project>, spot: &Spot) {
    let joined = match read {
        Err(error) => Err(Status::failed(&error)),
        Ok(project) if holds_nothing(window) => {
            put_down(window, file, Ok(project));
            Ok(())
        }
        Ok(project) => stand_beside(window, file, project, spot),
    };
    let refused = &mut window.doc.project.adding.refused;
    if let Err(Status::Error(why)) = joined {
        refused.push(why);
    }
    if !refused.is_empty() {
        window.machine.status = Status::Error(refused.join("\n"));
    }
}

/// Nothing stands there or can be brought back, and no file is open.
fn holds_nothing(window: &Window) -> bool {
    let scene = &window.doc.scene;
    scene.is_empty()
        && scene.plates().len() == 1
        && window.doc.project.path.is_none()
        && !window.doc.history.can_undo()
}

/// Puts the models of `project` on the plate of `spot`, on free room where others stand, and those
/// of its further plates on new ones.
fn stand_beside(
    window: &mut Window,
    file: &Handed,
    mut project: Project,
    spot: &Spot,
) -> Result<(), Status> {
    let preview = project.preview.take();
    let scene = &mut window.doc.scene;
    let (plate, build) = match scene.plate_keyed(spot.plate) {
        // Another printer may have been picked for the plate in front since.
        Some(plate) if plate != scene.active_plate() => (plate, &spot.build),
        _ => (scene.active_plate(), &window.doc.plate),
    };
    project.stand_on([build.x_mm, build.y_mm]);
    let front = scene.active_plate();
    let picked = scene.selection().to_vec();
    let taken = scene.on_plate(plate).next().is_some();

    let plates = plates_for(&project.manifest, scene, plate);
    let supports = &mut window.tools.supports;
    let ids = inserted::insert_on(project, scene, supports, |from| plates[&from]);
    let joined: Vec<ObjectId> = (scene.on_plate(plate))
        .map(|object| object.id)
        .filter(|id| ids.contains(id))
        .collect();
    scene.show_plate(front);
    let placed = match taken {
        true => make_room_for(scene, (plate, build), &joined).map(|_| ()),
        false => Ok(()),
    };
    if plate == front {
        scene.select_many(&joined);
        frame_view(scene, &window.doc.plate, &mut window.view.camera);
    } else {
        scene.select_many(&picked);
    }
    let path = file.path().display().to_string();
    window.machine.status = Status::Info(tr!("status-opened", path = path));
    remember(window, file.path(), preview);
    placed
}

/// Where the models of each plate of `manifest` go: of the first with any to `plate`, of every
/// other to a new one like it, under its own name where that is free.
fn plates_for(manifest: &Manifest, scene: &mut Scene, plate: u32) -> BTreeMap<u32, u32> {
    let mut plates: BTreeMap<u32, u32> = (manifest.objects.iter())
        .map(|object| (object.plate, plate))
        .collect();
    scene.show_plate(plate);
    for (from, to) in plates.iter_mut().skip(1) {
        *to = scene.add_plate();
        let named = manifest.plates.get(*from as usize);
        if let Some(entry) = named.filter(|entry| !scene.has_plate_named(&entry.name)) {
            scene.rename_plate(*to, entry.name.clone());
        }
    }
    plates
}

#[cfg(test)]
mod tests;
