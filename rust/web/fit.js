// What to take from a video frame and how big to draw it.

// The iPhone pads the stream on the right and at the bottom (1184x2576 for a 1170x2532 screen).
// The canvas is drawn at the size it is shown: left to shrink a full frame itself,
// WebView2 without a GPU blurs it.
export function fit(frame, screen, shownWidth, dpr) {
  let [width, height] = frame;
  if (screen) {
    const turned = screen[0] > screen[1] !== width > height;
    const [w, h] = turned ? [screen[1], screen[0]] : screen;
    width = Math.min(width, w);
    height = Math.min(height, h);
  }
  const target = Math.min(width, Math.round(shownWidth * dpr)) || width;
  return { source: [width, height], target: [target, Math.round((target * height) / width)] };
}
