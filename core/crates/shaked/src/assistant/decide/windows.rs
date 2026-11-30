//! A run too long for one state, read in windows that overlap, so the first steps a window asks
//! about have earlier steps to be compared with.

use std::ops::Range;

/// The part of a window that the one before it had too: a quarter, as in the experiment's
/// windows (50 of 200 steps).
const OVERLAP: usize = 4;

/// Some steps in a row, by their place in the run.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    /// The steps the state holds.
    pub shown: Range<usize>,
    /// The steps that are asked about: those no window before it holds. Windows start ever
    /// later, so each step is asked about in the window with the most steps before it.
    pub asked: Range<usize>,
}

/// The windows over steps of these `sizes`, each with at most `max` together (a larger step has
/// one of its own).
pub fn windows(sizes: &[usize], max: usize) -> Vec<Window> {
    let mut out: Vec<Window> = vec![];
    let (mut start, mut done) = (0, 0);
    while done < sizes.len() {
        let end = start + fitting(sizes[start..].iter(), max).max(1);
        if end > done {
            out.push(Window {
                shown: start..end,
                asked: done..end,
            });
            done = end;
        }
        let again = fitting(sizes[..end].iter().rev(), max / OVERLAP);
        start = (end - again).max(start + 1);
    }
    out
}

/// How many of `sizes`, from the first on, have at most `max` together.
fn fitting<'a>(sizes: impl Iterator<Item = &'a usize>, max: usize) -> usize {
    let mut total = 0;
    let fits = |size: &&usize| {
        total += **size;
        total <= max
    };
    sizes.take_while(fits).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_that_fits_is_one_window() {
        let all = Window {
            shown: 0..3,
            asked: 0..3,
        };
        assert_eq!(windows(&[10, 20, 70], 100), [all]);
        assert_eq!(windows(&[], 100), []);
    }

    /// Each step is asked about once, in the window that holds the most steps before it, and no
    /// window is over its size.
    #[test]
    fn each_step_is_asked_about_once_where_most_comes_before_it() {
        let sizes: Vec<usize> = (0..500).map(|i| 5 + (i * 7) % 23).collect();
        let all = windows(&sizes, 800);
        assert!(all.len() > 5);
        for (at, size) in sizes.iter().enumerate() {
            let asks: Vec<&Window> = all.iter().filter(|w| w.asked.contains(&at)).collect();
            assert_eq!(asks.len(), 1, "step {at} of {size}");
            let holds = all.iter().filter(|w| w.shown.contains(&at));
            let most = holds.map(|w| at - w.shown.start).max();
            assert_eq!(Some(at - asks[0].shown.start), most, "step {at}");
        }
        for w in &all {
            assert!(sizes[w.shown.clone()].iter().sum::<usize>() <= 800);
        }
        for pair in all.windows(2) {
            let shared: usize = sizes[pair[1].shown.start..pair[0].shown.end].iter().sum();
            assert!((170..=200).contains(&shared), "{shared}");
        }
    }

    /// A step larger than a window never stops the rest.
    #[test]
    fn a_huge_step_has_a_window_of_its_own() {
        let all = windows(&[10, 500, 10, 10], 100);
        let asked: Vec<usize> = all.iter().flat_map(|w| w.asked.clone()).collect();
        assert_eq!(asked, [0, 1, 2, 3]);
    }
}
