use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::f32::consts::FRAC_PI_4;
use std::io::{Cursor, Read, Seek};
use std::iter;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::Arc;

use core_geometry::{
    Bvh, DEFAULT_WELD_TOLERANCE, Mat3, MendMethod, MendSettings, Mesh, Transform, Vec3, diagnose,
    mend, placed_aabb, settle, signed_volume, weld,
};
use core_mesh_io::{ModelFile, loader_for_extension};
use core_volume::{
    Boolean, Cancel, HollowSettings, Hollowed, InfillPattern, InfillSettings, Shell, VolumeError,
    combine, hollow_at_scale, walled_by,
};
use rayon::prelude::*;
use scene_lychee::{End, Hollowing, Lattice, Model, Scene};

use super::super::{Beside, ProjectError, Summary};
use super::blockers::blockers;

/// One mesh of a scene ready to stand, which every copy of its model shares.
pub(super) struct Body {
    pub source: Arc<Mesh>,
    pub summary: Summary,
    /// The cavity as Lychee built it, wound inwards, where the scene keeps one.
    cavity: Option<Mesh>,
}

/// What tells the bodies of a scene apart: the name of the mesh, and what a scene without meshes
/// says of the model it is read into, its size and whether it is mended.
pub(super) type Key<'a> = (&'a str, Option<[u32; 3]>, bool);

pub(super) fn key(model: &Model) -> Key<'_> {
    let size = model.size.map(|size| size.to_array().map(f32::to_bits));
    (model.mesh.as_str(), size, model.mended)
}

/// The bodies of `models`, one the scene only names a file of taken from `beside` it.
pub(super) fn bodies<'a, R: Read + Seek>(
    scene: &mut Scene<R>,
    models: &'a [Model],
    beside: Beside<'_>,
) -> Result<HashMap<Key<'a>, Body>, ProjectError> {
    let mut found = HashMap::new();
    for model in models {
        if let Entry::Vacant(place) = found.entry(key(model)) {
            let kept = scene.mesh(model)?;
            // Lychee mends a file as it opens it, and keeps the mesh it mended.
            let mended = kept.is_none() && model.mended;
            let copies: Vec<&Model> = (models.iter())
                .filter(|other| key(other) == key(model))
                .collect();
            let mesh = kept.map_or_else(|| from_file(&copies, beside), Ok)?;
            place.insert((mesh, mended, scene.cavity(model)?));
        }
    }
    Ok((found.into_par_iter())
        .map(|(name, (mesh, mended, cavity))| (name, Body::of(&mesh, mended, cavity)))
        .collect())
}

/// How far the size of a file may be off what the scene says and be the same model, mm as printed.
const SAME_SIZE_MM: f32 = 0.05;

/// The cells an infill may have, mm, as `core_edit::ranges` takes them by hand: the struts in a
/// cavity grow by the cube of what one goes under, and with one far over it cutting never ends.
const CELL_MM: RangeInclusive<f32> = 2.0..=40.0;

/// How near its model a contact is to be held by it, mm as printed.
const HELD_MM: f32 = 0.2;

/// One contact in how many may miss a file as long as the scene says, where it may stand in the
/// cavity, and one of another length, which was written again since.
const STRAYS_IN_THE_SAME: usize = 5;
const STRAYS_IN_ANOTHER: usize = 50;

/// Where the file of `model` is looked for in turn: where the scene says it lay, then beside it.
pub(super) fn places(model: &Model) -> impl Iterator<Item = &str> {
    let name = model.file.as_deref();
    let said = model.relative.as_deref().filter(|_| name.is_some());
    said.into_iter().chain(name.filter(|_| said != name))
}

/// The own file of the model all `copies` are of, the first of its [`places`] to hold it: another
/// model is passed over.
pub(super) fn from_file(copies: &[&Model], beside: Beside<'_>) -> Result<Mesh, ProjectError> {
    let model = copies[0];
    let name = (model.file.as_deref()).ok_or_else(|| ProjectError::ModelNotKept {
        model: model.name.clone(),
    })?;
    let file = model.relative.as_deref().unwrap_or(name);
    let mut refused = ProjectError::ModelNotFound {
        model: model.name.clone(),
        file: file.to_owned(),
    };
    for place in places(model) {
        let Some(bytes) = beside(place) else {
            continue;
        };
        match fitting(copies, file, bytes) {
            Ok(mesh) => return Ok(mesh),
            Err(error) => refused = error,
        }
    }
    Err(refused)
}

/// The mesh in `bytes` of `file`, centred on its bounding box as a scene counts from there, if it
/// is the model the scene was made with.
fn fitting(copies: &[&Model], file: &str, bytes: Vec<u8>) -> Result<Mesh, ProjectError> {
    let model = copies[0];
    let as_long = (model.file_bytes).map(|said| said == bytes.len() as u64);
    let path = Path::new(file);
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    let loaded = loader_for_extension(&extension)?.read(ModelFile {
        path,
        source: &mut Cursor::new(bytes),
        beside: &|_| None,
    })?;
    let mut mesh = loaded.mesh;
    let bounds = placed_aabb(&mesh, Transform::default());
    let bounds = bounds.filter(|bounds| {
        let off = (model.size).map_or(Vec3::ZERO, |size| bounds.maxs - bounds.mins - size);
        (copies.iter()).all(|copy| (off * copy.scale).length() < SAME_SIZE_MM)
    });
    let other = || ProjectError::OtherModel {
        model: model.name.clone(),
        file: file.to_owned(),
    };
    let bounds = bounds.ok_or_else(other)?;
    let middle = (bounds.mins + bounds.maxs) / 2.0;
    for vertex in &mut mesh.vertices {
        *vertex -= middle;
    }
    if !is_the_model(&mesh, copies, as_long) {
        return Err(other());
    }
    Ok(mesh)
}

/// Whether `mesh`, as large as the model of `copies`, is that model: all but a few contacts lie on
/// it, or where there are none to go by, its file is `as_long` as the scene says.
fn is_the_model(mesh: &Mesh, copies: &[&Model], as_long: Option<bool>) -> bool {
    let bvh = Bvh::build(mesh);
    let contacts: Vec<bool> = (copies.iter())
        .flat_map(|copy| {
            copy.supports
                .iter()
                .map(move |support| (support, copy.scale))
        })
        .filter_map(|(support, scale)| match (support.upper, support.lower) {
            (End::Model { at, .. }, End::Plate { .. }) => Some((at, scale)),
            // A prop may stand in the cavity, and a brace left without its host end in the air.
            _ => None,
        })
        .map(|(at, scale)| {
            bvh.closest(at)
                .is_some_and(|hit| ((hit.point - at) * scale).length() <= HELD_MM)
        })
        .collect();
    if contacts.is_empty() {
        return as_long.unwrap_or(true);
    }
    let strays = contacts.iter().filter(|held| !**held).count();
    let one_in = match as_long {
        Some(true) => STRAYS_IN_THE_SAME,
        _ => STRAYS_IN_ANOTHER,
    };
    strays * one_in <= contacts.len()
}

impl Body {
    /// This with `taken` out of it, all in its own space: with no faces where that is all of it.
    pub(super) fn without(&self, taken: Vec<Mesh>) -> Result<Self, VolumeError> {
        let models: Vec<Mesh> = iter::once(Mesh::clone(&self.source)).chain(taken).collect();
        let mesh = match combine(&models, Boolean::Difference, Cancel::never()) {
            Ok(cut) => {
                if let Some(voxel_mm) = cut.voxel_mm {
                    tracing::warn!(
                        voxel_mm,
                        "a hole was cut on a lattice: the model is no solid"
                    );
                }
                cut.mesh
            }
            Err(VolumeError::NothingLeft) => Mesh::default(),
            Err(error) => return Err(error),
        };
        Ok(Self {
            summary: Summary {
                diagnostics: diagnose(&mesh),
                ..self.summary.clone()
            },
            source: Arc::new(mesh),
            cavity: self.cavity.clone(),
        })
    }

    /// Whether anything of `model`, which this is of, stands on the plate.
    pub(super) fn prints(&self, model: &Model) -> bool {
        !model.is_hole && !self.source.faces.is_empty()
    }

    #[cfg(test)]
    pub(super) fn sound(mesh: &Mesh) -> Self {
        Self::of(mesh, false, None)
    }

    /// `mesh` readied as an imported model is, its holes closed too where it is to be `mended`.
    fn of(mesh: &Mesh, mended: bool, cavity: Option<Mesh>) -> Self {
        let mut welded = weld(mesh, DEFAULT_WELD_TOLERANCE);
        let settled = settle(&mut welded.mesh, false);
        if mended {
            mend(
                &mut welded.mesh,
                MendMethod::Repair,
                MendSettings::default(),
            );
        }
        let summary = Summary {
            vertices_merged: welded.vertices_merged,
            faces_removed: welded.faces_removed() + settled.doubled.len(),
            seams_stitched: settled.stitched.edges_split,
            orientation: settled.orientation,
            diagnostics: diagnose(&welded.mesh),
        };
        Self {
            source: Arc::new(welded.mesh),
            summary,
            cavity: cavity.map(|cavity| wound_inwards(&cavity)),
        }
    }

    /// The shell of `model` standing at `transform`: with the cavity Lychee built, or with one
    /// hollowed to the wall the scene asks for. `None` where that wall leaves no room.
    fn shell(&self, model: &Model, transform: Transform) -> Result<Option<Shell>, ProjectError> {
        let wall_mm = model.hollowing.wall_mm;
        let settings = HollowSettings {
            thickness_mm: wall_mm,
            infill: infill(&model.hollowing),
            blockers: walled_by(&blockers(model, transform), wall_mm).collect(),
            ..HollowSettings::default()
        };
        let shape = transform.unturned();
        let hollowed = if let Some(cavity) = &self.cavity {
            self.with_cavity(cavity, &settings, shape)
        } else {
            let bvh = Bvh::build(&self.source);
            hollow_at_scale(&self.source, &bvh, &settings, shape, Cancel::never()).map_err(
                |source| ProjectError::NotHollowed {
                    model: model.name.clone(),
                    source,
                },
            )?
        };
        Ok((!hollowed.cavity.is_empty()).then(|| hollowed.into_shell(shape, settings)))
    }

    fn with_cavity(&self, cavity: &Mesh, settings: &HollowSettings, shape: Mat3) -> Hollowed {
        let mut mesh = Mesh::clone(&self.source);
        mesh.append(cavity);
        let volume_scale = shape.determinant().abs();
        let area_mm2 = self.source.surface_area() * volume_scale.powf(2.0 / 3.0);
        Hollowed {
            cavity: self.source.faces.len()..mesh.faces.len(),
            mesh,
            cavity_mm3: signed_volume(cavity).abs() * volume_scale,
            voxel_mm: settings.voxel_mm(area_mm2),
            coarsened: false,
        }
    }
}

fn wound_inwards(cavity: &Mesh) -> Mesh {
    let mut cavity = weld(cavity, DEFAULT_WELD_TOLERANCE).mesh;
    if signed_volume(&cavity) > 0.0 {
        for face in &mut cavity.faces {
            face.swap(1, 2);
        }
    }
    cavity
}

/// What Lychee leaves in the cavity, which Encrust has as its scaffold: Lychee's struts are round,
/// so ours are as strong at the side of a square of their section.
pub(super) fn infill(hollowing: &Hollowing) -> Option<InfillSettings> {
    let Lattice { strut_mm, cell_mm } = hollowing.lattice()?;
    let cell_mm = cell_mm.min(*CELL_MM.end());
    let across = strut_mm * FRAC_PI_4.sqrt() / cell_mm;
    (across > 0.0 && across < 1.0).then(|| InfillSettings {
        pattern: InfillPattern::Scaffold,
        cell_mm: cell_mm.max(*CELL_MM.start()),
        density: 3.0 * across.powi(2) - 2.0 * across.powi(3),
    })
}

/// The shell of each of `models` where it stands, made of its one of `bodies` and built once for
/// all copies of one size kept solid in the same places.
pub(super) fn shells(
    models: &[Model],
    transforms: &[Transform],
    bodies: &[&Body],
) -> Result<Vec<Option<Shell>>, ProjectError> {
    let mut built: HashMap<(*const Mesh, Vec<u32>), Option<Shell>> = HashMap::new();
    (models.iter().zip(transforms).zip(bodies))
        .map(|((model, transform), body)| {
            if !model.hollowing.enabled || !body.prints(model) {
                return Ok(None);
            }
            let lattice = model.hollowing.lattice();
            let kept = (model.blockers.iter())
                .flat_map(|blocker| blocker.matrix.to_cols_array().into_iter())
                .chain(
                    model
                        .blockers
                        .iter()
                        .map(|blocker| f32::from(blocker.shape as u8)),
                );
            let asked = (model.scale.to_array().into_iter())
                .chain([model.hollowing.wall_mm])
                .chain(lattice.map_or([0.0; 2], |it| [it.strut_mm, it.cell_mm]))
                .chain(kept)
                .map(f32::to_bits)
                .collect();
            match built.entry((Arc::as_ptr(&body.source), asked)) {
                Entry::Occupied(shell) => Ok(shell.get().clone()),
                Entry::Vacant(place) => Ok(place.insert(body.shell(model, *transform)?).clone()),
            }
        })
        .collect()
}
