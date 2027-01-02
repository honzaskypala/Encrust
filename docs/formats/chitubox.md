# Chitubox project (`.chitubox`, `.ctp`)

A plate prepared in Chitubox Basic: the models as they stand, their supports body by body, and a
picture. Nothing here is published by its vendor. It was established from two projects and checked on
126 files by six authors, 148 models with 113,000 support bodies, none of which departs from it, and
on some 40 scenes made for it in CHITUBOX One 1.4.1, 17 of them layer by layer against its own slices.
The `.ctp`, which CHITUBOX One saves unless told otherwise, holds the same in [another container](#ctp).

## Container

All values are little-endian. Offsets are from the start of the file, and the parts lie in any order.

| Offset | Type | Value |
|---|---|---|
| 0 | `u32` | magic `0xAB231243` |
| 4 | `u32` | how many models there are |
| 8 | `u32` | where the table of models starts |
| 12 | `u32` | where the picture starts, 400 by 300 px, run-length RGB15 as in a `.ctb`; not read |

The table holds 680 bytes a model:

| Offset | Type | Value |
|---|---|---|
| 0 | 256 bytes | the name of the file it came from, in older files its whole path, ended by a zero |
| 256 | `f32` × 2 | where it stands across the plate, **from the middle of the plate**, mm |
| 264 | `f32` | how far its lowest point is over the plate, mm |
| 268 | `u32` | where its supports start, `0xFFFFFFFF` without any |
| 272 | `u32` | where its mesh starts |
| 276 | `u32` | how many bytes the mesh is |
| 280 | `u32` | varies; not understood |

The rest is zero. The size of the plate, the printer, the resin and the print settings are not in the
file, nor whether a model was hidden. A model on a second platform is that much further along x, 255 or
257 mm on the two plates tried: nothing says it stood on another, and it opens beside the plate.

## Mesh

36 bytes a face: nine `f32`, the corners in turn, without normals. It is centred on its bounding box,
and turned, sized, hollowed and drilled already: none of that can be taken back. That space, whose
origin is the middle of the box, is the model's own; the plate is at `min z - lift` in it.

A cavity has corners standing on edges the face beside has whole, and the bars of an infill, closed
bodies that run into one another and into the wall, do too: Encrust stitches those seams.

## Supports

| Offset | Type | Value |
|---|---|---|
| 0 | `u32` | how many bodies there are |
| 4 | `u32` | where they start |
| 8 | `u32` | not read: the raft's outline, or where the triangles of all bodies start |
| 12 | `u32` | not read: how many bytes that is, 20 for an outline |

The outline, of older releases, is five `f32`: least and most x, least and most y, thickness, mm. It is
filled in only where one of the bodies is a raft. CHITUBOX One 1.4.1 has the triangles there instead,
so how thick a raft is is taken from its own triangles, which say the same in every file.

A body is 72 bytes, in the model's own space:

| Offset | Type | Value |
|---|---|---|
| 0 | `u32` | tag `0xEA342389` |
| 4 | `u32` | kind |
| 8 | `f32` × 3 | first end |
| 20 | `f32` × 3 | second end |
| 32 | `f32` × 2 | radius at the first and the second end, mm; a foot's are the other way round |
| 40 | `u32` | where its triangles start, laid out as a mesh |
| 44 | `u32` | how many bytes they are |
| 48 | `f32` | how deep a tip goes into the model, mm |

| Kind | Body | First end | Second end |
|---|---|---|---|
| 1 | tip | contact, inside the model | joint under it |
| 2 | tip of a support that stands on the model | contact, inside the model | joint over it |
| 3 | pillar, limb or brace: nothing tells them apart | mostly the upper | mostly the lower |
| 4 | cone that widens a pillar into its foot | upper | lower |
| 5 | foot | upper | on the plate |
| 6 | raft | nothing of use, far under the plate | |
| 7 | ball on a contact | across the ball | |
| 8, 9 | ball on a joint | across the ball | |
| 12 | strut from the model to the model | contact | contact |

- Bodies are not linked. What meets, ends within 0.05 mm of the same point, or of the axis of what it
  ends on.
- The same kind is drawn round, eight-sided or four-sided, of 60, 28 or 12 triangles (a foot of 124 is
  round too). A radius is that of the circle through the corners.
- The presets of CHITUBOX One draw a pillar wider at its foot than at its top, as much as 1.2 to 2 mm.
- A contact is as deep in the model as the tip says, less the radius of its ball. 740 tips in seven of
  the files say zero and are drawn 0.1 to 0.7 mm deep all the same, mostly 0.3: the mesh tells.
- The cone of a tip starts in the middle of its ball, so it is wider where it comes out: one of 0.3 mm
  leaves a ball of 0.5 mm 0.35 mm wide. One as wide as the ball or wider hides the ball's lower half.
- Without feet the pillars end on the top of the raft.
- A raft is one body, but for the "bottom connected" one: a body for each strip and each pad. Its
  underside is the lowest level of its triangles and the slab's top the next one; a lip may follow. A
  grid is told from a slab by the holes through it.
- A "protection case" is not in the file at all, nor is there a foot or a raft in its place.

## `.ctp`

Established from 41 of those scenes and 6 larger projects of older releases saved both ways: what
Encrust makes of the two is equal but for the rafts told of below. A place in the file is a `u64` here.

| Offset | Type | Value |
|---|---|---|
| 0 | `u32` | magic `0xAB231253` |
| 4 | `u32` | how many models there are |
| 8 | `u32` | how many rafts there are |
| 24 | `u64` | where the table of models starts |
| 32 | `u64` | where the table of rafts starts |
| 48 | `u64` | where the picture's header starts; not read |
| 64 | `u64` | where the names of the support profiles and the JSON start; not read |

A model is 216 bytes:

| Offset | Type | Value |
|---|---|---|
| 0 | `u32` | tag `0xAB231254` |
| 4 | `u32` | its number |
| 8 | `f32` × 2 | where it stands from the middle of the plate, mm |
| 16 | `f32` | how high the middle of its box is over its lowest point, mm |
| 20 | `f32` | how far its lowest point is over the plate, mm |
| 32 | `f32` × 3 | how large it was before it was turned and sized, mm |
| 44, 56 | `f32` × 3 | its scale, twice |
| 68, 80 | `f32` × 3 | its x and z axes as turned and sized |
| 104 | `f32` × 16 | a matrix, the identity in every file |
| 176, 184 | `u64` | how long its name is, UTF-8, and where |
| 192 | `u64` | where its mesh's header is |
| 200, 208 | `u64` | where its support bodies are listed, and how many there are |

- **Mesh.** A header of 40 bytes: tag `0xAB231255`, and from 8 on four `u64`, where the corners are and
  how many, where the indices are and how many. It is turned and sized already, so the scale and the
  axes are not applied. What was hollowed may leave corners no face has: they are not of the model.
- **Bodies.** 40 bytes each: tag `0xAB231256`, the model's number at 8, and at 32 a `u64`, where the
  body is. That is 48 bytes: the kind, a shape, the ends, the radii and the depth as above, from 0, 4,
  8, 32 and 40 on. Shape 5 has four sides, 8 has eight, 1, 6, 7 and 9 are round.
- **Raft.** 48 bytes: 1 for a slab, 2 for a grid and 3 for one of hexagons, then as `f32` its area in
  percent, its thickness, its height with the lip, mm, and its slope, degrees; at 28 the number of its
  model. The "bottom connected" one is not listed: its pads and strips are bodies of kind 6, their
  radii the width and the thickness.
- **Protection case.** Listed in the JSON under `raft_protect_case`, which a `.chitubox` lacks: the
  model's `id`, `wall_type`, `inside_border`, `up_border` and `thick`. Encrust has no such thing, so it
  is not read, and the supports get feet.

Saving a project of an older release as `.ctp`, CHITUBOX One 1.4.1 guesses the raft's settings from its
triangles, and may list a solid slab as a grid of odd sizes, which it then draws as one itself. What the
file says is taken, so that raft is a grid here and the solid one from the `.chitubox`.

Not seen: a file of another release or of Chitubox Pro.

## What Encrust makes of it

| Chitubox | Encrust |
|---|---|
| a place from the middle of the plate | the same place from the middle of the plate printed on; its height is kept as its lift over its raft |
| bodies that come down to a foot, a raft or the model | a support tree; a trunk is as far as it runs plumb and of one width |
| a branch over 5 mm under the top of its trunk | a tree of its own that stands on the trunk |
| a pillar that holds no contact but is tied to one that does | a tree with no tip |
| slanted struts a contact comes down by only as a last resort, and other loose struts | left out; the bracing of each group is on where there were any, at their commonest width |
| a pillar that widens to its foot | a trunk that does; a slanted limb is as wide as its wider end |
| a pillar or tip with four or eight sides | a round one through its corners; a foot of four sides stays square |
| a contact | where the axis of the tip leaves the surface, in a group of its sizes |
| a contact over nothing, or lower than its foot | its contact, where Encrust grows a support again |
| a raft | ours as thick: the solid one, which has a lip, the grid, or strips from foot to foot |
| supports without a foot, or in a protection case | feet of our own sizes |
| a body of another kind than those above | left out, with a warning in the log |

A way down is the one over the least of slanted struts, then the shortest: a limb is crossed since
nothing else holds what is over it, a brace is not since the pillar under it does. Of the 24,741 tips
in the files checked, two come down to nothing.
