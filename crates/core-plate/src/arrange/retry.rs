//! Packing again in other orders and turns where a model was left out (ADR 0526).

use std::sync::atomic::{AtomicUsize, Ordering};

use core_geometry::{FastMap, FastSet, scattered};
use rayon::prelude::*;

use super::{
    ArrangeSettings, Arranged, Cells, Grid, Laid, Packing, PlateArea, Way, largest_first, lay,
    ways_of,
};
use crate::mask::{Footprint, Mask};

/// The most orders tried; past it a plate with room is nearly always filled already.
const MOST_TRIES: usize = 64;

/// What all tries together may cost, in models times plate cells, which a try's time follows;
/// a count rather than a clock, so that every machine lays the same plate.
const MOST_WORK: usize = 8_000_000;

/// `best`, or a packing flush with the edge that leaves fewer of `footprints` out: near orders
/// of largest first and all four turns, the first of the fewest left out.
pub(super) fn retried(
    footprints: &[Footprint],
    area: PlateArea,
    settings: &ArrangeSettings,
    best: Arranged,
) -> Arranged {
    let Some(grid) = Grid::of(area, &settings.flush()) else {
        return best;
    };
    let (fitting, too_big): (Vec<usize>, Vec<usize>) =
        (0..footprints.len()).partition(|index| fits_alone(&footprints[*index], grid.inner));
    let to_beat = best.left_out.len().saturating_sub(too_big.len());
    let count = tries(fitting.len(), grid.inner);
    if to_beat == 0 || count == 0 {
        return best;
    }
    let orders = orders(footprints, &fitting, count);
    let mut ways: Vec<Vec<Way>> = footprints.iter().map(|_| Vec::new()).collect();
    for &index in &fitting {
        ways[index] = ways_of(&footprints[index], 3);
    }
    let Some(mut laid) = fewest_left_out(&ways, &orders, &grid, to_beat) else {
        return best;
    };
    laid.left_out.extend(too_big);
    grid.arranged(laid, footprints)
}

/// Whether an empty plate `inner` cells across holds `footprint`, turned a quarter or not.
fn fits_alone(footprint: &Footprint, inner: Cells) -> bool {
    let (width, height) = (footprint.mask.width(), footprint.mask.height());
    width.max(height) <= inner.0.max(inner.1) && width.min(height) <= inner.0.min(inner.1)
}

/// How many orders of `models` a plate `inner` cells across is worth.
fn tries(models: usize, inner: Cells) -> usize {
    let work = models.saturating_mul(inner.0).saturating_mul(inner.1);
    (MOST_WORK / work.max(1)).min(MOST_TRIES)
}

/// The packing by the first of `orders` to leave the fewest out, if under `to_beat`.
fn fewest_left_out<'a>(
    ways: &'a [Vec<Way>],
    orders: &[Vec<usize>],
    grid: &Grid,
    to_beat: usize,
) -> Option<Laid<'a>> {
    // Ranks by count left out, then by order, so what threads finish first changes nothing.
    let bar = AtomicUsize::new(to_beat * orders.len());
    (orders.par_iter().enumerate())
        .filter_map(|(at, order)| {
            let rank = |left_out: usize| left_out * orders.len() + at;
            let may_win = |left_out| rank(left_out) < bar.load(Ordering::Relaxed);
            if !may_win(0) {
                return None;
            }
            let laid = lay(ways, order, grid, Packing::Pile, may_win);
            let left_out = laid.left_out.len();
            may_win(left_out).then(|| {
                bar.fetch_min(rank(left_out), Ordering::Relaxed);
                (rank(left_out), laid)
            })
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, laid)| laid)
}

/// Up to `count` orders of `indices`, largest first and then orders near it, always the same;
/// one that only swaps models of one shape is dropped.
fn orders(footprints: &[Footprint], indices: &[usize], count: usize) -> Vec<Vec<usize>> {
    let largest = largest_first(footprints, indices.to_vec());
    let mut shapes: FastMap<(&Mask, Option<&Mask>), usize> = FastMap::default();
    let mut shape_of = vec![0; footprints.len()];
    for &index in &largest {
        let footprint = &footprints[index];
        let next = shapes.len();
        shape_of[index] =
            *(shapes.entry((&footprint.mask, footprint.supports.as_ref()))).or_insert(next);
    }
    let mut seen: FastSet<Vec<usize>> = FastSet::default();
    (0..count)
        .map(|number| near_order(&largest, number))
        .filter(|order| seen.insert(order.iter().map(|index| shape_of[*index]).collect()))
        .collect()
}

/// Order `number` near `largest`, which is order 0: each next model is the first of those left
/// but for a few skipped, each one more with odds 11/16 (`docs/design/arranging.md`).
fn near_order(largest: &[usize], number: usize) -> Vec<usize> {
    let mut left = largest.to_vec();
    if number == 0 {
        return left;
    }
    (0..largest.len())
        .map(|step| {
            let bits = scattered((number as u64) << 32 | step as u64);
            let skipped = (0..16)
                .take_while(|nibble| (bits >> (4 * nibble)) & 0xF >= 5)
                .count();
            left.remove(skipped % left.len())
        })
        .collect()
}

#[cfg(test)]
mod tests;
