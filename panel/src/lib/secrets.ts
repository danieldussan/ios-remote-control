export const validName = (name: string): boolean => /^[A-Z][A-Z0-9_]{0,63}$/.test(name);

export const toName = (typed: string): string => typed.toUpperCase().replace(/[ -]/g, '_');

/** A decision for the desktop app, which cancels the navigation. Null outside the app: there is no nonce. */
export function orderUrl(kind: 'allow' | 'deny' | 'bypass' | 'attention', id: string | null, nonce: string | undefined): string | null {
  if (!nonce) return null;
  return `ares-connect://secret/${kind}${id ? `/${id}` : ''}?k=${nonce}`;
}

export const ownerNonce = (): string | undefined => (globalThis as { __aresOwner?: string }).__aresOwner;
