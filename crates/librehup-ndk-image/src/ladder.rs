// SPDX-License-Identifier: GPL-3.0-only
use std::iter::successors;
use std::num::NonZeroU32;

fn sides(largest: u32, smallest: NonZeroU32) -> impl Iterator<Item = NonZeroU32> {
    successors(NonZeroU32::new(largest), |side| {
        NonZeroU32::new(side.get() - side.get().div_ceil(4))
    })
    .take_while(move |side| *side >= smallest)
}

pub(crate) fn largest_fitting<E>(
    largest: u32,
    smallest: NonZeroU32,
    budget: usize,
    mut encode: impl FnMut(NonZeroU32) -> Result<Vec<u8>, E>,
) -> Result<Option<Vec<u8>>, E> {
    for side in sides(largest, smallest) {
        let bytes = encode(side)?;
        if bytes.len() <= budget {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::num::NonZeroU32;

    use super::{largest_fitting, sides};

    const ONE: NonZeroU32 = NonZeroU32::MIN;

    fn picture(side: u32) -> Vec<u8> {
        vec![0; usize::try_from(side * side).unwrap_or(usize::MAX)]
    }

    fn pixels(count: u32) -> NonZeroU32 {
        NonZeroU32::new(count).unwrap_or_else(|| panic!("a test side is zero"))
    }

    #[test]
    fn each_side_is_three_quarters_of_the_one_before() {
        let sides: Vec<u32> = sides(8, ONE).map(NonZeroU32::get).collect();

        assert_eq!(sides, [8, 6, 4, 3, 2, 1]);
    }

    #[test]
    fn no_side_is_smaller_than_the_smallest() {
        let sides: Vec<u32> = sides(720, pixels(48)).map(NonZeroU32::get).collect();

        assert_eq!(sides, [720, 540, 405, 303, 227, 170, 127, 95, 71, 53]);
    }

    #[test]
    fn a_largest_side_below_the_smallest_leaves_nothing_to_try() {
        assert_eq!(sides(0, ONE).count(), 0);
        assert_eq!(sides(47, pixels(48)).count(), 0);
    }

    #[test]
    fn the_search_stops_at_the_first_side_that_fits() {
        let mut tried = Vec::new();

        let found = largest_fitting(8, ONE, 40, |side| {
            tried.push(side.get());
            Ok::<_, Infallible>(picture(side.get()))
        });

        assert_eq!(found, Ok(Some(picture(6))));
        assert_eq!(tried, [8, 6]);
    }

    #[test]
    fn the_largest_side_is_used_when_it_fits() {
        let found = largest_fitting(8, ONE, 64, |side| Ok::<_, Infallible>(picture(side.get())));

        assert_eq!(found, Ok(Some(picture(8))));
    }

    #[test]
    fn nothing_is_found_when_no_side_down_to_the_smallest_fits() {
        let mut tried = Vec::new();

        let found = largest_fitting(8, pixels(3), 0, |side| {
            tried.push(side.get());
            Ok::<_, Infallible>(picture(side.get()))
        });

        assert_eq!(found, Ok(None));
        assert_eq!(tried, [8, 6, 4, 3]);
    }

    #[test]
    fn a_failure_ends_the_search() {
        let mut tried = Vec::new();

        let found = largest_fitting(8, ONE, 0, |side| {
            tried.push(side.get());
            if side.get() == 6 {
                Err("cannot encode")
            } else {
                Ok(picture(side.get()))
            }
        });

        assert_eq!(found, Err("cannot encode"));
        assert_eq!(tried, [8, 6]);
    }
}
