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
};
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

async function j<T>(res: Response): Promise<T> {
  if (res.status === 401) agent.authRequired = true;
  const body = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(body.detail ?? res.statusText);
  return body as T;
}

export const api = {
  connection: () => fetch('/api/connection').then((r) => j<Connection>(r)),
  setConnection: (c: { mode: string; host?: string | null; port?: number }) =>
    fetch('/api/connection', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify(c) }).then((r) => j<Connection>(r)),
  peers: () => fetch('/api/tailscale/peers').then((r) => j<Peer[]>(r)),
  pair: (host: string | null, port: number) =>
    fetch('/api/pair-network', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ host, port }) }).then((r) => j<Connection>(r)),
  remote: () => fetch('/api/remote').then((r) => j<RemoteInfo>(r)),
  enableRemote: () => fetch('/api/remote/enable', { method: 'POST' }).then((r) => j<RemoteInfo>(r)),
  disableRemote: () => fetch('/api/remote/disable', { method: 'POST' }).then((r) => j<RemoteInfo>(r)),
  activate: () => fetch('/api/activate', { method: 'POST' }),
  restart: () => fetch('/api/restart', { method: 'POST' })
};
