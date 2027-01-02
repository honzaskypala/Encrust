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
| `o<n>_hollowVoxels.bin` | the cavity of one object as voxels, with what was changed by hand; not read |
| `o<n>_islands.bin` | a cache of islands, not read |
| `preview.png` | a 512 px picture |

A `.lyt` holds `scene.bin`, the voxels, the islands and the picture only. Its models are files of their own.

## Mesh

`u32` version (2), `u32` (12), `u32` index count `I`, `u32` coordinate count `C`, `u32` 0, then `I`
`u32` indices and `C` `f32` coordinates. The entry is exactly `20 + 4 (I + C)` bytes. A model is
stored centred on its bounding box, in millimetres, before scale and rotation. A cavity is in the
same frame and faces inwards, so its signed volume is negative.

For a `.lyt` the object's `properties.absolute` and `properties.relative` are the path of the
model's file on the machine that saved it, with that machine's separators; `relative` counts from
the scene, and holds a whole path where the model lay on another drive. A `:` that is not a drive's
is macOS's for a `/` in a name. `center` is the middle of
its bounding box in the file's own coordinates, which the mesh is moved by, `dimension` the size
of the box before scale, and `properties.size` the length of the file in millions of bytes. The tips
of trunks lay within 0.2 mm of the model as printed on all 67 models tried. `repair.fillHoles` says that Lychee closed the holes of the surface when it
read it. Objects with one `properties.hash` are copies of one model.

An object whose `type` is not `file` was made by Lychee, and a `.lyt` holds neither a mesh nor a file
of it. The solids are three.js ones about the middle of their box, upright but for the poles of the
sphere and the axis of the torus, which are on y; `properties` has their numbers:

| `type` | Read from |
|---|---|
| `cube` | `dimension` |
| `cylinder` | `diameterBottom`, `diameterTop`, `height`, `radialSegments` |
| `cone` | `diameter`, `height`, `widthSegments` |
| `sphere` | `diameter`, `heightSegments`, `widthSegments` |
| `torus` | `diameter` to the middle of the tube, `tube` across it, `tubularSegments` along the ring, `radialSegments` round the tube |
| `icosahedron` | `diameter`, four times half an edge |
| `text` | nothing: its shape is in the font |
| `libraryFile` | `properties.file`, a calibration model in Lychee's own folder. A `.lys` keeps no mesh of it either |

What Lychee merged, cut or split (`isMngo`) has a mesh in a `.lys` and nothing at all in a `.lyt`.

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

`parentBaseId` and `parentTipId` name the support an end stands on, the end lying on its axis. Lychee
leaves the `base` of a few without numbers (`NaN`): their tips are grown again. A hole without such
a number is left out; one missing anywhere else, or past 10 km, refuses the scene.

| Ends | What it is |
|---|---|
| base on the plate, tip on the model | a trunk |
| base on a parent, tip on the model | a branch |
| both on parents | a brace |
| base on the plate, tip on a parent | a buttress: a column holding up a trunk, and no model |
| both on the model | a prop between two surfaces; `isInFill` when inside the cavity |

`type` (0, 1, 2, `"support"` or null) does not decide any of this. Diameters are in `settings`:
`tip.pointDiameter` at the contact, `tip.diameter` where the head ends and up the leaning part,
`base.joinDiameter` all the way up the column on the plate, `base.diameter` and `base.length` for the
foot. Where `objectIdBase` is not `objectIdTip` the support stands on another object, `base` being in
that one's frame.

### Hollowing, holes, raft

- `hollowing`: `enabled`, wall `outer` in mm on the plate, `infillEnabled` and `infillStrut`: round
  struts `mm` across along the edges of cubes of `interval` stood on a corner. The cavity a `.lys`
  keeps has them in it.
- A 2D hollowing is `hasHollowing2D` of the object and `slicer.infill` of the scene, cut while slicing.
- `isHole` says that Lychee takes the object out of those it stands in and does not print it.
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
- `foundation` is the raft of one object: `enabled`, `size`, its thickness, and `type`. `triangle` is
  a net of lines between the feet and `grid` one of bars; the rest are slabs, round the shape of the
  model (`vectoriel`, `vectorielWall` with a lip, `pixelate`, `pixelateRound`), a disc (`cylinder`) or
  a rectangle (`cube`, `rectangle`).
- An object outside of every plate is on one whose `isVirtual` is set.

## Protected scenes

An object whose `restrictions.no3dExportable` or `restrictions.proSlicingOnly` is set, or whose
`library.libGeoUuid` names an entry of the vendor's library, came under terms that forbid taking its
mesh out. Such a scene is refused, not read.

## What a project takes of it

| Of the scene | In the project |
|---|---|
| models, placement, plates | the same, as far from the middle of the plate printed on; the height of a model is kept as its lift over its raft |
| trunks, branches, props | support trees that stand where they stood; every tip sinks as the scene says |
| a support whose parent is missing or was a brace | its contact, where Encrust grows a support again |
| buttresses | trees with no tip, as Encrust's own are |
| braces | left out; the bracing of each group is on where the scene had any, at their commonest width |
| a support standing on another object | its contact, as above |
| sizes of supports | a support group for each distinct set, named `Lychee N` |
| a model a `.lyt` names | read from `relative`, else from beside the scene; one whose size is not `dimension`, that contacts miss or, on no supports, that is not as long as `size` says is passed over |
| solids Lychee made | built again from their numbers where there is no mesh; a text or a merged model is refused |
| a model that is a hole | taken out of the outside of the models it stands in, on its plate; one all within it is left out, and a scene with one that cannot be cut is refused |
| cavity | kept as stored; hollowed again to a wall of `outer` where a `.lyt` keeps none |
| voxels changed by hand | nothing: a `.lyt` is hollowed without them |
| infill | a scaffold of as large cells, though never under 2 mm or over 40 mm, its struts square and of the same section; its cells do not fall where Lychee's did |
| holes | drilled again, round or square, without plugs; stretched with a model of uneven scale, to the same area |
| hollow blockers | a ball, or a bundle of rods within the box or the cylinder: over four fifths of one much thicker than the wall, two thirds of one as thick as two walls |
| `foundation` | bars for `grid`, strips between the feet for `triangle`, else a slab with a lip, round the shape or a rectangle, `size` thick |
| 2D hollowing, machine, resin, print settings | nothing |

A trunk's joints are kept clear of its foot or raft, so a branch leaving one lower is raised to it.

## Not established

Scenes older than 4.1, a model that takes part in a boolean still to be made (`booleanMode`), a hole
that reaches the cavity of a model, a solid with an odd number of sides, whether `libGeoUuid` is ever set on a model of the user's own,
and the meaning of `supportMirror`, `angle`, `joinCone` and `adaptiveBase`.
