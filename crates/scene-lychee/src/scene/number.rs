//! The numbers a scene is read by, each a size, a place or an angle.

use core_geometry::Scalar;
use serde::{Deserialize, Deserializer};

/// Farther than any place on a printer, as for the vertices of every other file read.
const FARTHEST: Scalar = 1e7;

/// Whether `number` is one a model can be placed or sized by: neither none nor out of all reach.
pub(crate) fn is_within_reach(number: Scalar) -> bool {
    number.abs() <= FARTHEST
}

/// A number of a scene within reach; one that is not is refused with the scene.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(try_from = "Scalar")]
pub(super) struct Number(Scalar);

impl TryFrom<Scalar> for Number {
    type Error = String;

    fn try_from(number: Scalar) -> Result<Self, String> {
        (is_within_reach(number).then_some(Self(number)))
            .ok_or_else(|| format!("{number} is no size, place or angle"))
    }
}

impl From<Number> for Scalar {
    fn from(number: Number) -> Self {
        number.0
    }
}

/// Reads a [`Number`] straight into a field.
pub(super) fn within_reach<'de, D: Deserializer<'de>>(source: D) -> Result<Scalar, D::Error> {
    Number::deserialize(source).map(Scalar::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_that_is_none_or_too_far_off_is_refused() {
        let read = |number: f64| {
            let bytes = rmp_serde::to_vec(&number).expect("a number encodes");
            rmp_serde::from_slice::<Number>(&bytes).map(Scalar::from)
        };
        assert_eq!(read(-2.5).expect("a size"), -2.5);
        for none in [f64::NAN, f64::NEG_INFINITY, 1e39, 5e7] {
            assert!(read(none).is_err(), "{none}");
        }
    }
}
