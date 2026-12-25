//! The scene as it is stored, as far as it is read.

use std::collections::{BTreeMap, HashMap};

use core_geometry::{Mat4, Scalar, Vec3};
use serde::Deserialize;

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
struct Xyz {
    x: Scalar,
    y: Scalar,
    z: Scalar,
}

impl From<Xyz> for Vec3 {
    fn from(at: Xyz) -> Self {
        Self::new(at.x, at.y, at.z)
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
    diameter: Option<Scalar>,
    diameter_bottom: Option<Scalar>,
    diameter_top: Option<Scalar>,
    height: Option<Scalar>,
    tube: Option<Scalar>,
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
    tip: Xyz,
    base: Xyz,
    tip_normal: Option<Xyz>,
    base_normal: Option<Xyz>,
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
    point_diameter: Scalar,
    diameter: Scalar,
    length: Scalar,
    #[serde(default)]
    penetration: Scalar,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Foot {
    diameter: Scalar,
    length: Scalar,
    #[serde(default)]
    join_length: Scalar,
    #[serde(default)]
    join_diameter: Scalar,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawHole {
    object_id: Option<String>,
    tip: Xyz,
    tip_normal: Xyz,
    tip_rotation: Option<Xyz>,
    settings: HoleSize,
}

#[derive(Deserialize)]
struct HoleSize {
    #[serde(rename = "type")]
    shape: Option<String>,
    diameter: Scalar,
    depth: Scalar,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBlocker {
    object_id: Option<String>,
    #[serde(rename = "type")]
    shape: BlockerShape,
    /// Column by column.
    stl_matrix: [Scalar; 16],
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
                holes.entry(object.clone()).or_default().push(hole.read());
            }
        }

        let mut blockers: HashMap<String, Vec<Blocker>> = HashMap::new();
        for (_, blocker) in in_order(self.blockers.present.by_id) {
            if let Some(object) = &blocker.object_id {
                (blockers.entry(object.clone()).or_default()).push(Blocker {
                    shape: blocker.shape,
                    matrix: Mat4::from_cols_array(&blocker.stl_matrix),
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
                bottom_mm: made.diameter_bottom?,
                top_mm: made.diameter_top?,
                height_mm: made.height?,
                sides: flats(made.radial_segments)?,
            },
            "cone" => Primitive::Cylinder {
                bottom_mm: made.diameter?,
                top_mm: 0.0,
                height_mm: made.height?,
                sides: flats(made.width_segments)?,
            },
            "sphere" => Primitive::Ball {
                across_mm: made.diameter?,
                bands: flats(made.height_segments)?,
                sides: flats(made.width_segments)?,
            },
            "torus" => Primitive::Torus {
                ring_mm: made.diameter?,
                tube_mm: made.tube?,
                steps: flats(made.tubular_segments)?,
                sides: flats(made.radial_segments)?,
            },
            "icosahedron" => Primitive::Icosahedron {
                across_mm: made.diameter?,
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
    fn read(&self) -> Hole {
        Hole {
            at: self.tip.into(),
            normal: self.tip_normal.into(),
            rotation_deg: self.tip_rotation.map(Vec3::from),
            diameter_mm: self.settings.diameter,
            depth_mm: self.settings.depth,
            square: self.settings.shape.as_deref() == Some("cube"),
        }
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
        let on = |parent: Option<&String>, at: Xyz, normal: Option<Xyz>, head_mm: Scalar| {
            let (at, normal) = (at.into(), normal.map_or(Vec3::ZERO, Vec3::from));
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
            End::Plate {
                at: self.base.into(),
                column_mm: base.length + base.join_length,
            }
        } else if self.object_id_base == self.object_id_tip {
            let head_mm = base_tip.as_ref().map_or(0.0, |head| head.length);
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
                tip.length,
            ),
            lower,
            mini: self.mini.unwrap_or_default(),
            contact_diameter_mm: tip.point_diameter,
            contact_depth_mm: tip.penetration,
            head_mm: tip.length,
            pillar_diameter_mm: tip.diameter,
            column_diameter_mm: base.join_diameter.max(tip.diameter),
            foot_diameter_mm: base.diameter,
            foot_thickness_mm: base.length,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A support on the plate whose body is "across" at the foot, or says nothing of that.
    fn support(across: Option<Scalar>) -> Support {
        let xyz = serde_json::json!({"x": 0.0, "y": 0.0, "z": 0.0});
        let head = serde_json::json!({"pointDiameter": 0.4, "diameter": 1.3, "length": 3.0});
        let mut base = serde_json::json!({"diameter": 9.0, "length": 0.5, "joinLength": 4.0});
        if let Some(across) = across {
            base["joinDiameter"] = across.into();
        }
        let support = serde_json::json!({
            "isBaseTip": false, "tip": xyz, "base": xyz, "settings": {"tip": head, "base": base},
        });
        let support: RawSupport = serde_json::from_value(support).expect("a whole support");
        support.read(&HashMap::new())
    }

    #[test]
    fn a_column_is_as_wide_as_its_base_says_and_never_under_its_pillar() {
        let across = |said| support(said).column_diameter_mm;
        assert_eq!([Some(2.5), Some(0.9), None].map(across), [2.5, 1.3, 1.3]);
    }

    /// An object of Lychee's "kind" with "properties", as a scene keeps it.
    fn object(kind: &str, properties: &serde_json::Value) -> Object {
        let xyz = serde_json::json!({"x": 8.0, "y": 8.0, "z": 8.0});
        let mut object = serde_json::json!({
            "name": kind, "type": kind, "properties": {"hash": kind}, "dimension": xyz,
            "position": xyz, "rotation": xyz, "scale": xyz, "isHole": kind == "cylinder",
        });
        for (name, value) in properties.as_object().expect("numbers by name") {
            object["properties"][name] = value.clone();
        }
        serde_json::from_value(object).expect("a whole object")
    }

    #[test]
    fn a_solid_lychee_made_is_read_by_its_numbers() {
        let read = |kind, properties| object(kind, &properties).primitive();
        let size = Vec3::splat(8.0);
        assert_eq!(
            read("cube", serde_json::json!({})),
            Some(Primitive::Box { size })
        );
        let numbers = serde_json::json!({
            "diameterTop": 8, "diameterBottom": 14, "height": 15, "radialSegments": 4e9,
        });
        let cylinder = Primitive::Cylinder {
            bottom_mm: 14.0,
            top_mm: 8.0,
            height_mm: 15.0,
            sides: 256,
        };
        assert_eq!(read("cylinder", numbers), Some(cylinder));
        let numbers = serde_json::json!({
            "diameter": 20, "height": 9, "tube": 4, "widthSegments": 32, "heightSegments": 24,
            "radialSegments": 12, "tubularSegments": 30,
        });
        let kinds = ["cone", "sphere", "torus", "icosahedron", "text"];
        let [cone, ball, torus, icosahedron, text] = kinds.map(|kind| read(kind, numbers.clone()));
        assert!(matches!(
            cone,
            Some(Primitive::Cylinder {
                top_mm: 0.0,
                sides: 32,
                ..
            })
        ));
        assert!(matches!(
            ball,
            Some(Primitive::Ball {
                bands: 24,
                sides: 32,
                ..
            })
        ));
        assert!(matches!(
            torus,
            Some(Primitive::Torus {
                steps: 30,
                sides: 12,
                ..
            })
        ));
        assert!(matches!(
            icosahedron,
            Some(Primitive::Icosahedron { across_mm: 20.0 })
        ));
        assert_eq!(text, None, "its shape is not in its numbers");
        assert_eq!(read("sphere", serde_json::json!({})), None);
    }

    #[test]
    fn a_model_that_comes_with_lychee_is_named_by_its_file() {
        let file = "/Applications/Lychee.app/stl/test.stl";
        let object = object("libraryFile", &serde_json::json!({"file": file}));
        let model = object.model(0, Vec::new(), Vec::new());
        assert_eq!(model.file.as_deref(), Some("test.stl"));
        assert_eq!((model.relative, model.is_hole), (None, false));
    }

    #[test]
    fn a_lattice_is_one_only_where_the_cavity_is_filled() {
        let read = |filled| {
            let strut = serde_json::json!({"mm": 2, "interval": 8.7, "type": "lattice"});
            let said = serde_json::json!({"infillEnabled": filled, "infillStrut": strut});
            let hollowing: Hollowing = serde_json::from_value(said).expect("it reads");
            hollowing.lattice().map(|lattice| lattice.strut_mm)
        };
        assert_eq!([read(true), read(false)], [Some(2.0), None]);
    }

    #[test]
    fn only_a_way_from_the_scene_is_one() {
        let way = |relative: &str| {
            let relative = Some(relative.to_owned());
            (Properties {
                relative,
                ..Properties::default()
            })
            .way()
        };
        assert_eq!(way("../bust.stl").as_deref(), Some("../bust.stl"));
        assert_eq!(
            way("..\\parts\\bust.stl").as_deref(),
            Some("../parts/bust.stl")
        );
        assert_eq!(
            way("../STL 1:35/bust.stl").as_deref(),
            Some("../STL 1:35/bust.stl")
        );
        for whole in [
            "/bust.stl",
            "C:\\bust.stl",
            "../../C:\\bust.stl",
            "\\\\host\\bust.stl",
            "",
        ] {
            assert_eq!(way(whole), None, "{whole}");
        }
    }
}
