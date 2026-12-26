import { account } from './account';
import { common } from './common';
import { device } from './device';
import { secrets } from './secrets';
import { settings } from './settings';
import { shell } from './shell';
import { stats } from './stats';

export type Lang = 'es' | 'en' | 'pt';

/** One file per screen. */
export const parts = [common, account, device, secrets, settings, shell, stats];
export const T = { ...common, ...account, ...device, ...secrets, ...settings, ...shell, ...stats };

export type Key = keyof typeof T;

export function detectLang(): Lang {
  const l = (typeof navigator !== 'undefined' ? navigator.language : 'es').slice(0, 2);
  return l === 'en' || l === 'pt' ? l : 'es';
}

/** A text about one device: the texts say iPhone and iOS, an iPad has its own names. */
export const forDevice = (text: string, model?: string): string =>
  model?.startsWith('iPad') ? text.replaceAll('iPhone', 'iPad').replace(/\biOS\b/g, 'iPadOS') : text;

export const t = (lang: Lang, k: Key, model?: string): string => forDevice(T[k][lang], model);

/** Why automatic unlock is not offered on that model. */
export const unsupportedKey = (model?: string): Key => (model?.startsWith('iPad') ? 'unlock_unsupported' : 'unlock_unsupported_iphone');

export const isKey = (k: string): k is Key => Object.hasOwn(T, k);
