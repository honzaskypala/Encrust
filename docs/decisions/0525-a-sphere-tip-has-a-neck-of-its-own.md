# 0525. Give a sphere tip a neck of its own, and read a tip's strength at its narrowest

- **Status:** Accepted
- **Date:** 2026-12-26

## Context

A sphere tip (ADR 0243) is a ball and a cone out to the pillar. The cone left the ball at the
last ring the ball happened to be drawn with, 150 degrees round it, so the tip was half its
contact wide there: 0.175 mm under a 0.35 mm ball. No record chose that number and no setting
changed it, so a smaller mark always meant a weaker support, by the square of it.

Everything that reads a tip's strength took the ball's full width: strengthening and firming
(ADR 0422, 0469), and Check's islands and weak necks. A sphere tip was judged to hold four
times what its neck does. A user lost miniatures off light sphere tips (issue 357).

## Decision

- **`tip.neck_diameter_mm`** is how wide the cone leaves a sphere's ball. Unstated, it is half
  the contact, the shape drawn before. A sphere's neck wider than its contact is refused. A plane
  tip has no neck and ignores the key.
- **`TipSegment::ball_circle`** gives the ball's circles to the mesher and to the panel's
  drawing, which drew a neck of its own, narrower still.
- **`SupportProfile::held_radius_mm`** is a tip's narrowest from the face out: for a sphere the
  lesser of the neck and the face's cut through the ball, or the cone's width at the face where
  the bite hides the neck; for a plane what the face cuts, as before; for either no more than
  the pillar. Every strength is read by it. A ball sunk under 0.05 mm is read as sunk that
  far, a layer curing into the next.
- A support standing on the model by a sphere profile ends in a point with no ball, so its
  foot is still read at the contact's width.

## Consequences

A profile or project saved before is drawn as it was. Automatic placement and Check now give
sphere tips more neighbours, or heavier shapes, wherever the neck was too weak. No shipped
profile uses a sphere, and all of them meet the face with no bite, so none of them changes; a
plane tip with a bite is now read by Check at the face, wider than its contact, as
strengthening read it. A version before this one refuses a profile that states a neck, and opens
a project of this one (format 10) reading past it, the tips built again at half the contact.

Reopen if prints show another default holds better, or a wide neck snapping inside the part.

## Alternatives considered

### Always run the cone from the ball's equator

The strongest shape and no new setting, but it changes every saved sphere support, and a thin
neck is what some choose a sphere for: it snaps off there.

### State the neck as a share of the contact

It would follow the contact by itself, but every other width of a profile is in millimetres, and
that is what a user measures.

### The option that won, and what it costs

One more number in the panel, and a default still half as wide as the ball: whoever picks a
sphere and leaves the neck alone gets a weak tip, which placement makes up for in count.
