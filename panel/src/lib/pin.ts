/** iOS passcodes the agent can type: 4 or 6 digits. */
export const validPin = (pin: string): boolean => /^(\d{4}|\d{6})$/.test(pin);

/** Typed twice, because a wrong one costs the only attempt. */
export function pinProblem(pin: string, again: string): 'format' | 'mismatch' | null {
  if (!validPin(pin)) return 'format';
  return pin === again ? null : 'mismatch';
}
