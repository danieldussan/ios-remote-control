import { t, type Lang } from './i18n';

/** `until` comes in seconds. */
export const graceText = (lang: Lang, until: number) =>
  t(lang, 'grace').replace('{date}', new Date(until * 1000).toLocaleString(lang, { dateStyle: 'medium', timeStyle: 'short' }));
