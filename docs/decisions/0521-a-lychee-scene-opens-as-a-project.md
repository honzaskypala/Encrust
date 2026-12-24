# 0521. Open a Lychee scene as a project, through a reader of its own

- **Status:** Accepted
- **Date:** 2026-12-22

## Context

People who change slicers have plates prepared in Lychee Slicer, and authors hand out models
supported there as `.lys` scenes. Such a scene holds more than a mesh: where each model stands,
its cavity, its holes and every support with its joints. Exported as an STL it loses all but the
triangles, and the supports can no longer be edited. The format is not published. What a scene
holds could be established from one the user saved (`docs/formats/lychee.md`): an indexed container,
plain mesh arrays, and a plate in MessagePack under a constant every scene shares. Models of the
vendor's own library are marked in the scene as not to be taken out. A `.lyt` is the same scene
without its meshes and cavities, holding only the paths of the models' files.

## Decision

A `.lys` or a `.lyt` opens as a project. `scene-lychee` reads the container into plain data and
knows nothing of how Encrust prints; it takes `core-geometry` and `rmp-serde`.
`core_engine::project::read_with` tells a scene by its first bytes and turns it into a `Project`, so
the window, the command line, the chat client's server and the browser open one through the call
they already make.

- Trunks, branches and tips become `frozen` support trees: they stand where they stood, and are
  edited as any other. A support whose host is missing, or too low for a trunk, is grown again at
  its contact.
- Lychee's braces are left out; Encrust ties the trunks as its own bracing does. That ends at a
  trunk's lowest branch, so a branch over 5 mm under the top stands on the trunk as a support of its
  own (ADR 0431) and the trunk is braced to its top. A buttress is kept, as a tree with no tip:
  braces tie to it, and a lone tall trunk has nothing else to be tied to.
- The cavity is kept as stored, and the holes are drilled again from their places. Its blockers
  become the balls and rods Encrust has, so hollowing again keeps the same parts solid.
- A model a `.lyt` names is read by `core-mesh-io` from its `relative` path, else from beside the
  scene by its name, else from the file the window asks the user for. The relative path may climb
  out of the scene's folder, as authors keep one model for scenes of several scales; an absolute
  one, a drive or a share is never followed. One of another size than the scene records, or that
  most supports miss, is refused, so another file a path leads to is never shown. It is mended where
  Lychee mended it, and hollowed here to the wall the scene asks for.
- Copies of a model share one mesh and one shell. A solid Lychee makes is built here from its numbers,
  and a model set as a hole is taken out of the others by the booleans Encrust has.
- The window reads a scene on a thread of its own, since a `.lyt` is hollowed on the way in; a
  project of ours still builds nothing (ADR 0191).
- The machine, the resin and the print settings are not taken: the user prints on their own.
- A model stands as far from the middle of the user's plate as it did from the middle of Lychee's:
  authors prepare for machines of every size. Whoever opens a scene, knowing the printer, settles it
  by `Project::stand_on`; `inspect` names none and counts from the middle.
- macOS offers the window for a scene under *Open With*, by its extension and as an alternate, so
  Lychee stays the program a double-click opens. Windows and Linux register nothing for it.
- Only Open project puts a scene in place of the work in hand. Dropped, added or handed over by the
  system, scenes join it as models do: on the plate in front, on free room, each further plate as a
  new one. They are read in turn, so one that fails or is given up takes no other with it.
- A scene is only ever read. Saving asks for a name, and no project is written over a scene.
- A scene holding a model marked as protected is refused whole.

## Consequences

A plate prepared elsewhere is sliced, checked and edited here with its supports in place. Trees join
where Lychee's touched, so a print is close to the original and not identical to it, and the cavity
of a `.lyt` is Encrust's. Scenes of releases 4.1 to 8.0 have been read: one of another may be refused,
or read with a support missing, and the format page lists what is not established.
Reopen when the vendor publishes the format or changes the container, or if a notice is received:
the reader is one crate and one call.

## Alternatives considered

### A loader in `core-mesh-io`

It reads models one mesh at a time, and has no place for a plate, a cavity or a support. All that
makes a scene worth opening would be dropped.

### The supports as a mesh of their own

Exact to the triangle, but nobody could move a tip or remove a trunk, and Check would see a second
model instead of supports.

### Our own MessagePack reader

One dependency fewer against some three hundred lines to keep correct on foreign bytes.
`rmp-serde` is small, has a depth limit and builds for wasm.

### The option that won, and what it costs

A format somebody else may change without notice, a dependency for one reader, and a conversion that
has to follow every change to how Encrust holds supports.
