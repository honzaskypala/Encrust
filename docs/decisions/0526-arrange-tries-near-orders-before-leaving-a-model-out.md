# 0526. Try near orders and every quarter turn before leaving a model out

- **Status:** Accepted
- **Date:** 2026-12-26

## Context

Arrange (ADR 0488) lays the models in one order, largest first, and tries two of the four quarter
turns. It can leave a model out of a plate that has room for it (issue 348). ADR 0488 rejected a
search over orders and turns, because many packings a press would stall the window: Arrange runs
on the drawing thread.

In a trial on plates of 153 by 87 mm cut into parts, so that a layout holding all was known, the
one order left some out on 46 of 100 plates of six convex shapes, and on 176 of 200 plates of six
boxes with at most a tenth of each side to spare.

## Decision

- Only where the packings of ADR 0488 leave a model out, and the plate does not hold every model
  clear as it stands, Arrange packs again: by the pile, flush with the edge, in all four quarter
  turns, in up to 64 orders.
- The orders are near largest first rather than uniformly random (Lesh and Mitzenmacher,
  "BubbleSearch", 2006). They come from a fixed hash of the try's number, so a plate always gets
  the same ones. An order that only swaps models of one shape is dropped.
- The tries are limited by work, models times plate cells, to 8 million together: 64 for nine
  models on a small plate, 10 for thirty on a medium one, one or none for hundreds.
- They run on `rayon`. The fewest left out wins, then the lowest try, whichever thread ends
  first. A try is dropped once it can no longer win.
- A try replaces the first packing only if it leaves fewer out.

## Consequences

- With 64 tries every one of the 46 plates of shapes held all its models, and 88% of the 176
  plates of boxes.
- A plate that fits costs and looks what it did: eight stars take 0.38 ms before and after. A plate
  too full costs more, on the `too full` benchmark: 2.7 to 17 ms for 20 stars, 16 to 34 for 40, 86
  to 161 for 100, and 66 to 93 for 200 copies.
- A model may now come out turned by a half or three quarters.
- A footprint is still rounded up to 1 mm cells, so a layout that fits only to the millimetre can
  be missed.
- Reopen if a plate people print stalls the window, or known layouts are still missed often.

## Alternatives considered

### Uniformly random orders

They did as well for six boxes, but with 64 tries held 64% of the plates of sixteen where near
orders held 90%.

### A limit on time

It bounds the stall directly, but the layout would depend on the machine and on its load.

### Removing overlaps from a crowded layout

The best packings known come this way, after minutes of search. A press of a button has
milliseconds.

### An option to search harder

It asks the user to know that a better layout exists. Arrange can find that out itself.

### The option that won, and what it costs

A plate that truly has no room pays for every try and gains nothing. The limit on work means the
plates of most models, slowest already, get the least help.
