/** Small per-computer conveniences. Losing them must never break anything. */

export function recall(key: string): string | undefined {
  try {
    return localStorage.getItem(`sidestage.${key}`) ?? undefined;
  } catch {
    return undefined;
  }
}

export function remember(key: string, value: string) {
  try {
    localStorage.setItem(`sidestage.${key}`, value);
  } catch {
    // Storage is unavailable. Carry on without it.
  }
}
