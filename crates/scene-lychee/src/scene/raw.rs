//! The scene as it is stored, as far as it is read.

use std::collections::{BTreeMap, HashMap};

use core_geometry::{Mat4, Scalar, Vec3};
use serde::Deserialize;

use super::number::{Number, is_within_reach};
use super::{
    Blocker, BlockerShape, Contents, End, Hole, Hollowing, Model, Plate, Raft, Support, in_order,
};
use crate::{LycheeError, Primitive};

#[derive(Deserialize)]
pub(super) struct Scene {
    objects: Collection<Object>,
    #[serde(default)]
    supports: Collection<RawSupport>,
    #[serde(default)]
    holes: Collection<RawHole>,
    #[serde(default)]
    plates: Collection<RawPlate>,
    #[serde(default, rename = "hollowBlockers")]
    blockers: Collection<RawBlocker>,
}

#[derive(Deserialize)]
struct Collection<T> {
    present: Present<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Present<T> {
    by_id: BTreeMap<String, T>,
}

impl<T> Default for Collection<T> {
    fn default() -> Self {
        let by_id = BTreeMap::new();
        Self {
            present: Present { by_id },
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct Xyz<N = Number> {
    x: N,
    y: N,
    z: N,
}

/// Where a hole or an end of a support is, which Lychee itself leaves some without.
type Place = Xyz<Scalar>;

impl Place {
    /// The point it is, where it is one.
    fn known(self) -> Option<Vec3> {
        let at = [self.x, self.y, self.z];
        (at.into_iter().all(is_within_reach)).then(|| Vec3::from(at))
    }
}

impl From<Xyz> for Vec3 {
    fn from(at: Xyz) -> Self {
        Self::new(at.x.into(), at.y.into(), at.z.into())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Object {
    name: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    properties: Properties,
    plate_id: Option<String>,
    #[serde(default = "yes")]
    visible: bool,
    position: Xyz,
    rotation: Xyz,
    scale: Xyz,
    hollowing: Option<Hollowing>,
    foundation: Option<Raft>,
    dimension: Option<Xyz>,
    repair: Option<Repair>,
    restrictions: Option<Restrictions>,
    library: Option<Library>,
    #[serde(default)]
    is_hole: bool,
}

fn yes() -> bool {
    true
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Properties {
    hash: String,
    /// The model's file as the machine that saved the scene named it, with its own separators.
    absolute: Option<String>,
    relative: Option<String>,
    /// The same, and all there is of a model that comes with Lychee, as a calibration cube.
    file: Option<String>,
    /// How long that file was, in millions of bytes.
    size: Option<f64>,
    diameter: Option<Number>,
    diameter_bottom: Option<Number>,
    diameter_top: Option<Number>,
    height: Option<Number>,
    tube: Option<Number>,
    width_segments: Option<Scalar>,
    height_segments: Option<Scalar>,
    radial_segments: Option<Scalar>,
    tubular_segments: Option<Scalar>,
}

impl Properties {
    fn file(&self) -> Option<String> {
        let paths = [&self.absolute, &self.relative, &self.file];
        let path = paths.into_iter().find_map(Option::as_ref)?;
        let name = path.rsplit(['/', '\\']).next()?;
        (!name.is_empty()).then(|| name.to_owned())
    }

    /// Lychee gives a whole path here where the model lay on another drive: that is none. Elsewhere
    /// a `:` is one of the name, as macOS keeps a `/` typed in Finder.
    fn way(&self) -> Option<String> {
        let way = self.relative.as_ref()?.replace('\\', "/");
        let is_drive = |part: &str| matches!(part.as_bytes(), [_, b':']);
        let is_way = (way.split('/')).all(|part| !part.is_empty() && !is_drive(part));
        is_way.then_some(way)
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Repair {
    fill_holes: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Restrictions {
    pro_slicing_only: bool,
    #[serde(rename = "no3dExportable")]
    no_3d_exportable: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Library {
    lib_geo_uuid: Option<String>,
}

impl Object {
    /// Whether it came from the vendor's library, whose terms keep its mesh in Lychee.
    fn is_protected(&self) -> bool {
        let restricted = (self.restrictions.as_ref())
            .is_some_and(|terms| terms.pro_slicing_only || terms.no_3d_exportable);
        let listed = (self.library.as_ref())
            .and_then(|library| library.lib_geo_uuid.as_ref())
            .is_some_and(|id| !id.is_empty());
        restricted || listed
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSupport {
    object_id_tip: Option<String>,
    object_id_base: Option<String>,
    parent_tip_id: Option<String>,
    parent_base_id: Option<String>,
    is_base_tip: bool,
    mini: Option<bool>,
    tip: Place,
    base: Place,
    tip_normal: Option<Place>,
    base_normal: Option<Place>,
    settings: Settings,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    tip: Head,
    base_tip: Option<Head>,
    base: Foot,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Head {
    point_diameter: Number,
    diameter: Number,
    length: Number,
    #[serde(default)]
    penetration: Number,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Foot {
    diameter: Number,
    length: Number,
    #[serde(default)]
    join_length: Number,
    #[serde(default)]
    join_diameter: Number,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawHole {
    object_id: Option<String>,
    tip: Place,
    tip_normal: Place,
    tip_rotation: Option<Place>,
    settings: HoleSize,
}

#[derive(Deserialize)]
struct HoleSize {
    #[serde(rename = "type")]
    shape: Option<String>,
    diameter: Number,
    depth: Number,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBlocker {
    object_id: Option<String>,
    #[serde(rename = "type")]
    shape: BlockerShape,
    /// Column by column.
    stl_matrix: [Number; 16],
}

#[derive(Deserialize)]
struct RawPlate {
    position: Xyz,
}

impl Scene {
    pub(super) fn contents(self) -> Result<Contents, LycheeError> {
        let objects = in_order(self.objects.present.by_id);
        if let Some((_, object)) = objects.iter().find(|(_, object)| object.is_protected()) {
            return Err(LycheeError::Protected {
                model: object.name.clone(),
            });
        }

        let mut supports: HashMap<String, Vec<(String, RawSupport)>> = HashMap::new();
        for (id, support) in in_order(self.supports.present.by_id) {
            if let Some(object) = &support.object_id_tip {
                supports
                    .entry(object.clone())
                    .or_default()
                    .push((id, support));
            }
        }
        let mut holes: HashMap<String, Vec<Hole>> = HashMap::new();
        for (_, hole) in in_order(self.holes.present.by_id) {
            if let Some(object) = &hole.object_id {
                holes.entry(object.clone()).or_default().extend(hole.read());
            }
        }

        let mut blockers: HashMap<String, Vec<Blocker>> = HashMap::new();
        for (_, blocker) in in_order(self.blockers.present.by_id) {
            if let Some(object) = &blocker.object_id {
                (blockers.entry(object.clone()).or_default()).push(Blocker {
                    shape: blocker.shape,
                    matrix: Mat4::from_cols_array(&blocker.stl_matrix.map(Scalar::from)),
                });
            }
        }

        let plates = in_order(self.plates.present.by_id);
        let models = (objects.into_iter())
            .map(|(id, object)| {
                let plate = (plates.iter())
                    .position(|(plate, _)| Some(plate) == object.plate_id.as_ref())
                    .unwrap_or(0);
                let supports = supports.remove(&id).unwrap_or_default();
                let holes = holes.remove(&id).unwrap_or_default();
                Model {
                    blockers: blockers.remove(&id).unwrap_or_default(),
                    ..object.model(plate, holes, linked(&supports))
                }
            })
            .collect();
        let plates: Vec<Plate> = plates.into_iter().map(|(_, plate)| plate.read()).collect();
        Ok(Contents { models, plates })
    }
}

/// Into how many flats a round is cut, kept to what a mesh can be made of.
fn flats(count: Option<Scalar>) -> Option<usize> {
    Some((count? as usize).clamp(3, 256))
}

impl Object {
    fn primitive(&self) -> Option<Primitive> {
        let made = &self.properties;
        Some(match self.kind.as_deref()? {
            "cube" => Primitive::Box {
                size: self.dimension?.into(),
            },
            "cylinder" => Primitive::Cylinder {
                bottom_mm: made.diameter_bottom?.into(),
                top_mm: made.diameter_top?.into(),
                height_mm: made.height?.into(),
                sides: flats(made.radial_segments)?,
            },
            "cone" => Primitive::Cylinder {
                bottom_mm: made.diameter?.into(),
                top_mm: 0.0,
                height_mm: made.height?.into(),
                sides: flats(made.width_segments)?,
            },
            "sphere" => Primitive::Ball {
                across_mm: made.diameter?.into(),
                bands: flats(made.height_segments)?,
                sides: flats(made.width_segments)?,
            },
            "torus" => Primitive::Torus {
                ring_mm: made.diameter?.into(),
                tube_mm: made.tube?.into(),
                steps: flats(made.tubular_segments)?,
                sides: flats(made.radial_segments)?,
            },
            "icosahedron" => Primitive::Icosahedron {
                across_mm: made.diameter?.into(),
            },
            _ => return None,
        })
    }

    fn model(self, plate: usize, holes: Vec<Hole>, supports: Vec<Support>) -> Model {
        let primitive = self.primitive();
        Model {
            name: self.name,
            file: self.properties.file(),
            relative: self.properties.way(),
            size: self.dimension.map(Vec3::from),
            file_bytes: (self.properties.size).map(|millions| (millions * 1e6).round() as u64),
            primitive,
            is_hole: self.is_hole,
            mended: self.repair.unwrap_or_default().fill_holes,
            mesh: self.properties.hash,
            plate,
            visible: self.visible,
            position: self.position.into(),
            rotation_deg: self.rotation.into(),
            scale: self.scale.into(),
            hollowing: self.hollowing.unwrap_or_default(),
            blockers: Vec::new(),
            raft: self.foundation.unwrap_or_default(),
            holes,
            supports,
        }
    }
}

impl RawHole {
    /// The hole, where it is known where and which way it goes.
    fn read(&self) -> Option<Hole> {
        let rotation_deg = match self.tip_rotation {
            Some(turn) => Some(turn.known()?),
            None => None,
        };
        Some(Hole {
            at: self.tip.known()?,
            normal: self.tip_normal.known()?,
            rotation_deg,
            diameter_mm: self.settings.diameter.into(),
            depth_mm: self.settings.depth.into(),
            square: self.settings.shape.as_deref() == Some("cube"),
        })
    }
}

impl RawPlate {
    fn read(&self) -> Plate {
        Plate {
            middle: self.position.into(),
        }
    }
}

/// One model's supports with their parents found among them.
fn linked(supports: &[(String, RawSupport)]) -> Vec<Support> {
    let places: HashMap<&str, usize> = (supports.iter().enumerate())
        .map(|(place, (id, _))| (id.as_str(), place))
        .collect();
    (supports.iter())
        .map(|(_, support)| support.read(&places))
        .collect()
}

impl RawSupport {
    fn read(&self, places: &HashMap<&str, usize>) -> Support {
        let Settings {
            tip,
            base_tip,
            base,
        } = &self.settings;
        let on = |parent: Option<&String>, at: Place, normal: Option<Place>, head_mm: Scalar| {
            let Some(at) = at.known() else {
                return End::Lost;
            };
            let normal = normal.and_then(Place::known).unwrap_or(Vec3::ZERO);
            let Some(parent) = parent else {
                return End::Model {
                    at,
                    normal,
                    head_mm,
                };
            };
            (places.get(parent.as_str())).map_or(End::Lost, |&host| End::Support {
                host,
                at,
                normal,
                head_mm,
            })
        };
        let lower = if !self.is_base_tip {
            let column_mm = Scalar::from(base.length) + Scalar::from(base.join_length);
            (self.base.known()).map_or(End::Lost, |at| End::Plate { at, column_mm })
        } else if self.object_id_base == self.object_id_tip {
            let head_mm = base_tip.as_ref().map_or(0.0, |head| head.length.into());
            let parent = self.parent_base_id.as_ref();
            on(parent, self.base, self.base_normal, head_mm)
        } else {
            End::Lost
        };
        Support {
            upper: on(
                self.parent_tip_id.as_ref(),
                self.tip,
                self.tip_normal,
                tip.length.into(),
            ),
            lower,
            mini: self.mini.unwrap_or_default(),
            contact_diameter_mm: tip.point_diameter.into(),
            contact_depth_mm: tip.penetration.into(),
            head_mm: tip.length.into(),
            pillar_diameter_mm: tip.diameter.into(),
            column_diameter_mm: Scalar::max(base.join_diameter.into(), tip.diameter.into()),
            foot_diameter_mm: base.diameter.into(),
            foot_thickness_mm: base.length.into(),
        }
    }
}

#[cfg(test)]
mod tests;
