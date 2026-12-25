const plain = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** Every word typed, in any order, without caring about accents or case. */
export function filterByLabel<T extends { label: string }>(items: T[], query: string): T[] {
  const words = plain(query).split(/\s+/).filter(Boolean);
  return items.filter((item) => words.every((w) => plain(item.label).includes(w)));
}
