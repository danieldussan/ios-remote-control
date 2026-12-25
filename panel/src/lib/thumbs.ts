const EVERY = 10_000;
/** The agent answers 204 while it takes the first picture. */
const SOON = 1000;

/** How long until the next request: it backs off while an iPhone gives no picture. */
export const nextWait = (has: boolean, last: number) => (has ? EVERY : Math.min(last * 2 || SOON, EVERY));

/**
 * Keeps the picture of one iPhone fresh while the page is visible.
 * No picture (204) or a failure keeps the last one. Returns the stop, which frees it.
 */
export function watchThumb(id: string, show: (url: string) => void): () => void {
  let url = '';
  let stopped = false;
  let loading = false;
  let wait = 0;
  let timer: ReturnType<typeof setTimeout>;

  async function load() {
    if (loading || document.hidden || stopped) return;
    clearTimeout(timer);
    loading = true;
    try {
      const r = await fetch(`/api/devices/${encodeURIComponent(id)}/thumb`);
      const blob = r.status === 200 ? await r.blob() : null;
      if (!blob || stopped) return;
      const old = url;
      url = URL.createObjectURL(blob);
      show(url);
      URL.revokeObjectURL(old);
    } catch {
      // The next one is seconds away.
    } finally {
      loading = false;
      wait = nextWait(!!url, wait);
      if (!stopped) timer = setTimeout(load, wait);
    }
  }

  load();
  document.addEventListener('visibilitychange', load);
  return () => {
    stopped = true;
    clearTimeout(timer);
    document.removeEventListener('visibilitychange', load);
    URL.revokeObjectURL(url);
  };
}
