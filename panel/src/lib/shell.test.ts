import { deepEqual, equal, ok } from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { DeviceState } from './agent.svelte';
import { actionError } from './device-errors';
import { noIphones, tileActions, tileState } from './fleet';
import { isKey, parts, T, t } from './i18n';
import { startView, VIEWS, viewFromHash } from './nav';
import { filterByLabel } from './palette';
import { pinProblem } from './pin';
import { parsePort } from './port';
import { asksApproval, bypassFor } from './secrets';

const iphone = (extra: Partial<DeviceState> = {}): DeviceState => ({ id: 'a', name: 'Ana', stage: 'streaming', video: true, ...extra });

test('each view is its hash, and an unknown one is none', () => {
  for (const view of VIEWS) equal(viewFromHash(`#${view}`), view);
  for (const hash of ['', '#', '#nada', 'flota']) equal(viewFromHash(hash), null, hash);
});

test('one iPhone starts on Control, otherwise on the fleet', () => {
  equal(startView(1), 'control');
  equal(startView(3), 'flota');
  equal(startView(0), 'flota');
});

test('the most pressing state wins', () => {
  const all = { locked: true, busy: 'ai' } as const;
  equal(tileState(iphone(all), false), 'disconnected');
  equal(tileState(iphone({ ...all, stage: 'unreachable' }), true), 'disconnected');
  equal(tileState(iphone({ ...all, stage: 'error' }), true), 'attention');
  equal(tileState(iphone(all), true), 'locked');
  equal(tileState(iphone({ busy: 'ai' }), true), 'ai');
  equal(tileState(iphone(), true), 'connected');
});

test('an unknown lock offers no unlock and claims nothing', () => {
  const unknown = iphone({ auto_unlock: true });
  equal(tileState(unknown, true), 'connected');
  ok(!tileActions(unknown, 'connected').includes('unlock'));
});

test('unlock needs the PIN and no failed attempt', () => {
  deepEqual(tileActions(iphone({ auto_unlock: true }), 'locked'), ['unlock']);
  deepEqual(tileActions(iphone({ auto_unlock: false }), 'locked'), []);
  deepEqual(tileActions(iphone({ auto_unlock: true, unlock_failed: true }), 'locked'), []);
  deepEqual(tileActions(iphone(), 'disconnected'), ['retry']);
  deepEqual(tileActions(iphone(), 'ai'), ['shot', 'lock']);
});

test('only the waiting entry counts as no iPhones', () => {
  ok(noIphones([]));
  ok(noIphones([iphone({ name: null, stage: 'devmode', state: 'no_device' })]));
  ok(!noIphones([iphone({ stage: 'unreachable' })]));
});

test('every unlock code has its own message', () => {
  for (const code of ['locked', 'unlock_failed', 'no_keypad', 'lock_unknown', 'person_control', 'ai_busy', 'not_connected']) {
    const key = actionError(code);
    ok(isKey(key) && key !== 'action_failed', code);
  }
  equal(actionError('something'), 'action_failed');
  equal(actionError(null), 'action_failed');
});

test('the palette ignores case, accents and word order', () => {
  const items = [{ label: 'iPhone de Ángela' }, { label: 'Ajustes' }];
  deepEqual(filterByLabel(items, 'angela iph'), [items[0]]);
  deepEqual(filterByLabel(items, ''), items);
  deepEqual(filterByLabel(items, 'zzz'), []);
});

test('every text is in three languages and in one file only', () => {
  for (const [key, texts] of Object.entries(T)) for (const lang of ['es', 'en', 'pt'] as const) ok(texts[lang], `${key}.${lang}`);
  equal(
    parts.reduce((n, part) => n + Object.keys(part).length, 0),
    Object.keys(T).length
  );
});

test('no style asks anything from outside', () => {
  const root = new URL('../../', import.meta.url);
  const files = ['src', 'build']
    .filter((dir) => existsSync(new URL(dir, root)))
    .flatMap((dir) => readdirSync(new URL(dir, root), { recursive: true, encoding: 'utf8' }).map((f) => `${dir}/${f}`))
    .filter((f) => /\.(css|svelte)$/.test(f));
  ok(files.length);
  for (const file of files) {
    const text = readFileSync(new URL(file, root), 'utf8');
    const css = file.endsWith('.css') ? text : (text.match(/<style>[\s\S]*<\/style>/)?.[0] ?? '');
    ok(!/https?:\/\//.test(css), file);
    for (const [, url] of css.matchAll(/url\(\s*['"]?([^'")]+)/g)) ok(/^(\/fonts\/|\.\.?\/|data:|\/_app\/)/.test(url), `${file}: ${url}`);
  }
});

test('a PIN is 4 or 6 digits, typed twice', () => {
  equal(pinProblem('1234', '1234'), null);
  equal(pinProblem('123456', '123456'), null);
  for (const pin of ['', '123', '12345', '1234567', '12a4', ' 1234']) equal(pinProblem(pin, pin), 'format', pin);
  equal(pinProblem('1234', '1235'), 'mismatch');
});

test('asking for approval is the bypass inverted', () => {
  equal(asksApproval({ owner: true, bypass: true }), false);
  equal(asksApproval({ owner: true, bypass: false }), true);
  equal(bypassFor(true), 'off');
  equal(bypassFor(false), 'on');
});

test('a typed port is a number in range or nothing', () => {
  equal(parsePort('49152'), 49152);
  for (const bad of ['', '0', '65536', '1e3', '-1', '80.5', 'abc']) equal(parsePort(bad), null, bad);
});

test('a text about one device says iPad for an iPad', () => {
  equal(t('es', 'locked_t', 'iPad12,1'), 'Desbloquea el iPad');
  equal(t('en', 'unsupported_d', 'iPad12,1'), 'Update iPadOS on the iPad and connect it again.');
  for (const model of [undefined, 'iPhone17,1']) equal(t('es', 'locked_t', model), 'Desbloquea el iPhone');
});

test('an iPad whose lock screen is not handled offers no unlock', () => {
  deepEqual(tileActions(iphone({ auto_unlock: true, unlock_supported: false }), 'locked'), []);
});
