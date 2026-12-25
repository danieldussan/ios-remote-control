import { viewerUrl } from './devices';

export type Device = { name: string; model: string; ios: string; udid: string };
export type Snapshot = {
  stage: string;
  state?: string;
  phase?: string | null;
  device?: Device | null;
  detail?: string;
  viewer_url?: string;
  mode?: string;
  viewer_port?: number;
  viewer_token?: string;
  account?: Account;
  /** Absent on an older agent. */
  secrets?: Secrets;
  /** `stage` is `multiple` with several: each one carries its own. */
  devices?: DeviceState[];
};
export type DeviceState = Omit<Snapshot, 'account' | 'secrets' | 'devices'> & {
  id: string;
  name: string | null;
  video: boolean;
  busy?: 'ai' | 'person';
  /** The fields below are absent on an older agent. */
  ios?: string;
  battery?: number;
  charging?: boolean;
  locked?: boolean;
  auto_unlock?: boolean;
  /** Absent in an older agent. */
  complete_prompts?: boolean;
  unlock_failed?: boolean;
  /** Streaming, but the link is being opened again. */
  link_down?: boolean;
  /** Absent in an older agent: there is no switch then. */
  data_saver?: boolean;
  model?: string;
  /** False for an iPad whose lock screen is not handled. */
  unlock_supported?: boolean;
  /** Milliseconds since the epoch. */
  last_activity?: number;
};
export type Secrets = { owner: boolean; bypass: boolean; unsaved?: number; pending?: { id: string; name: string; device?: string; device_name?: string | null } };
export type Account = { state: string; grace_until?: number; contact_url?: string; local?: boolean };
export type RemoteInfo = {
  tailscale: { dns_name: string; ip: string | null } | null;
  enabled: boolean;
  panel_url?: string;
  viewer_https_port: number;
  key: string;
  operator_hint: string;
};
export type DeviceConfig = { id: string; name: string | null; udid: string | null; mode: 'usb' | 'network' | 'auto'; host: string | null; port: number; paired: boolean };
export type DeviceList = { devices: DeviceConfig[]; found: { udid: string; name: string | null }[]; limit: number };
export type Peer = { name: string; ip: string; online: boolean };
/** Bytes received from the iPhone in one step; `down`: cut at some moment of it. */
export type StatsPoint = { video: number; captures: number; rest: number; down: boolean };
export type StatsEvent = { at: number } & (
  | { kind: 'connected'; link: 'usb' | 'network' | 'replay' }
  | { kind: 'reconnected'; seconds: number }
  | { kind: 'capture_failed'; reason: 'stalled' | 'link' | 'refused' }
  | { kind: 'dropped' | 'unreachable' | 'input_lost' }
);
/** `null` is unknown, never 0. */
export type Stats = {
  now: number;
  minutes: number;
  step: number;
  /** Oldest first; `null`: not measured yet. */
  points: (StatsPoint | null)[];
  link: {
    route: 'usb' | 'network' | 'replay' | null;
    path: { kind: 'direct' | 'relay'; relay: string | null } | null;
    latency_ms: number | null;
    connected_at: number | null;
    last_contact: number | null;
  };
  video: { state: 'live' | 'idle' | 'off'; fps: number; codec: 'hevc' | 'h264' | null; screen: [number, number] | null; light: boolean };
  captures: { typical_ms: number | null; typical_bytes: number | null; failed: number; total: number };
  inputs: { lost: number };
  events: StatsEvent[];
};

class Agent {
  snap = $state<Snapshot>({ stage: 'connecting_agent' });
  online = $state(false);
  authRequired = $state(false);
  remoteViewerPort = $state(8443);
  private ws?: WebSocket;
  private stopped = false;

  readonly isLocal = ['127.0.0.1', 'localhost', '[::1]'].includes(location.hostname);

  async start() {
    this.stopped = false;
    try {
      const r = await fetch('/api/auth/check');
      if (r.status === 401) {
        this.authRequired = true;
        return;
      }
    } catch {
      setTimeout(() => this.start(), 1500);
      return;
    }
    this.authRequired = false;
    if (!this.isLocal) api.remote().then((r) => (this.remoteViewerPort = r.viewer_https_port)).catch(() => {});
    this.open();
  }

  async login(key: string): Promise<boolean> {
    const r = await fetch('/api/auth/login', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ key }) });
    if (!r.ok) return false;
    await this.start();
    return true;
  }

  viewerSrc(device: DeviceState | undefined): string | null {
    return viewerUrl(device, { isLocal: this.isLocal, hostname: location.hostname, remotePort: this.remoteViewerPort });
  }

  stop() {
    this.stopped = true;
    this.ws?.close();
  }

  private open() {
    const proto = location.protocol === 'https:' ? 'wss' : 'ws';
    const ws = new WebSocket(`${proto}://${location.host}/ws`);
    this.ws = ws;
    ws.onmessage = (e) => {
      this.online = true;
      this.snap = JSON.parse(e.data);
    };
    ws.onclose = () => {
      this.online = false;
      if (!this.stopped) setTimeout(() => this.start(), 1500);
    };
  }
}

export const agent = new Agent();

/** `message` is the agent's own text: show it only as technical detail. */
export class ApiError extends Error {
  constructor(
    message: string,
    readonly code?: string
  ) {
    super(message);
  }
}

async function j<T>(res: Response): Promise<T> {
  if (res.status === 401) agent.authRequired = true;
  const body = await res.json().catch(() => ({}));
  if (!res.ok) throw new ApiError(body.detail ?? res.statusText, body.code);
  return body as T;
}

const get = <T>(url: string, signal?: AbortSignal) => fetch(url, { signal }).then((r) => j<T>(r));
const send = <T>(url: string, body?: unknown, method = 'POST') =>
  fetch(url, { method, ...(body !== undefined && { headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) }) }).then((r) => j<T>(r));

const device = (id: string, path = '') => `/api/devices/${encodeURIComponent(id)}${path}`;

export const api = {
  devices: () => get<DeviceList>('/api/devices'),
  stats: (id: string, minutes: number, signal?: AbortSignal) => get<Stats>(device(id, `/stats?minutes=${minutes}`), signal),
  addDevice: (udid: string) => send<DeviceConfig>('/api/devices', { udid }),
  renameDevice: (id: string, name: string) => send<DeviceConfig>(device(id), { name }, 'PATCH'),
  removeDevice: (id: string) => send<{ ok: true; pin_left?: boolean }>(device(id), undefined, 'DELETE'),
  setConnection: (id: string, c: { mode: string; host?: string | null; port?: number }) => send<DeviceConfig>(device(id, '/connection'), c, 'PUT'),
  peers: () => get<Peer[]>('/api/tailscale/peers'),
  pair: (id: string, host: string | null, port: number) => send<DeviceConfig>(device(id, '/pair'), { host, port }),
  mcp: () => get<{ command: string | null }>('/api/mcp'),
  remote: () => get<RemoteInfo>('/api/remote'),
  enableRemote: () => send<RemoteInfo>('/api/remote/enable'),
  disableRemote: () => send<RemoteInfo>('/api/remote/disable'),
  activate: (id: string) => send<unknown>(device(id, '/activate')),
  restart: (id: string) => send<unknown>(device(id, '/restart')),
  account: () => get<Account>('/api/account'),
  accountLogin: () => send<{ url: string }>('/api/account/login'),
  accountLogout: () => send<Account>('/api/account/logout'),
  accountCheck: () => send<Account>('/api/account/check'),
  secrets: () => get<{ names: string[] }>('/api/secrets'),
  saveSecret: (name: string, value: string) => send<unknown>(`/api/secrets/${encodeURIComponent(name)}`, { value }, 'PUT'),
  deleteSecret: (name: string) => send<unknown>(`/api/secrets/${encodeURIComponent(name)}`, undefined, 'DELETE'),
  setUnlock: (id: string, unlock: { enabled: true; pin: string } | { enabled: false }) => send<unknown>(device(id, '/unlock'), unlock, 'PUT'),
  setPrompts: (id: string, enabled: boolean) => send<unknown>(device(id, '/prompts'), { enabled }, 'PUT'),
  setDataSaver: (id: string, enabled: boolean) => send<unknown>(device(id, '/data-saver'), { enabled }, 'PUT'),
  typeSecret: (name: string, id: string) =>
    fetch('/api/secret/type', { method: 'POST', headers: { 'content-type': 'application/json', 'x-ares-actor': 'person' }, body: JSON.stringify({ name, device: id }) }).then((r) => j<{ pasted?: boolean }>(r)),
  version: () => get<{ version: string }>('/api/version'),
  settings: () => get<{ keep_activity: boolean }>('/api/settings'),
  setSettings: (keep_activity: boolean) => send<unknown>('/api/settings', { keep_activity }, 'PUT'),
  lock: (id: string) => send<unknown>(device(id, '/lock'), {}),
  // The header says a person asked, not the AI.
  unlock: (id: string) =>
    fetch(device(id, '/unlock'), { method: 'POST', headers: { 'content-type': 'application/json', 'x-ares-actor': 'person' }, body: '{}' }).then((r) => j<unknown>(r)),
  screenshot: async (id: string) => {
    const r = await fetch(device(id, '/screenshot'));
    if (!r.ok) await j(r);
    return r.blob();
  }
};
