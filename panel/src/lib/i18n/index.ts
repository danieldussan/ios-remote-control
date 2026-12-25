import { account } from './account';
import { common } from './common';
import { device } from './device';
import { secrets } from './secrets';
import { settings } from './settings';
import { shell } from './shell';

export type Lang = 'es' | 'en' | 'pt';

/** One file per screen. */
export const parts = [common, account, device, secrets, settings, shell];
export const T = { ...common, ...account, ...device, ...secrets, ...settings, ...shell };

export type Key = keyof typeof T;

export function detectLang(): Lang {
  const l = (typeof navigator !== 'undefined' ? navigator.language : 'es').slice(0, 2);
  return l === 'en' || l === 'pt' ? l : 'es';
}

export const t = (lang: Lang, k: Key): string => T[k][lang];

export const isKey = (k: string): k is Key => Object.hasOwn(T, k);
