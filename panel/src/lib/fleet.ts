import type { DeviceState } from './agent.svelte';
import { connectionState, type ConnectionState } from './devices';

export type TileState = ConnectionState | 'locked' | 'ai';
export type TileAction = 'shot' | 'lock' | 'unlock' | 'retry';

/** One word per iPhone, the most pressing one first. An absent `locked` is unknown, so it says nothing. */
export function tileState(device: DeviceState, online: boolean): TileState {
  if (!online) return 'disconnected';
  const link = connectionState(device);
  if (link === 'disconnected' || link === 'attention') return link;
  if (device.locked === true) return 'locked';
  if (link === 'connecting') return link;
  return device.busy === 'ai' ? 'ai' : 'connected';
}

export function tileActions(device: DeviceState, state: TileState): TileAction[] {
  switch (state) {
    case 'disconnected':
    case 'attention':
      return ['retry'];
    case 'locked':
      // A second try after a failure would cost the iPhone another attempt.
      return device.auto_unlock && !device.unlock_failed && device.unlock_supported !== false ? ['unlock'] : [];
    case 'connecting':
      return [];
    default:
      return ['shot', 'lock'];
  }
}

/** Nothing added yet: at most the entry that waits to take the first cabled iPhone. */
export const noIphones = (devices: DeviceState[]): boolean =>
  devices.length === 0 ||
  (devices.length === 1 && devices[0].name === null && !devices[0].device && devices[0].state === 'no_device');
