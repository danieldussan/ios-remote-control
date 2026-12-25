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

const isSize = (value) =>
  Array.isArray(value) && value.length === 2 && value.every((n) => Number.isInteger(n) && n > 0);

// The real screen size, or null. The agent knows it after any capture; before that the one
// remembered serves, and only then is a picture asked: it can be megabytes.
export async function screenSize(get, signal, store, key, decode = createImageBitmap) {
  const remember = (size) => {
    try {
      store.setItem(key, JSON.stringify(size));
    } catch {
      // It is asked again next time.
    }
    return size;
  };
  const remembered = () => {
    try {
      const size = JSON.parse(store.getItem(key));
      return isSize(size) ? size : null;
    } catch {
      return null;
    }
  };
  try {
    const info = await get("info", { signal });
    const known = info.ok && (await info.json()).screen;
    if (known) return remember(known);
    const stored = remembered();
    if (stored) return stored;
    const response = await get("still", { signal });
    if (!response.ok) return null;
    const image = await decode(await response.blob());
    const size = [image.width, image.height];
    image.close();
    return remember(size);
  } catch {
    // The picture works without it, padding included.
    return remembered();
  }
}
