//! A Chitubox project taken as one of Encrust's (ADR 0539); what is read, and in what space, is
//! in `docs/formats/chitubox.md`.

mod feet;
mod frame;
mod groups;
mod props;
mod trees;

use std::io::{Read, Seek};
use std::sync::Arc;

use core_geometry::{
    DEFAULT_WELD_TOLERANCE, Mesh, Region, Scalar, Transform, diagnose, placed_aabb, settle, weld,
};
use printer_profiles::ranges::support::RAFT_THICKNESS;
use printer_profiles::{Raft, RaftStyle};
use rayon::prelude::*;
use scene_chitubox::{Model, PartKind, RaftKind, Supports};

use self::groups::Groups;
use self::trees::Standing;
use super::plates::lift_over_raft;
use super::{
    Manifest, ModelMeshes, ObjectHollowState, ObjectId, ObjectState, ObjectSupportState,
    PlateEntry, Project, ProjectError, Summary, assign_ids,
};

/// Reads the project in `source`: its models and supports as they stood, about the middle of a
/// plate it does not say the size of. Chitubox's braces are left out for Encrust's own.
pub(super) fn read<R: Read + Seek>(source: R) -> Result<Project, ProjectError> {
    let models = scene_chitubox::read(source)?;
    let bodies: Vec<Body> = (models.into_par_iter()).map(Body::of).collect();
    let groups = Groups::of(bodies.iter().map(|body| &body.standing));
    let (mut objects, meshes): (Vec<_>, Vec<_>) =
        (bodies.into_iter()).map(|body| body.stood(&groups)).unzip();
    assign_ids(&mut objects);

    let mut manifest = Manifest::new(None, None);
    manifest.plates = vec![PlateEntry::on("Plate 1".to_owned(), None, None)];
    manifest.supports.groups = groups.table();
    manifest.supports.raft = objects.first().and_then(|object| object.own_raft);
    manifest.objects = objects;
    Ok(Project {
        manifest,
        models: meshes,
        preview: None,
        from_middle: true,
    })
}

/// A model readied as an imported one is, with its supports.
struct Body {
    name: String,
    source: Arc<Mesh>,
    summary: Summary,
    transform: Transform,
    /// How high the model stands over the plate, mm.
    height_mm: Scalar,
    raft: Raft,
    standing: Standing,
}

impl Body {
    fn of(model: Model) -> Self {
        if model.supports.unknown > 0 {
            tracing::warn!(
                model = model.name,
                bodies = model.supports.unknown,
                "bodies of supports of a kind Encrust does not know are left out"
            );
        }
        let mut welded = weld(&model.mesh, DEFAULT_WELD_TOLERANCE);
        let settled = settle(&mut welded.mesh, false);
        let summary = Summary {
            vertices_merged: welded.vertices_merged,
            faces_removed: welded.faces_removed() + settled.doubled.len(),
            seams_stitched: settled.stitched.edges_split,
            orientation: settled.orientation,
            diagnostics: diagnose(&welded.mesh),
        };
        // The plate, in the model's own space.
        let lowest = placed_aabb(&welded.mesh, Transform::default());
        let plate_z = lowest.map_or(0.0, |bounds| bounds.mins.z) - model.lift_mm;
        let raft = raft(&model.supports);
        Self {
            standing: Standing::of(&model.supports, &welded.mesh, plate_z, raft),
            name: model.name,
            source: Arc::new(welded.mesh),
            summary,
            transform: Transform::from_translation(model.position.extend(-plate_z)),
            height_mm: model.lift_mm,
            raft,
        }
    }

    fn stood(self, groups: &Groups) -> (ObjectState, ModelMeshes) {
        let braces = self.standing.left_out_mm.len();
        let (trees, points) = self.standing.numbered(groups);
        tracing::info!(
            model = self.name,
            supports = trees.len(),
            grown_again = points.len(),
            braces_left_out = braces,
            "read from a Chitubox project"
        );
        let mut supports = ObjectSupportState {
            points,
            frozen: trees,
            ..ObjectSupportState::default()
        };
        // Without a lift of its own a model turned or sized later would be stood on the plate.
        let lift_mm = lift_over_raft(self.height_mm, &self.raft, &mut supports);
        let state = ObjectState {
            id: ObjectId::UNSET,
            name: self.name,
            roles: Vec::new(),
            plate: 0,
            transform: self.transform,
            visible: true,
            summary: self.summary,
            supports,
            hollow: ObjectHollowState::default(),
            own_hollow: None,
            own_drain: None,
            own_supports: Vec::new(),
            own_raft: Some(self.raft),
            plug_of: None,
            plugs_laid: None,
            relief_painted: Region::default(),
            shown_painted: Region::default(),
            lift_mm,
        };
        let meshes = ModelMeshes {
            source: self.source,
            shell: None,
            drilled: None,
        };
        (state, meshes)
    }
}

/// A slab is `Skates`, the solid one of ours, and so is a raft nothing more is known of.
fn raft(supports: &Supports) -> Raft {
    let default = Raft::default();
    Raft {
        enabled: supports.raft.is_some()
            || (supports.parts.iter()).any(|part| part.kind == PartKind::Raft),
        style: match supports.raft.map(|raft| raft.kind) {
            Some(RaftKind::Grid) => RaftStyle::Grid,
            Some(RaftKind::Strips) => RaftStyle::Connected,
            Some(RaftKind::Slab) | None => RaftStyle::Skates,
        },
        thickness_mm: (supports.raft)
            .map_or(default.thickness_mm, |raft| raft.thickness_mm)
            .clamp(*RAFT_THICKNESS.start(), *RAFT_THICKNESS.end()),
        ..default
    }
}

#[cfg(test)]
mod tests;
