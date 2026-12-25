import { deepEqual, equal, ok } from 'node:assert/strict';
import { test } from 'node:test';
import type { Stats } from './agent.svelte';
import { actionError } from './device-errors';
import { areas, diagnosis, facts, gaps, rates, sentence, suggestsSaver, total, verdict, withoutVideo } from './stats';

const NOW = 1_766_689_080_000;
const point = (video = 0, captures = 0, rest = 0, down = false) => ({ video, captures, rest, down });
const stats = (over: { link?: Partial<Stats['link']>; video?: Partial<Stats['video']>; captures?: Partial<Stats['captures']>; events?: Stats['events'] } = {}): Stats => ({
  now: NOW,
  minutes: 5,
  step: 5,
  points: [null, point(5000, 10000, 1000)],
  link: { route: 'network', path: null, latency_ms: 18, connected_at: NOW - 48_000, last_contact: NOW - 1000, ...over.link },
  video: { state: 'live', fps: 58, codec: 'hevc', screen: [1170, 2532], light: false, ...over.video },
  captures: { typical_ms: 300, typical_bytes: 184_320, failed: 0, total: 4, ...over.captures },
  inputs: { lost: 0 },
  events: over.events ?? []
});
const unknown = () =>
  stats({
    link: { route: null, latency_ms: null, connected_at: null, last_contact: null },
    video: { state: 'off', fps: 0, codec: null, screen: null },
    captures: { typical_ms: null, typical_bytes: null, total: 0 }
  });
const events = (kind: 'dropped' | 'capture_failed', ...ago: number[]) => ago.map((minutes) => ({ at: NOW - minutes * 60_000, kind, reason: 'link' }) as Stats['events'][number]);

test('a connected iPhone with a measured latency is stable', () => {
  equal(verdict(stats()).level, 'stable');
});

test('a video that is off means no connection', () => {
  equal(verdict(stats({ video: { state: 'off' } })).level, 'off');
});

test('latency from one second on is unstable', () => {
  equal(verdict(stats({ link: { latency_ms: 999 } })).level, 'stable');
  equal(verdict(stats({ link: { latency_ms: 1000 } })).level, 'unstable');
});

test('two drops in ten minutes are unstable', () => {
  equal(verdict(stats({ events: events('dropped', 1) })).level, 'stable');
  equal(verdict(stats({ events: events('dropped', 1, 11) })).level, 'stable');
  equal(verdict(stats({ events: events('dropped', 1, 10) })).level, 'unstable');
});

test('three failed captures in ten minutes are unstable', () => {
  equal(verdict(stats({ events: events('capture_failed', 1, 2) })).level, 'stable');
  equal(verdict(stats({ events: events('capture_failed', 1, 2, 3) })).level, 'unstable');
});

test('without a latency yet it is measuring', () => {
  equal(verdict(stats({ link: { latency_ms: null } })).level, 'measuring');
});

test('the sentence names only what was measured', () => {
  equal(sentence('es', verdict(stats())), 'Latencia de 18 ms y sin cortes en los últimos 10 minutos.');
  equal(sentence('es', verdict(stats({ link: { latency_ms: 2410 }, events: events('dropped', 1, 2, 3) }))), 'Latencia de 2,4 s. 3 cortes en los últimos 10 minutos.');
  const drops = sentence('es', verdict(stats({ link: { latency_ms: null }, events: events('dropped', 1, 2) })));
  ok(!drops.includes('Latencia'), drops);
  ok(!sentence('es', verdict(unknown())).includes('desde'));
  ok(!sentence('es', verdict(stats({ link: { route: 'usb' }, video: { state: 'off' } }))).includes('Tailscale'));
});

test('unknown values are a dash, never a zero', () => {
  const rows = Object.values(facts('es', { ...unknown(), points: [null] })).flat();
  for (const label of ['Ruta', 'Latencia', 'Último contacto', 'Bitrate', 'Fotogramas', 'Pantalla', 'Códec', 'Captura, tiempo típico', 'Capturas fallidas', 'Peso por captura'])
    equal(rows.find((r) => r.label === label)?.value, '—', label);
  ok(!rows.some((r) => r.label === 'Camino'));
  equal(total([null]), null);
  deepEqual(rates([null], 5), { video: null, captures: null, rest: null });
});

test('the path is a row only when known', () => {
  const camino = (path: Stats['link']['path']) => facts('es', stats({ link: { path } })).connection.find((r) => r.label === 'Camino')?.value;
  equal(camino({ kind: 'direct', relay: null }), 'Directo');
  equal(camino({ kind: 'relay', relay: 'mia' }), 'Por intermediario · mia');
  equal(camino({ kind: 'relay', relay: null }), 'Por intermediario');
});

test('rates and total come from the measured steps', () => {
  deepEqual(rates([point(1, 1, 1), point(5000, 10_000, 1000), null], 5), { video: 1000, captures: 2000, rest: 200 });
  equal(total([null, point(1, 2, 3), point(4, 5, 6)]), 21);
});

test('a missing point breaks the area and cuts are marked', () => {
  const points = [point(1, 1, 1), point(1, 1, 1), null, point(1, 1, 1, true), point(1, 1, 1, true)];
  const drawn = areas(points, 0);
  for (const d of [drawn.video, drawn.captures, drawn.rest]) equal(d.match(/M/g)?.length, 2, d);
  equal(drawn.max, 3 * 1.4);
  equal(areas([null], 100).video, '');
  deepEqual(gaps(points), [{ x: 375, width: 225 }]);
});

test('the diagnosis of a named iPhone with a host has neither', () => {
  // The agent sends no name or address; anything extra in the answer must not leak either.
  const answer = { ...stats({ link: { path: { kind: 'relay', relay: 'mia' } } }), name: 'iPhone de Ana', host: 'ana.tail.ts.net', udid: '00008101-AAAA', events: events('dropped', 1) };
  const text = diagnosis('es', answer, '2.2.0', 'iPhone17,1');
  for (const secret of ['de Ana', 'tail.ts.net', '00008101']) ok(!text.includes(secret), secret);
  for (const part of ['2.2.0', 'Por intermediario · mia', 'Conexión caída', '5 min']) ok(text.includes(part), part);
});

test('data saving is suggested only for an unstable network with it off', () => {
  const slow = verdict(stats({ link: { latency_ms: 2000 } }));
  ok(suggestsSaver(slow, 'network', false));
  ok(!suggestsSaver(slow, 'network', true));
  // An agent without the setting has no switch to send anyone to.
  ok(!suggestsSaver(slow, 'network', undefined));
  ok(!suggestsSaver(slow, 'usb', false));
  ok(!suggestsSaver(verdict(stats()), 'network', false));
});

test('the video card says data saving only when the agent knows it', () => {
  const row = (saver?: boolean) => facts('es', stats(), undefined, saver).video.find((r) => r.label === 'Ahorro de datos')?.value;
  equal(row(true), 'Activado');
  equal(row(false), 'Desactivado');
  equal(row(undefined), undefined);
});

test('the traffic without video leaves out drops and steps with video', () => {
  const points = [null, point(5000, 100, 10), point(0, 2000, 500), point(0, 0, 500), point(0, 0, 0, true)];
  deepEqual(withoutVideo(points, 5), { seconds: 10, bytes: 3000 });
  equal(withoutVideo([null, point(1)], 5), null);
});

test('the diagnosis splits the traffic by type and says what went without video', () => {
  const text = diagnosis('es', { ...stats(), points: [point(5000, 10_000, 1000), point(0, 9000, 1000)] }, '2.2.0', undefined, true);
  for (const part of ['Video 5 KB', 'Capturas 19 KB', 'Control y resto 2 KB', 'Sin video (5 s): 10 KB, 2 KB/s', 'Ahorro de datos: Activado']) ok(text.includes(part), `${part}\n${text}`);
});

test('a capture the iPhone stopped sending has its own message', () => {
  equal(actionError('capture_stalled'), 'err_capture_stalled');
});
