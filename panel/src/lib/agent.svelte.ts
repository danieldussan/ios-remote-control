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
};
export type Secrets = { owner: boolean; bypass: boolean; unsaved?: number; pending?: { id: string; name: string } };
export type Account = { state: string; grace_until?: number; contact_url?: string; local?: boolean };
export type RemoteInfo = {
  tailscale: { dns_name: string; ip: string | null } | null;
  enabled: boolean;
  panel_url?: string;
  viewer_https_port: number;
  key: string;
  operator_hint: string;
};
export type Connection = { mode: 'usb' | 'network' | 'auto'; host: string | null; port: number; udid: string | null; name: string | null };
export type Peer = { name: string; ip: string; online: boolean };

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

  /** URL del visor: local en el mismo equipo; por HTTPS (tailscale serve) desde otro dispositivo. */
  viewerSrc(): string | null {
    const s = this.snap;
    if (!s.viewer_token || !s.viewer_port) return s.viewer_url ?? null;
    const base = this.isLocal ? `http://127.0.0.1:${s.viewer_port}` : `https://${location.hostname}:${this.remoteViewerPort}`;
    return `${base}/?t=${encodeURIComponent(s.viewer_token)}`;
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

const get = <T>(url: string) => fetch(url).then((r) => j<T>(r));
const send = <T>(url: string, body?: unknown, method = 'POST') =>
  fetch(url, { method, ...(body !== undefined && { headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) }) }).then((r) => j<T>(r));

export const api = {
  connection: () => get<Connection>('/api/connection'),
  setConnection: (c: { mode: string; host?: string | null; port?: number }) => send<Connection>('/api/connection', c, 'PUT'),
  peers: () => get<Peer[]>('/api/tailscale/peers'),
  pair: (host: string | null, port: number) => send<Connection>('/api/pair-network', { host, port }),
  mcp: () => get<{ command: string | null }>('/api/mcp'),
  remote: () => get<RemoteInfo>('/api/remote'),
  enableRemote: () => send<RemoteInfo>('/api/remote/enable'),
  disableRemote: () => send<RemoteInfo>('/api/remote/disable'),
  activate: () => send<unknown>('/api/activate'),
  restart: () => send<unknown>('/api/restart'),
  account: () => get<Account>('/api/account'),
  accountLogin: () => send<{ url: string }>('/api/account/login'),
  accountLogout: () => send<Account>('/api/account/logout'),
  accountCheck: () => send<Account>('/api/account/check'),
  secrets: () => get<{ names: string[] }>('/api/secrets'),
  saveSecret: (name: string, value: string) => send<unknown>(`/api/secrets/${encodeURIComponent(name)}`, { value }, 'PUT'),
  deleteSecret: (name: string) => send<unknown>(`/api/secrets/${encodeURIComponent(name)}`, undefined, 'DELETE')
};
