# 0526. Open a Chitubox project as one of ours, through a reader of its own

- **Status:** Accepted
- **Date:** 2026-12-22

## Context

Many models are handed out supported in Chitubox, as `.chitubox` projects. Such a file holds where
each model stands and every support body by body, which an exported STL loses. The format is not
published, but it is plain: a table, triangles and records of 72 bytes (`docs/formats/chitubox.md`).
The newer `.ctp` holds the same bodies in another container.
Two things in it have no counterpart in ours. The bodies are not linked, and a brace is told from a
limb by nothing. And a model stands so far from the middle of the plate, whose size the file does not
say.

## Decision

A `.chitubox` or a `.ctp` opens as a project. `scene-chitubox` reads the file into plain data, knows nothing of
how Encrust prints and takes `core-geometry` alone. `core_engine::project::read_with` tells it by its
first bytes and turns it into a `Project`, so the window, the command line, the chat client's server
and the browser open one through the call they already make.

- Bodies are joined where they meet, and each contact comes down over as little of slanted struts as
  it can. What it comes down by is a `frozen` support tree, edited as any other. The slanted struts
  nothing needs are the braces: they are left out, and Encrust ties the trunks as its own bracing does.
- Encrust braces a trunk up to its lowest branch, so a branch over 5 mm under the top stands on the
  trunk as a support of its own (ADR 0431), and the trunk is braced to its top.
- A pillar that holds no contact but is tied to a support that does is kept, as a tree with no tip up
  to that strut: a lone tall trunk has nothing else to be braced to.
- A contact over nothing, or too low for a trunk, is grown again.
- The project says that it stands about the middle of a plate, and whoever opens it, knowing the
  printer, puts it there with `Project::stand_on`. Nothing of this is written to a `.encrust`.
- A hollowed or drilled mesh is taken as it is. The file does not say what was done to it.
- The window reads one on a thread of its own, since the supports of a full plate take seconds; a
  project of ours still builds nothing (ADR 0191).
- macOS offers the window for one under *Open With*, by its extension and as an alternate, so
  Chitubox stays the program a double-click opens. Windows and Linux register nothing for it.
- Only Open project puts one in place of the work in hand. Dropped, added or handed over by the
  system, they join it as models do: on the plate in front, on free room. They are read in turn, so
  one that fails or is given up takes no other with it.
- It is only ever read. Saving asks for a name, and no project is written over it.

## Consequences

A plate prepared elsewhere is sliced, checked and edited here with its supports in place. On thirteen
files compared, a print takes from as much resin to a quarter more than with the bodies Chitubox
drew, the most where our braces are denser than its or its flat raft gets our lip. A brace that
alone held a pillar with nothing under it is taken for its limb. A command that prints such a project
needs a printer named, as the file names none; `inspect` does not, and counts from the middle of the
plate.
A `.ctp` says how a protection case round a raft was made. Encrust has none, so such a model stands on
feet, as it does from a `.chitubox`, which does not mention it.
Reopen when a file departs from the format page, or when Encrust can lay a protection case.

## Alternatives considered

### The drawn triangles as a mesh of their own

Exact, but nobody could move a tip or remove a trunk, and Check would see a second model instead of
supports.

### Every strut kept, braces too

A support here is a tree, and braces make loops of it. Keeping them means a second kind of support
that every tool has to know.

### Standing the models about the corner of the plate, or about a plate of a stock size

One field fewer, and every plate wrong on every other printer.

### The option that won, and what it costs

A format somebody else may change without notice, and a conversion that has to follow every change to
how Encrust holds supports.
