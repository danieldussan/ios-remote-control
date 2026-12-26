import type { Key } from './i18n';

/** The agent's error codes for `/api/devices`. `limit` has its own text with the number. */
export const deviceErrors: Record<string, Key> = { unknown_device: 'err_unknown_device', duplicate: 'err_duplicate', bad_name: 'err_bad_name', bad_connection: 'err_bad_connection', unlock_required: 'complete_prompts_needs', unsupported_model: 'err_unsupported_model', not_connected: 'err_not_connected' };

const unlockCodes = ['locked', 'unlock_failed', 'no_keypad', 'lock_unknown', 'person_control', 'ai_busy', 'not_connected', 'unsupported_model', 'capture_stalled'] as const;

/** The message of a failed lock, unlock or screenshot. */
export function actionError(code: string | null | undefined): Key {
  const known = unlockCodes.find((c) => c === code);
  return known ? `err_${known}` : 'action_failed';
}
