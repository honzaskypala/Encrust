# Lychee Slicer scene (`.lys`, `.lyt`)

A plate prepared in Lychee Slicer: the models, how they stand, their cavities, holes, supports and
raft. Nothing here is published by its vendor. It was established from a `.lys` saved by Lychee
8.0.7 and three `.lyt` saved by 7.4, then checked on some 350 scenes of 11 releases from 4.1 to 8.0.
Of the 51,900 contacts in those, 99.7 % lie within 0.3 mm of the surface.

## Container

An Electron `asar` archive with another key for its index. All integers are little-endian `u32`.

| Offset | Value |
|---|---|
| 0 | `4` |
| 4 | `H`, the length of the header that follows |
| 8 | `H - 4` |
| 12 | `N`, the length of the JSON |
| 16 | JSON, `N` bytes, zero-padded to 4 |
| `8 + H` | the entries' data |

The JSON is `{"version": "3.1.0", "mangoFiles": {name: {"size": n, "offset": "n"}}}`. `offset` is a
decimal **string**, counted from `8 + H`.

| Entry | Holds |
|---|---|
| `scene.bin` | the scene, encoded |
| `<hash>.bin` | a model's mesh; `<hash>` is `properties.hash` of its object |
| `<hash>_hollowing.bin` | the cavity of that model, when it was hollowed |
| `o<n>_islands.bin` | a cache of islands, not read |
| `preview.png` | a 512 px picture |

A `.lyt` holds `scene.bin`, the islands and the picture only. Its models are files of their own.

## Mesh

`u32` version (2), `u32` (12), `u32` index count `I`, `u32` coordinate count `C`, `u32` 0, then `I`
`u32` indices and `C` `f32` coordinates. The entry is exactly `20 + 4 (I + C)` bytes. A model is
stored centred on its bounding box, in millimetres, before scale and rotation. A cavity is in the
same frame and faces inwards, so its signed volume is negative.

For a `.lyt` the object's `properties.absolute` and `properties.relative` are the path of the
model's file on the machine that saved it, with that machine's separators; `relative` counts from
the scene, and holds a whole path where the model lay on another drive. `center` is the middle of
its bounding box in the file's own coordinates, which the mesh is moved by, and `dimension` the size
of the box before scale. `repair.fillHoles` says that Lychee closed the holes of the surface when it
read it. Objects with one `properties.hash` are copies of one model. An object whose `type` is
`cube` is a box of `dimension` and one of `text` is drawn by Lychee: a `.lyt` holds neither a mesh
nor a file of them.

## Scene

`scene.bin` is MessagePack with a repeating 36-byte key added to it: `plain[i] = byte[i] - key[i %
36]` modulo 256. The key is the same constant text in every scene. It falls out of the file itself:
the index of coincidence peaks at period 36, and only one of the 256 remaining shifts parses.

Every collection is `{present: {byId, allIds}}`: `objects`, `supports`, `holes`, `hollowBlockers`,
`plates`. A scene of Lychee 4 has no `plates`: it stands about the origin.

### Placement

`rotation` is in degrees. With `v` a scaled vertex:

```text
F(v)     = Ry · Rx · v                the support frame
plate(v) = Rz · F(v) + (position.x, position.y, position.z - min z of F)
```

So `position.z` is the height of the lowest point, and Z turns a model with its supports. Plates lie
side by side in one space; subtract the `position` of the object's `plateId`.

### Supports

`tip`, `tipNormal` are in the model's own frame before scale, the normal pointing out of the surface;
lengths and diameters are on the plate. `base` is in that frame too when `isBaseTip`, and otherwise
in the support frame with `z = 0` on the plate. Each support is a polyline:

| `isBaseTip` | Points, bottom up |
|---|---|
| false | `base`; `base + z (base.length + base.joinLength)`; `tip + tipNormal · tip.length`; `tip` |
| true | `base`; `base + baseNormal · baseTip.length`; `tip + tipNormal · tip.length`; `tip` |

A support with `mini` set runs straight from `base` to `tip` whatever its normals say.

`parentBaseId` and `parentTipId` name the support an end stands on, the end lying on its axis.

| Ends | What it is |
|---|---|
| base on the plate, tip on the model | a trunk |
| base on a parent, tip on the model | a branch |
| both on parents | a brace |
| base on the plate, tip on a parent | a buttress: a column holding up a trunk, and no model |
| both on the model | a prop between two surfaces; `isInFill` when inside the cavity |

`type` (0, 1, 2, `"support"` or null) does not decide any of this. Diameters are in `settings`:
`tip.pointDiameter` at the contact, `tip.diameter` where the head ends, `base.joinDiameter` for the
trunk, `base.diameter` and `base.length` for the foot.

### Hollowing, holes, raft

- `hollowing`: `enabled`, wall `outer` in mm on the plate, `infillEnabled`.
- A hole: `objectId`, `tip`, `tipNormal` in the model's frame, `settings.diameter`,
  `settings.depth`. It is drilled from `tip` against `tipNormal`, the normal of the wall it was put
  on: the outside's, or the cavity's for a hole made from inside, whose mouth is then at the far
  end. A few start in neither. Its sizes are on the plate. `settings.type` is `cylinder`, or `cube`
  for a square of side `diameter` whose own y is swung by the shortest way onto the drilling
  direction.
- `tipRotation`, null for most holes, turns one as `rotation` does an object. The way out of the
  wall is then its z and the sides of a square run along its x and y; `tipNormal` is its -y, which
  lies in the wall, and is not to be drilled along.
- A hollow blocker: `objectId`, `type` (`sphere`, `cylinder` along its z, or `cube`) and
  `stlMatrix`, which carries a solid 10 mm across into the model's frame, column by column.
- `foundation` is the raft of one object: `enabled`, `size` and `type`, of which `triangle` (a net
  of lines), `vectorielWall` (a slab with a lip) and `vectoriel` (a slab) were seen.

## Protected scenes

An object whose `restrictions.no3dExportable` or `restrictions.proSlicingOnly` is set, or whose
`library.libGeoUuid` names an entry of the vendor's library, came under terms that forbid taking its
mesh out. Such a scene is refused, not read.

## What a project takes of it

| Of the scene | In the project |
|---|---|
| models, placement, plates | the same, as far from the middle of the plate printed on |
| trunks, branches, props | support trees that stand where they stood; every tip sinks as the scene says |
| a support whose parent is missing or was a brace | its contact, where Encrust grows a support again |
| buttresses | trees with no tip, as Encrust's own are |
| braces | left out; the bracing of each group is on where the scene had any, at their commonest width |
| sizes of supports | a support group for each distinct set, named `Lychee N` |
| a model a `.lyt` names | read from `relative`, else from beside the scene; one whose size is not `dimension` or that most supports miss is passed over |
| cavity | kept as stored; hollowed again to a wall of `outer` where a `.lyt` keeps none |
| holes | drilled again, round or square, without plugs |
| hollow blockers | balls and rods; a box is a row of rods, a cylinder the box around it |
| `foundation` | a slab with a lip for the `vectoriel` types, else strips between the feet, `size` thick |
| infill, machine, resin, print settings | nothing |

A trunk's joints are kept clear of its foot or raft, so a branch leaving one lower is raised to it.

## Not established

Scenes older than 4.1, a mirrored model in a `.lyt` (`supportMirror`), supports from one model to
another, a 2D hollowing, a model that is a hole (`isHole`) or takes part in a boolean
(`booleanMode`), one on no plate, whether `foundation.size` is the raft's thickness, as it is taken
to be, whether `libGeoUuid` is ever set on a model of the user's own, and the meaning of `angle`,
`joinCone` and `adaptiveBase`.
