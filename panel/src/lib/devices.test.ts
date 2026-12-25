import { deepEqual, equal } from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { DeviceState, Snapshot } from './agent.svelte';
import { connectionState, deviceName, hasList, pickDevice, viewerUrl } from './devices';
import { toView } from './view';

const golden: Snapshot = JSON.parse(readFileSync(new URL('../../../rust/tests/golden/status.json', import.meta.url), 'utf8'));
const [ana, fresh] = golden.devices!;

const viewOf = (device: DeviceState) =>
  toView({ online: true, authRequired: false, streamReady: !!viewerUrl(device, local), stage: golden.stage, account: golden.account, device });
const local = { isLocal: true, hostname: '127.0.0.1', remotePort: 8443 };
const at = (id: string, name: string | null, udid?: string): DeviceState => ({
  id,
  name,
  stage: 'streaming',
  video: true,
  ...(udid !== undefined && { device: { name: 'x', model: 'x', ios: '27.0', udid } })
});

test('the golden status gives the view of each iPhone', () => {
  equal(viewOf(ana).kind, 'stream');
  deepEqual(viewOf(fresh), { kind: 'status', title: 'no_device_t', detail: 'no_device_d', spinner: true });
});

test('the chosen iPhone falls back to the first when it is gone', () => {
  equal(pickDevice(golden.devices, fresh.id), fresh);
  equal(pickDevice(golden.devices, 'gone'), ana);
  equal(pickDevice(golden.devices, null), ana);
  equal(pickDevice(undefined, ana.id), undefined);
});

test('a missing name gets the fallback and repeated names the end of the UDID', () => {
  equal(deviceName(fresh, golden.devices!, 'New iPhone'), 'New iPhone');
  const twins = [at('aaaa1111', 'Ana', '0000-ABCD'), at('bbbb2222', 'Ana', '0000-WXYZ'), at('cccc3333', 'Bo')];
  deepEqual(
    twins.map((d) => deviceName(d, twins, 'New')),
    ['Ana · ABCD', 'Ana · WXYZ', 'Bo']
  );
  // Without a UDID in sight the id still tells them apart.
  const unnamed = [at('aaaa1111', null), at('bbbb2222', null)];
  deepEqual(
    unnamed.map((d) => deviceName(d, unnamed, 'New')),
    ['New · 1111', 'New · 2222']
  );
  // An empty UDID is no UDID.
  const blank = [at('aaaa1111', 'Ana', ''), at('bbbb2222', 'Ana', '')];
  deepEqual(
    blank.map((d) => deviceName(d, blank, 'New')),
    ['Ana · 1111', 'Ana · 2222']
  );
});

test('the viewer address is per iPhone, local or remote', () => {
  equal(viewerUrl(ana, local), 'http://127.0.0.1:8766/d/a1b2c3d4/?t=t1');
  equal(viewerUrl(ana, { isLocal: false, hostname: 'pc.tail.ts.net', remotePort: 8443 }), 'https://pc.tail.ts.net:8443/d/a1b2c3d4/?t=t1');
  equal(viewerUrl({ ...ana, viewer_token: 'a b&' }, local), 'http://127.0.0.1:8766/d/a1b2c3d4/?t=a%20b%26');
  equal(viewerUrl(fresh, local), null);
  equal(viewerUrl(undefined, local), null);
});

test('one iPhone has no list', () => {
  equal(hasList([ana]), false);
  equal(hasList(undefined), false);
  equal(hasList(golden.devices), true);
});

test('every stage has one of four connection words', () => {
  const state = (stage: string, st?: string) => connectionState({ stage, state: st });
  equal(state('streaming'), 'connected');
  equal(connectionState({ stage: 'streaming', link_down: true }), 'connecting');
  for (const s of ['connecting', 'reconnecting', 'starting', 'mounting', 'starting_viewer']) equal(state(s), 'connecting', s);
  equal(state('devmode', 'waiting'), 'connecting');
  equal(state('devmode', 'checking'), 'connecting');
  for (const s of ['not_trusted', 'ready', 'error', 'no_usbmuxd']) equal(state('devmode', s), 'attention', s);
  for (const s of ['error', 'unsupported']) equal(state(s), 'attention', s);
  equal(state('unreachable'), 'disconnected');
  equal(state('devmode', 'no_device'), 'disconnected');
});
