//! Reads which home screen cells are occupied and drags the icons back to theirs.

use std::time::Duration;

use anyhow::{Context, bail};
use image::{GrayImage, imageops};
use tokio::time::sleep;

use super::Phone;
use crate::{
    gaps::{self, Cells, Move},
    layout::{State, text},
    screen::{self, Size},
};

/// Mean luma difference under which two captures show the same page.
const SAME_PAGE: f64 = 2.0;

/// Off until the occupancy check has been tuned on captures of the real iPhone.
pub(super) fn enabled() -> bool {
    std::env::var_os("IOSRC_RESTORE_GAPS").is_some_and(|v| v == "1")
}

/// The icon area only: the clock above it changes on its own.
fn icon_area(image: &GrayImage) -> GrayImage {
    let (width, height) = image.dimensions();
    imageops::crop_imm(image, 0, height * 8 / 100, width, height * 70 / 100).to_image()
}

fn same_page(a: &GrayImage, b: &GrayImage) -> bool {
    let (a, b) = (icon_area(a), icon_area(b));
    if a.dimensions() != b.dimensions() {
        return false;
    }
    let difference: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    (difference as f64) < SAME_PAGE * a.len().max(1) as f64
}

impl Phone {
    async fn picture(&self) -> anyhow::Result<GrayImage> {
        // Whole: pages are told apart by their pixels.
        let capture = self.screenshot(true).await?;
        Ok(image::load_from_memory(&capture)
            .context("unreadable screenshot")?
            .to_luma8())
    }

    async fn drag(
        &self,
        size: Size,
        from: (i64, i64),
        to: (i64, i64),
        [duration, hold, hold_end]: [f64; 3],
    ) -> anyhow::Result<()> {
        let seconds = Duration::from_secs_f64;
        self.swipe(
            screen::to_hid(from, size)?,
            screen::to_hid(to, size)?,
            seconds(duration),
            seconds(hold),
            seconds(hold_end),
        )
        .await
    }

    async fn go_to_page(&self, size: Size, number: usize) -> anyhow::Result<()> {
        // The first press leaves the app or edit mode, the second goes to page 1.
        for _ in 0..2 {
            self.press_button("home").await?;
        }
        let (width, height) = (i64::from(size.0), i64::from(size.1));
        for _ in 1..number {
            let from = (width * 85 / 100, height / 2);
            let to = (width * 12 / 100, height / 2);
            self.drag(size, from, to, [0.3, 0.0, 0.0]).await?;
            sleep(Duration::from_millis(800)).await;
        }
        Ok(())
    }

    /// Cells per page, and the pages that could not be read.
    pub(super) async fn read_cells(&self, state: &State) -> anyhow::Result<(Cells, Vec<usize>)> {
        let mut cells = Cells::new();
        let mut skipped = Vec::new();
        let mut seen: Vec<GrayImage> = Vec::new();
        let size = self.picture().await?.dimensions();
        for (n, page) in state.iter().enumerate().skip(1) {
            // A widget takes several cells and has no name.
            if page.is_empty() || page.iter().any(|i| text(i, "displayName").is_none()) {
                skipped.push(n);
                continue;
            }
            self.go_to_page(size, n).await?;
            let picture = self.picture().await?;
            // A lost swipe leaves an earlier page on screen.
            let lost = seen.iter().any(|earlier| same_page(earlier, &picture));
            match gaps::locate(page, &picture).filter(|_| !lost) {
                Some(found) => {
                    cells.insert(n, found);
                }
                None => skipped.push(n),
            }
            seen.push(picture);
        }
        Ok((cells, skipped))
    }

    pub(super) async fn restore(&self, state: &State, moves: &[Move]) -> anyhow::Result<()> {
        if moves.is_empty() {
            return Ok(());
        }
        let size = self.picture().await?.dimensions();
        let mut page = 0;
        for step in moves {
            if step.page != page {
                // iOS removes empty pages, which shifts the ones after them.
                let on_device = state[..=step.page]
                    .iter()
                    .skip(1)
                    .filter(|p| !p.is_empty())
                    .count();
                self.go_to_page(size, on_device).await?;
                let count = state[step.page].len();
                let found = gaps::occupied(&self.picture().await?, count);
                if found != Some((0..count).collect()) {
                    self.press_button("home").await?;
                    bail!("la pagina {} no se ve como se esperaba", step.page);
                }
                // A long press on the free target cell enters edit mode.
                let empty = gaps::icon_center(step.target, size);
                self.drag(size, empty, empty, [0.05, 2.5, 0.0]).await?;
                sleep(Duration::from_secs(1)).await;
                page = step.page;
            }
            let from = gaps::icon_center(step.source, size);
            let to = gaps::icon_center(step.target, size);
            self.drag(size, from, to, [1.5, 1.0, 0.5]).await?;
            sleep(Duration::from_secs(1)).await;
        }
        self.press_button("home").await
    }
}
