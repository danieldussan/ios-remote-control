import type { Secrets } from './agent.svelte';

export const validName = (name: string): boolean => /^[A-Z][A-Z0-9_]{0,63}$/.test(name);

export const toName = (typed: string): string => typed.toUpperCase().replace(/[ -]/g, '_');

/** A decision for the desktop app, which cancels the navigation. Null outside the app: there is no nonce. */
export function orderUrl(kind: 'allow' | 'deny' | 'bypass' | 'attention', id: string | null, nonce: string | undefined): string | null {
  if (!nonce) return null;
  return `ares-connect://secret/${kind}${id ? `/${id}` : ''}?k=${nonce}`;
}

/** What the top notice says. Its button always turns the bypass off: for `unsaved` that is the retry. */
export function bypassNotice(secrets: Secrets | undefined) {
  if (secrets?.unsaved) return { text: 'bypass_unsaved', action: 'retry' } as const;
  return secrets?.bypass ? ({ text: 'bypass_active', action: 'bypass_off' } as const) : null;
}

/** The switch "ask for approval" is the bypass, inverted. */
export const asksApproval = (secrets: Secrets): boolean => !secrets.bypass;
export const bypassFor = (ask: boolean): 'on' | 'off' => (ask ? 'off' : 'on');

export const ownerNonce = (): string | undefined => (globalThis as { __aresOwner?: string }).__aresOwner;
