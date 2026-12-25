import type { DeviceState } from './agent.svelte';

export const steps = ['cable', 'trust', 'devmode', 'pairing', 'name'] as const;
export type WizardStep = (typeof steps)[number] | 'unsupported';

/** The step comes from what the status says, not from the clicks: a finished one is skipped. */
export function wizardStep(
  device: Pick<DeviceState, 'stage' | 'state'> | undefined,
  { paired, skipped }: { paired: boolean; skipped: boolean }
): WizardStep {
  switch (device?.stage) {
    case 'devmode':
      if (device.state === 'no_device' || device.state === 'no_usbmuxd') return 'cable';
      return device.state === 'not_trusted' ? 'trust' : 'devmode';
    case 'unsupported':
      return 'unsupported';
    case 'mounting':
    case 'starting_viewer':
    case 'streaming':
    case 'reconnecting':
    case 'error':
      return paired || skipped ? 'name' : 'pairing';
    default:
      return 'cable';
  }
}

/**
 * The iPhone being added: the remembered one, or else one still without a name, which covers the
 * unassigned entry that takes the cable by itself. Empty when there is one to add.
 */
export const pickTarget = (devices: DeviceState[], remembered: string): string =>
  (devices.find((d) => d.id === remembered) ?? devices.find((d) => d.name === null))?.id ?? '';
