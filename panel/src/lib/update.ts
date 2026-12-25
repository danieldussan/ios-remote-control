export type CheckResult = 'current' | 'available' | 'failed';

/** `detail` is what the desktop app sends with `ares:update-checked`. */
export const checkResult = (detail: unknown, found: boolean): CheckResult => (detail !== 'ok' ? 'failed' : found ? 'available' : 'current');
