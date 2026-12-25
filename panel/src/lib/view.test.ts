import { deepEqual, equal, ok } from 'node:assert/strict';
import { test } from 'node:test';
import { isKey } from './i18n';
import { toView, type ViewInput } from './view';

type Snap = NonNullable<ViewInput['device']> & { account?: ViewInput['account'] };
const at = ({ account, ...device }: Snap, extra: Partial<ViewInput> = {}) =>
  toView({ online: true, authRequired: false, streamReady: true, stage: device.stage, device, account, ...extra });

test('the access key screen wins over everything', () => {
  equal(at({ stage: 'account' }, { authRequired: true, online: false }).kind, 'key');
});

test('without the agent there is a waiting card', () => {
  deepEqual(at({ stage: 'streaming' }, { online: false }), { kind: 'status', title: 'agent_down', spinner: true });
});

test('every stage maps to a view with known texts', () => {
  const stages = ['connecting_agent', 'starting', 'mounting', 'starting_viewer', 'connecting', 'unreachable', 'reconnecting', 'unsupported', 'error'];
  const devmode = ['no_usbmuxd', 'no_device', 'not_trusted', 'ready', 'waiting', 'error', 'checking', 'something_new'];
  const snaps = [...stages.map((stage) => ({ stage })), ...devmode.map((state) => ({ stage: 'devmode', state, phase: 'locked' }))];
  for (const snap of snaps) {
    const view = at(snap);
    ok(view.kind === 'status' && isKey(view.title), JSON.stringify(snap));
    if (view.detail) ok(isKey(view.detail), view.detail);
  }
});

test('the agent text is kept apart from the plain sentence', () => {
  const view = at({ stage: 'error', detail: 'os error 111' });
  ok(view.kind === 'status');
  equal(view.detail, 'error_d');
  equal(view.raw, 'os error 111');
  equal(view.action, 'restart');
});

test('a detail that is a text key is shown translated', () => {
  const view = at({ stage: 'unreachable', detail: 'no_device_d' });
  ok(view.kind === 'status');
  equal(view.detail, 'no_device_d');
  equal(view.raw, undefined);
});

test('an unknown devmode phase has no missing texts', () => {
  const view = at({ stage: 'devmode', state: 'waiting', phase: 'brand_new' });
  ok(view.kind === 'status' && isKey(view.title));
});

test('streaming needs a viewer address', () => {
  equal(at({ stage: 'streaming' }).kind, 'stream');
  equal(at({ stage: 'streaming' }, { streamReady: false }).kind, 'status');
});

test('every account state reaches the account screen', () => {
  for (const state of ['checking', 'signed_out', 'signing_in', 'inactive', 'suspended', 'offline'])
    deepEqual(at({ stage: 'account', account: { state } }), { kind: 'account', state });
});

test('a closed account hides whatever the iPhone is doing', () => {
  deepEqual(at({ stage: 'streaming' }, { stage: 'account', account: { state: 'suspended' } }), { kind: 'account', state: 'suspended' });
});

test('before the first iPhone arrives the top stage decides', () => {
  deepEqual(at({ stage: 'connecting_agent' }, { device: undefined }), { kind: 'status', title: 'starting', spinner: true });
});

test('unknown or missing account data waits instead of breaking', () => {
  deepEqual(at({ stage: 'account', account: { state: 'from_the_future' } }), { kind: 'account', state: 'checking' });
  deepEqual(at({ stage: 'account' }), { kind: 'account', state: 'checking' });
  equal(at({ stage: 'something_new' }).kind, 'status');
});

test('a cut link is explained instead of showing the raw error', () => {
  const view = at({ stage: 'error', detail: 'button service: device socket io failed' });
  deepEqual(view, { kind: 'status', title: 'link_cut_t', detail: 'link_cut_d', action: 'restart' });
});
