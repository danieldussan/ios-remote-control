import type { Key } from './i18n';

/** The agent's error codes for `/api/devices`. `limit` has its own text with the number. */
export const deviceErrors: Record<string, Key> = { unknown_device: 'err_unknown_device', duplicate: 'err_duplicate', bad_name: 'err_bad_name', bad_connection: 'err_bad_connection' };
