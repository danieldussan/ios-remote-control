const EVERY = 10_000;

/**
 * Keeps the picture of one iPhone fresh while the page is visible.
 * No picture (204) or a failure keeps the last one. Returns the stop, which frees it.
 */
export function watchThumb(id: string, show: (url: string) => void): () => void {
  let url = '';
  let stopped = false;
  let loading = false;

  async function load() {
    if (loading || document.hidden) return;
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
    }
  }

  load();
  const timer = setInterval(load, EVERY);
  document.addEventListener('visibilitychange', load);
  return () => {
    stopped = true;
    clearInterval(timer);
    document.removeEventListener('visibilitychange', load);
    URL.revokeObjectURL(url);
  };
}
