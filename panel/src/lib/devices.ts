import type { DeviceState } from './agent.svelte';

/** The chosen iPhone; the first one when it is gone. */
export const pickDevice = (devices: DeviceState[] | undefined, id: string | null): DeviceState | undefined =>
  devices?.find((d) => d.id === id) ?? devices?.[0];

/** `ProductType`; over the network only the vitals say it. */
export const modelOf = (device: DeviceState | undefined): string | undefined => device?.model ?? device?.device?.model;

/** With one iPhone the screen has no list. */
export const hasList = (devices: DeviceState[] | undefined): boolean => (devices?.length ?? 0) > 1;

/** Repeated names get the end of the UDID. A disconnected iPhone has none in sight, so the id stands in. */
export function deviceName(device: DeviceState, devices: DeviceState[], fallback: string): string {
  const name = device.name ?? fallback;
  const repeated = devices.some((d) => d.id !== device.id && (d.name ?? fallback) === name);
  return repeated ? `${name} · ${(device.device?.udid || device.id).slice(-4)}` : name;
}

export type ConnectionState = 'connected' | 'connecting' | 'attention' | 'disconnected';

export function connectionState({ stage, state, link_down }: { stage: string; state?: string; link_down?: boolean }): ConnectionState {
  if (stage === 'streaming') return link_down ? 'connecting' : 'connected';
  if (stage === 'unreachable' || (stage === 'devmode' && state === 'no_device')) return 'disconnected';
  if (stage === 'error' || stage === 'unsupported') return 'attention';
  if (stage === 'devmode' && ['not_trusted', 'ready', 'error', 'no_usbmuxd'].includes(state ?? '')) return 'attention';
  return 'connecting';
}

export type ViewerHost = { isLocal: boolean; hostname: string; remotePort: number };

/** Local on the same computer; over HTTPS (tailscale serve) from another device. */
export function viewerUrl(device: DeviceState | undefined, { isLocal, hostname, remotePort }: ViewerHost): string | null {
  if (!device) return null;
  if (!device.viewer_token || !device.viewer_port) return device.viewer_url ?? null;
  const base = isLocal ? `http://127.0.0.1:${device.viewer_port}` : `https://${hostname}:${remotePort}`;
  return `${base}/d/${device.id}/?t=${encodeURIComponent(device.viewer_token)}`;
}
