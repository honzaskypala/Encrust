//! A Lychee Slicer scene taken as a project (ADR 0538); what is read, and in what space, is in
//! `docs/formats/lychee.md`.

mod blockers;
mod bodies;
mod cuts;
mod drains;
mod groups;
mod trees;

use std::io::{Read, Seek};
use std::sync::Arc;

use core_geometry::{Mesh, Quat, Region, Scalar, Transform, Vec3, placed_aabb};
use core_volume::Shell;
use printer_profiles::ranges::support::RAFT_THICKNESS;
use printer_profiles::{Raft, RaftShape, RaftStyle};
use rayon::prelude::*;
use scene_lychee::{Model, Plate, Scene};

use self::blockers::blockers;
use self::bodies::{Body, bodies, infill, key, places, shells};
use self::cuts::cut;
use self::drains::drains;
use self::groups::Groups;
use self::trees::{Stood, stand};
use super::plates::lift_over_raft;
use super::{
    Beside, BuiltCavity, HollowState, Manifest, ModelMeshes, ObjectHollowState, ObjectId,
    ObjectState, ObjectSupportState, PlateEntry, Project, ProjectError, assign_ids,
};

/// Reads the scene in `source`: its models, cavities, holes and supports where they stood, a model
/// it only names the file of from `beside` it. Lychee's braces are left out for Encrust's own.
pub(super) fn read<R: Read + Seek>(source: R, beside: Beside<'_>) -> Result<Project, ProjectError> {
    let mut scene = Scene::open(source)?;
    let models = scene.models().to_vec();
    let plates = scene.plates().to_vec();
    let bodies = bodies(&mut scene, &models, beside)?;
    let printed = models.iter().filter(|model| !model.is_hole);
    let groups = Groups::of(printed.flat_map(|model| &model.supports));
    let whole: Vec<&Body> = (models.iter()).map(|model| &bodies[&key(model)]).collect();
    let (mut objects, meshes) = stood(&models, &plates, &whole, &groups)?;
    assign_ids(&mut objects);

    let mut manifest = Manifest::new(None, None);
    manifest.plates = (1..=plates.len().max(1))
        .map(|number| PlateEntry::on(format!("Plate {number}"), None, None))
        .collect();
    manifest.supports.groups = groups.table();
    manifest.supports.raft = objects.first().and_then(|object| object.own_raft);
    // The holes came without plugs, and laying some would put models on the plate.
    manifest.drain.plugs = false;
    manifest.objects = objects;
    Ok(Project {
        manifest,
        models: meshes,
        preview: scene.preview(),
        from_middle: true,
    })
}

/// The names the scene in `source` has the files of its models looked for under.
pub(super) fn files<R: Read + Seek>(source: R) -> Result<Vec<String>, ProjectError> {
    let scene = Scene::open(source)?;
    Ok((scene.models().iter())
        .filter(|model| !scene.keeps(model))
        .flat_map(|model| places(model).map(str::to_owned))
        .collect())
}

/// `models` as they stand on `plates`, each made of its one of `whole`; one that is a hole is
/// taken out of the rest and stands nowhere.
fn stood(
    models: &[Model],
    plates: &[Plate],
    whole: &[&Body],
    groups: &Groups,
) -> Result<(Vec<ObjectState>, Vec<ModelMeshes>), ProjectError> {
    let transforms: Vec<Transform> = (models.par_iter().zip(whole))
        .map(|(model, body)| placement(model, plates.get(model.plate), &body.source))
        .collect();
    let cut = cut(models, &transforms, whole)?;
    let bodies: Vec<&Body> = (cut.iter().zip(whole))
        .map(|(cut, whole)| cut.as_ref().unwrap_or(whole))
        .collect();
    let shells = shells(models, &transforms, &bodies)?;
    Ok((models.par_iter().zip(transforms))
        .zip(bodies.into_par_iter().zip(shells))
        .filter(|((model, _), (body, _))| body.prints(model))
        .map(|((model, transform), body)| object(model, transform, body, groups))
        .unzip())
}

fn object(
    model: &Model,
    transform: Transform,
    (body, shell): (&Body, Option<Shell>),
    groups: &Groups,
) -> (ObjectState, ModelMeshes) {
    let raft = raft(&model.raft);
    let Stood {
        trees,
        points,
        left_out,
    } = stand(model, transform, raft, groups);
    tracing::info!(
        model = model.name,
        supports = trees.len(),
        grown_again = points.len(),
        braces_left_out = left_out,
        "read from a Lychee scene"
    );

    // Without a lift of its own a model turned or sized later would be stood on the plate.
    let height_mm = placed_aabb(&body.source, transform).map_or(0.0, |bounds| bounds.mins.z);
    let mut supports = ObjectSupportState {
        points,
        frozen: trees,
        ..ObjectSupportState::default()
    };
    let lift_mm = lift_over_raft(height_mm, &raft, &mut supports);
    let state = ObjectState {
        id: ObjectId::UNSET,
        name: model.name.clone(),
        roles: Vec::new(),
        plate: model.plate as u32,
        transform,
        visible: model.visible,
        summary: body.summary.clone(),
        supports,
        hollow: ObjectHollowState {
            blockers: blockers(model, transform),
            drains: drains(&model.holes, &body.source, transform),
            built: shell.as_ref().map(BuiltCavity::of),
            ..ObjectHollowState::default()
        },
        // Hollowing it again has to ask for the wall it came with.
        own_hollow: shell.as_ref().map(|_| {
            let infill = infill(&model.hollowing);
            HollowState {
                thickness_mm: model.hollowing.wall_mm,
                infill_on: infill.is_some(),
                infill: infill.unwrap_or_default(),
                ..HollowState::default()
            }
        }),
        own_drain: None,
        own_supports: Vec::new(),
        own_raft: Some(raft),
        plug_of: None,
        plugs_laid: None,
        relief_painted: Region::default(),
        shown_painted: Region::default(),
        lift_mm,
    };
    let meshes = ModelMeshes {
        source: Arc::clone(&body.source),
        shell: shell.map(|shell| shell.mesh),
        drilled: None,
    };
    (state, meshes)
}

/// The rotation a scene stores as degrees about x, then y, then z.
fn rotation_of(degrees: Vec3) -> Quat {
    let turn = degrees.map(Scalar::to_radians);
    Quat::from_rotation_z(turn.z) * Quat::from_rotation_y(turn.y) * Quat::from_rotation_x(turn.x)
}

/// Where `model` stands about the middle of its plate.
fn placement(model: &Model, plate: Option<&Plate>, mesh: &Mesh) -> Transform {
    let rotation = rotation_of(model.rotation_deg);
    let turned = Transform::from_scale_rotation_translation(model.scale, rotation, Vec3::ZERO);
    let lowest = placed_aabb(mesh, turned).map_or(0.0, |bounds| bounds.mins.z);
    let middle = plate.map_or(Vec3::ZERO, |plate| plate.middle);
    let at = model.position - middle.with_z(0.0);
    Transform {
        translation: at - Vec3::Z * lowest,
        ..turned
    }
}

/// Lychee's rafts are slabs under the whole model, told apart by their outline; its "Line triangle"
/// alone is a net of strips between the feet, as any it may get is taken.
fn raft(raft: &scene_lychee::Raft) -> Raft {
    let default = Raft::default();
    let (style, shape) = match raft.style.as_str() {
        "vectoriel" | "vectorielWall" | "pixelate" | "pixelateRound" | "cylinder" => {
            (RaftStyle::Skates, RaftShape::Hull)
        }
        "cube" | "rectangle" => (RaftStyle::Skates, RaftShape::Rectangle),
        "grid" => (RaftStyle::Grid, RaftShape::Rectangle),
        _ => (RaftStyle::Connected, default.shape),
    };
    Raft {
        enabled: raft.enabled,
        style,
        shape,
        thickness_mm: if raft.thickness_mm > 0.0 {
            raft.thickness_mm
                .clamp(*RAFT_THICKNESS.start(), *RAFT_THICKNESS.end())
        } else {
            default.thickness_mm
        },
        ..default
    }
}

#[cfg(test)]
mod tests;
