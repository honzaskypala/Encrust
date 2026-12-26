use crate::aside::set_aside;
use crate::mask::Footprint;
use crate::occupied::Occupied;
use crate::place::all_clear;
use crate::turn::turn_about;
use core_geometry::{Scalar, Transform, Vec2};
use std::borrow::Borrow;
use std::cmp::Reverse;
use std::f32::consts::FRAC_PI_2;

mod retry;

use retry::retried;

/// What packing the plate is allowed to assume.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrangeSettings {
    /// How wide one cell of the packing grid is, millimetres. Packing is exact to this,
    /// and the cost of the search follows its square.
    pub cell_mm: Scalar,
    /// How much room is left between one model and the next, millimetres.
    pub clearance_mm: Scalar,
    /// How far in from the edge of the plate a model has to stay, millimetres.
    pub margin_mm: Scalar,
}

impl Default for ArrangeSettings {
    fn default() -> Self {
        Self {
            cell_mm: 1.0,
            clearance_mm: 3.0,
            margin_mm: 2.0,
        }
    }
}

impl ArrangeSettings {
    /// These settings with models let up to the edge of the plate.
    pub(crate) fn flush(&self) -> Self {
        Self {
            margin_mm: 0.0,
            ..*self
        }
    }

    /// The width of a cell, millimetres, never zero.
    pub(crate) fn cell_width_mm(&self) -> Scalar {
        self.cell_mm.max(Scalar::EPSILON)
    }

    /// The whole cells that keep `length_mm` clear; none for a negative length.
    pub(crate) fn cells_over(&self, length_mm: Scalar) -> usize {
        (length_mm / self.cell_width_mm()).ceil().max(0.0) as usize
    }
}

/// What of the plate models may stand on, millimetres in plate axes: all of it, or what a
/// printer's inset leaves of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlateArea {
    pub low_mm: Vec2,
    pub high_mm: Vec2,
}

impl PlateArea {
    /// The whole of a plate `plate_mm` wide and deep.
    pub fn whole(plate_mm: Vec2) -> Self {
        Self {
            low_mm: Vec2::ZERO,
            high_mm: plate_mm,
        }
    }
}

/// Where one model ends up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// Which of the footprints given to [`arrange`] this is.
    pub index: usize,
    /// How the model first turns about the vertical, by quarters about the middle of its
    /// footprint; the identity where it does not.
    pub turn: Transform,
    /// How far the model then moves across the plate, millimetres. Height is not touched.
    pub offset_mm: Vec2,
}

impl Placed {
    /// Footprint `index` left where it stands.
    pub fn still(index: usize) -> Self {
        Self {
            index,
            turn: Transform::default(),
            offset_mm: Vec2::ZERO,
        }
    }
}

/// The plate as packing left it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Arranged {
    pub placed: Vec<Placed>,
    /// Footprints that found no room, in the order they were given.
    pub left_out: Vec<usize>,
    /// Where those of `left_out` go instead: past the plate's right edge, clear of the rest.
    pub aside: Vec<Placed>,
}

/// Footprints are bitmaps so concave models nest without a polygon boolean (ADR 0088); what
/// fits nowhere, other orders and turns tried, is set aside past the plate (ADR 0488, 0526).
pub fn arrange(footprints: &[Footprint], area: PlateArea, settings: &ArrangeSettings) -> Arranged {
    let arranged = best_packing(footprints, area, settings);
    if arranged.left_out.is_empty() {
        return arranged;
    }
    // A plate that holds every model where it stands is not traded for a packing that leaves
    // some out.
    let every: Vec<&Footprint> = footprints.iter().collect();
    if all_clear(&every, area, settings) {
        return Arranged {
            placed: (0..footprints.len()).map(Placed::still).collect(),
            ..Arranged::default()
        };
    }
    let mut arranged = retried(footprints, area, settings, arranged);
    let left: Vec<(usize, &Footprint)> = (arranged.left_out.iter())
        .map(|&index| (index, &footprints[index]))
        .collect();
    arranged.aside = set_aside(&[], &left, area, settings);
    arranged
}

/// Of both packings, the one that fits more, then leaves the smaller pile; that one alone is
/// tried again flush with the edge where it left some out.
fn best_packing(footprints: &[Footprint], area: PlateArea, settings: &ArrangeSettings) -> Arranged {
    let rank = |(one, pile): &(Arranged, usize)| (one.left_out.len(), *pile);
    let by_pile = pack(footprints, area, settings, Packing::Pile);
    let by_rows = pack(footprints, area, settings, Packing::Rows);
    let (mut best, packing) = if rank(&by_rows) < rank(&by_pile) {
        (by_rows, Packing::Rows)
    } else {
        (by_pile, Packing::Pile)
    };
    if !best.0.left_out.is_empty() && settings.margin_mm > 0.0 {
        let packed = pack(footprints, area, &settings.flush(), packing);
        if rank(&packed) < rank(&best) {
            best = packed;
        }
    }
    best.0
}

/// How a part chooses its cell: the one leaving the smallest pile, turned a quarter where that
/// is smaller, or the first free one row by row, as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Packing {
    Pile,
    Rows,
}

impl Packing {
    /// The most quarters a part is turned.
    fn most_quarters(self) -> u8 {
        match self {
            Self::Pile => 1,
            Self::Rows => 0,
        }
    }
}

/// The cells of the plate packing may use, and where they stand.
struct Grid {
    /// The cells inside the margin.
    inner: Cells,
    /// Cells left clear round each model.
    gap: usize,
    /// Cells the margin takes on each side.
    margin: usize,
    /// The corner of the area, outside the margin, plate millimetres.
    low_mm: Vec2,
    cell_mm: Scalar,
}

impl Grid {
    /// The cells of `area` inside the margin of `settings`, or `None` where it leaves none.
    fn of(area: PlateArea, settings: &ArrangeSettings) -> Option<Self> {
        let cell_mm = settings.cell_width_mm();
        let margin = settings.cells_over(settings.margin_mm);
        let size_mm = area.high_mm - area.low_mm;
        let width = (size_mm.x / cell_mm).floor().max(0.0) as usize;
        let height = (size_mm.y / cell_mm).floor().max(0.0) as usize;
        (width > 2 * margin && height > 2 * margin).then(|| Self {
            inner: (width - 2 * margin, height - 2 * margin),
            gap: settings.cells_over(settings.clearance_mm),
            margin,
            low_mm: area.low_mm,
            cell_mm,
        })
    }

    /// `laid` with its pile moved to the middle, each part from where its footprint stands.
    fn arranged(&self, laid: Laid<'_>, footprints: &[Footprint]) -> Arranged {
        let shift = (
            self.margin + self.inner.0.saturating_sub(laid.pile.0) / 2,
            self.margin + self.inner.1.saturating_sub(laid.pile.1) / 2,
        );
        let mut placed: Vec<Placed> = (laid.packed.into_iter())
            .map(|Packed { index, way, at }| {
                let cell = Vec2::new((at.0 + shift.0) as Scalar, (at.1 + shift.1) as Scalar);
                Placed {
                    index,
                    turn: match way.quarters {
                        0 => Transform::default(),
                        quarters => turn_about(
                            footprints[index].middle_mm(),
                            Scalar::from(quarters) * FRAC_PI_2,
                        ),
                    },
                    offset_mm: self.low_mm + cell * self.cell_mm - way.part.corner_mm,
                }
            })
            .collect();
        placed.sort_by_key(|placed| placed.index);
        let mut left_out = laid.left_out;
        left_out.sort_unstable();
        Arranged {
            placed,
            left_out,
            aside: Vec::new(),
        }
    }
}

/// [`arrange`] at the margin `settings` asks and by `packing`, whatever that leaves out, with
/// the cells the pile covers.
fn pack(
    footprints: &[Footprint],
    area: PlateArea,
    settings: &ArrangeSettings,
    packing: Packing,
) -> (Arranged, usize) {
    let order = largest_first(footprints, (0..footprints.len()).collect());
    let Some(grid) = Grid::of(area, settings) else {
        let arranged = Arranged {
            left_out: (0..footprints.len()).collect(),
            ..Arranged::default()
        };
        return (arranged, 0);
    };
    let ways: Vec<Vec<Way>> = (footprints.iter())
        .map(|footprint| ways_of(footprint, packing.most_quarters()))
        .collect();
    let laid = lay(&ways, &order, &grid, packing, |_| true);
    let pile = laid.pile.0 * laid.pile.1;
    (grid.arranged(laid, footprints), pile)
}

/// `indices` into `footprints` by the cells each covers, most first.
pub(crate) fn largest_first<F: Borrow<Footprint>>(
    footprints: &[F],
    mut indices: Vec<usize>,
) -> Vec<usize> {
    indices.sort_by_key(|index| Reverse(footprints[*index].borrow().area_cells()));
    indices
}

/// A footprint turned by quarters counter-clockwise, as one way it may be laid.
struct Way {
    part: Footprint,
    quarters: u8,
}

/// `footprint` as it stands, then turned by up to `most_quarters`, less each turn that covers
/// the cells an earlier way does.
fn ways_of(footprint: &Footprint, most_quarters: u8) -> Vec<Way> {
    let mut ways = vec![Way {
        part: footprint.clone(),
        quarters: 0,
    }];
    let mut part = footprint.clone();
    for quarters in 1..=most_quarters {
        part = part.quarter_turned();
        if !ways.iter().any(|way| way.part.covers_as(&part)) {
            let part = part.clone();
            ways.push(Way { part, quarters });
        }
    }
    ways
}

/// A footprint laid down into the corner: which it was, how turned, and its corner cell. The
/// pile moves to the middle once, as a part laid there first splits the plate.
struct Packed<'a> {
    index: usize,
    way: &'a Way,
    at: Cells,
}

/// What [`lay`] laid, what found no room, and the cells the pile covers.
#[derive(Default)]
struct Laid<'a> {
    packed: Vec<Packed<'a>>,
    left_out: Vec<usize>,
    pile: Cells,
}

/// Lays the footprints `order` names, each in one of its `ways`, into the near left corner of
/// `grid`; stops early where `goes_on` refuses how many are left out.
fn lay<'a>(
    ways: &'a [Vec<Way>],
    order: &[usize],
    grid: &Grid,
    packing: Packing,
    goes_on: impl Fn(usize) -> bool,
) -> Laid<'a> {
    let (inner, gap) = (grid.inner, grid.gap);
    // The plate carries a border of `gap` cells so that a clearance painted around a part
    // at the edge has somewhere to land.
    let mut plate = Occupied::empty(inner.0 + 2 * gap, inner.1 + 2 * gap);
    let mut laid = Laid::default();
    for &index in order {
        let Some((way, at)) = fit(&ways[index], &plate, (inner, gap), (laid.pile, packing)) else {
            laid.left_out.push(index);
            if !goes_on(laid.left_out.len()) {
                break;
            }
            continue;
        };
        plate.paint(&way.part, gap, at.0.cast_signed(), at.1.cast_signed());
        laid.pile = (
            laid.pile.0.max(at.0 + way.part.mask.width()),
            laid.pile.1.max(at.1 + way.part.mask.height()),
        );
        laid.packed.push(Packed { index, way, at });
    }
    laid
}

/// Whichever of `ways` scores best where it fits, the first of equals, and its corner cell.
fn fit<'a>(
    ways: &'a [Way],
    plate: &Occupied,
    room: (Cells, usize),
    piling: (Cells, Packing),
) -> Option<(&'a Way, Cells)> {
    (ways.iter())
        .filter_map(|way| best_fit(&way.part, plate, room, piling).map(|fit| (way, fit)))
        .min_by_key(|(_, (_, score))| *score)
        .map(|(way, (at, _))| (way, at))
}

/// A cell, or a count of cells across and deep.
type Cells = (usize, usize);

/// How a place for a part ranks, least first: the area of the pile it leaves, then its row
/// and column.
type PileScore = (usize, usize, usize);

/// Of the leftmost free cell in each row, the one leaving the smallest pile, or by rows the
/// first; rows past the pile's top only grow it (`docs/design/arranging.md`).
fn best_fit(
    part: &Footprint,
    plate: &Occupied,
    (inner, gap): (Cells, usize),
    (pile, packing): (Cells, Packing),
) -> Option<(Cells, PileScore)> {
    let (width, height) = (part.mask.width(), part.mask.height());
    if width > inner.0 || height > inner.1 {
        return None;
    }
    let mut best: Option<(Cells, PileScore)> = None;
    for y in 0..=inner.1 - height {
        if y > pile.1 && best.is_some() {
            break;
        }
        let Some(x) = (0..=inner.0 - width)
            .find(|x| !plate.hits(part, (x + gap).cast_signed(), (y + gap).cast_signed()))
        else {
            continue;
        };
        let grown = ((x + width).max(pile.0), (y + height).max(pile.1));
        let score = (grown.0 * grown.1, y, x);
        if packing == Packing::Rows {
            return Some(((x, y), score));
        }
        if best.is_none_or(|(_, best)| score < best) {
            best = Some(((x, y), score));
        }
    }
    best
}

#[cfg(test)]
mod tests;
