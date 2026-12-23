//! Home screen gaps: SpringBoard drops them on write, so they are noted and redone.
//!
//! A cell is its number in reading order: row * 4 + column. Names and order come
//! from the layout, so the screenshot only has to tell which cells are occupied.

use std::collections::HashMap;

use image::{GrayImage, imageops};
use plist::Value;

use crate::layout::{State, text};

/// Page -> icon identity -> cell.
pub type Cells = HashMap<usize, HashMap<String, usize>>;

#[derive(Debug, PartialEq, Eq)]
pub struct Move {
    pub page: usize,
    pub name: String,
    pub source: usize,
    pub target: usize,
}

const COLUMNS: usize = 4;
const ROWS: usize = 6;
// ponytail: fractions measured on a 6-row iPhone in portrait; another grid fails
// the occupancy check and the page is skipped. Calibrate here.
const FIRST_X: f64 = 0.153;
const STEP_X: f64 = 0.2305;
const FIRST_LABEL_Y: f64 = 0.1695;
const STEP_Y: f64 = 0.1161;
const ICON_ABOVE_LABEL: f64 = 0.054;
/// Half the width of the scored box, and its reach around the icon centre.
const BOX_HALF_WIDTH: f64 = 0.08;
const BOX_ABOVE: f64 = 0.033;
const BOX_BELOW: f64 = ICON_ABOVE_LABEL + 0.008;
/// The faintest icon must beat the busiest empty cell by this factor.
const CLEAR_RATIO: f64 = 1.5;
const SCORE_WIDTH: u32 = 591;
/// Mean luma step below which a box holds nothing.
const MIN_GRADIENT: f64 = 2.0;

pub fn key(icon: &Value) -> String {
    text(icon, "bundleIdentifier")
        .or_else(|| text(icon, "displayName"))
        .unwrap_or_default()
        .to_owned()
}

pub fn icon_center(cell: usize, (width, height): (u32, u32)) -> (i64, i64) {
    let (row, column) = ((cell / COLUMNS) as f64, (cell % COLUMNS) as f64);
    (
        ((FIRST_X + STEP_X * column) * f64::from(width)).round() as i64,
        ((FIRST_LABEL_Y + STEP_Y * row - ICON_ABOVE_LABEL) * f64::from(height)).round() as i64,
    )
}

/// Mean horizontal plus vertical luma step in the icon and label box of a cell.
fn score(image: &GrayImage, cell: usize) -> f64 {
    let (width, height) = image.dimensions();
    let (x, y) = icon_center(cell, (width, height));
    let at = |value: f64, max: u32| (value.max(0.0) as u32).min(max.saturating_sub(1));
    let half = BOX_HALF_WIDTH * f64::from(width);
    let left = at(x as f64 - half, width);
    let right = at(x as f64 + half, width);
    let top = at(y as f64 - BOX_ABOVE * f64::from(height), height);
    let bottom = at(y as f64 + BOX_BELOW * f64::from(height), height);
    let luma = |x, y| i32::from(image.get_pixel(x, y).0[0]);
    let mut sum = 0u64;
    for py in top..bottom {
        for px in left..right {
            let here = luma(px, py);
            sum += u64::from((luma(px + 1, py) - here).unsigned_abs())
                + u64::from((luma(px, py + 1) - here).unsigned_abs());
        }
    }
    let pixels = u64::from(right - left) * u64::from(bottom - top);
    sum as f64 / pixels.max(1) as f64
}

pub fn scores(image: &GrayImage) -> Vec<f64> {
    let (width, height) = image.dimensions();
    // At full size the icons barely beat the wallpaper (1.5x); reduced they do by 3x.
    let small = (width > SCORE_WIDTH).then(|| {
        let height = height * SCORE_WIDTH / width;
        imageops::resize(image, SCORE_WIDTH, height, imageops::FilterType::Triangle)
    });
    let image = small.as_ref().unwrap_or(image);
    (0..COLUMNS * ROWS).map(|c| score(image, c)).collect()
}

/// The `count` occupied cells in reading order, or `None` if any is in doubt.
pub fn occupied(image: &GrayImage, count: usize) -> Option<Vec<usize>> {
    let scores = scores(image);
    if count == 0 || count > scores.len() {
        return None;
    }
    let mut ranked: Vec<usize> = (0..scores.len()).collect();
    ranked.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    let faintest = scores[ranked[count - 1]];
    let busiest_empty = ranked.get(count).map_or(0.0, |&c| scores[c]);
    if faintest < MIN_GRADIENT || faintest < busiest_empty * CLEAR_RATIO {
        return None;
    }
    let mut cells = ranked[..count].to_vec();
    cells.sort_unstable();
    Some(cells)
}

/// Cell of every icon of a page: the i-th icon sits in the i-th occupied cell.
pub fn locate(page: &[Value], image: &GrayImage) -> Option<HashMap<String, usize>> {
    let cells = occupied(image, page.len())?;
    let found: HashMap<String, usize> = page.iter().map(key).zip(cells).collect();
    (found.len() == page.len()).then_some(found)
}

/// Orders `after` with the floating icons last and says where to drag each one.
pub fn plan(before: &State, after: &State, cells: &Cells) -> (State, Vec<Move>, Vec<String>) {
    let mut after = after.clone();
    let mut moves = Vec::new();
    let mut lost = Vec::new();
    let mut pages: Vec<_> = cells.iter().collect();
    pages.sort_by_key(|(n, _)| **n);
    for (&n, found) in pages {
        // Floating = had a gap before it: its cell is past its position in the list.
        let floating: HashMap<String, usize> = before[n]
            .iter()
            .enumerate()
            .filter_map(|(i, icon)| {
                let key = key(icon);
                let cell = *found.get(&key)?;
                (cell > i).then_some((key, cell))
            })
            .collect();
        after[n].sort_by_key(|icon| floating.get(&key(icon)).copied());
        // Back to front, so no icon is dropped onto one that has not moved yet.
        for source in (0..after[n].len()).rev() {
            let Some(&target) = floating.get(&key(&after[n][source])) else {
                continue;
            };
            if target == source {
                continue;
            }
            let name = text(&after[n][source], "displayName")
                .unwrap_or_default()
                .to_owned();
            if target < after[n].len() {
                lost.push(name); // New apps or folders already take that cell.
            } else {
                moves.push(Move {
                    page: n,
                    name,
                    source,
                    target,
                });
            }
        }
    }
    (after, moves, lost)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::tests::app;

    const SIZE: (u32, u32) = (591, 1280);

    /// Smooth wallpaper with a checkered square where each icon goes.
    fn home_screen(cells: &[usize]) -> GrayImage {
        let mut image = GrayImage::from_fn(SIZE.0, SIZE.1, |x, y| [(x / 8 + y / 16) as u8].into());
        for &cell in cells {
            let (cx, cy) = icon_center(cell, SIZE);
            for y in cy - 40..cy + 40 {
                for x in cx - 40..cx + 40 {
                    let light = (x / 6 + y / 6) % 2 == 0;
                    image.put_pixel(x as u32, y as u32, [if light { 230 } else { 30 }].into());
                }
            }
        }
        image
    }

    #[test]
    fn occupied_cells_are_read_from_the_picture() {
        let image = home_screen(&[0, 1, 20, 23]);
        assert_eq!(occupied(&image, 4), Some(vec![0, 1, 20, 23]));
        let page = [app("a"), app("b"), app("l"), app("r")];
        assert_eq!(locate(&page, &image).unwrap()["r"], 23);
        assert_eq!(icon_center(23, SIZE), (499, 891));
    }

    #[test]
    fn a_count_that_does_not_match_the_picture_is_never_guessed() {
        let image = home_screen(&[0, 1, 20, 23]);
        assert_eq!(occupied(&image, 3), None);
        assert_eq!(occupied(&image, 5), None);
        assert_eq!(occupied(&home_screen(&[]), 1), None);
    }

    #[test]
    fn floating_icons_go_last_and_return_to_their_cells() {
        let [a, b, left, right, new] = ["a", "b", "left", "right", "new"].map(app);
        let before = vec![
            vec![],
            vec![a.clone(), b.clone(), left.clone(), right.clone()],
        ];
        let changed = vec![
            vec![],
            vec![
                a.clone(),
                b.clone(),
                left.clone(),
                right.clone(),
                new.clone(),
            ],
        ];
        let found = [("a", 0), ("b", 1), ("left", 20), ("right", 23)]
            .map(|(k, c)| (k.to_owned(), c))
            .into();
        let (after, moves, lost) = plan(&before, &changed, &Cells::from([(1, found)]));
        assert_eq!(after[1], [a, b, new, left, right]);
        let moved: Vec<_> = moves
            .iter()
            .map(|m| (&*m.name, m.source, m.target))
            .collect();
        assert_eq!(moved, [("right", 4, 23), ("left", 3, 20)]);
        assert!(lost.is_empty());
    }

    #[test]
    fn an_icon_whose_cell_is_now_taken_is_reported() {
        let before = vec![vec![], vec![app("a"), app("x")]];
        let after = vec![vec![], vec![app("a"), app("b"), app("c"), app("x")]];
        let found = [("a", 0), ("x", 2)].map(|(k, c)| (k.to_owned(), c)).into();
        let (_, moves, lost) = plan(&before, &after, &Cells::from([(1, found)]));
        assert!(moves.is_empty());
        assert_eq!(lost, ["x"]);
    }

    /// Calibration on real captures (never commit them):
    /// `IOSRC_CAPTURE=page1.png cargo test capture_scores -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a capture of a home page"]
    fn capture_scores() {
        let path = std::env::var_os("IOSRC_CAPTURE").expect("IOSRC_CAPTURE");
        let image = image::open(path).expect("unreadable capture").to_luma8();
        for (row, line) in scores(&image).chunks(COLUMNS).enumerate() {
            println!("row {row}: {line:.1?}");
        }
    }
}
