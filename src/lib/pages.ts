/** Splits evenly: 16 strips with room for 12 become 8 and 8, not 12 and 4. */
export function paginate<T>(items: readonly T[], fits: number): T[][] {
  const pages = Math.max(1, Math.ceil(items.length / Math.max(1, fits)));
  const size = Math.ceil(items.length / pages);
  return Array.from({ length: pages }, (_, i) => items.slice(i * size, (i + 1) * size));
}
