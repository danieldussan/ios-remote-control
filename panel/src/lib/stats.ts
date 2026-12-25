/** What the statistics screen says, from the agent's numbers. No DOM here. */
import type { Stats, StatsEvent, StatsPoint } from './agent.svelte';
import { forDevice, t, type Key, type Lang } from './i18n';

export const CHART = { width: 600, height: 190 };
const RECENT_MS = 10 * 60_000;
const SLOW_MS = 1000;
const SLOW_CAPTURE_MS = 3000;
const DASH = '—';

export type Tone = 'warn' | 'err';
export type Fact = { label: string; value: string; tone?: Tone };

export type Verdict =
  | { level: 'off'; route: Stats['link']['route']; since: number | null }
  | { level: 'stable' | 'unstable' | 'measuring'; latency: number | null; drops: number; fails: number };

export function verdict({ now, link, video, events }: Stats): Verdict {
  if (video.state === 'off') return { level: 'off', route: link.route, since: link.last_contact };
  const recent = (kind: StatsEvent['kind']) => events.filter((e) => e.kind === kind && now - e.at <= RECENT_MS).length;
  const drops = recent('dropped');
  // The agent counts captures since it started, so "lately" comes from the events.
  const fails = recent('capture_failed');
  const latency = link.latency_ms;
  const unstable = (latency ?? 0) >= SLOW_MS || drops >= 2 || fails >= 3;
  return { level: unstable ? 'unstable' : latency === null ? 'measuring' : 'stable', latency, drops, fails };
}

export const title = (lang: Lang, v: Verdict): string => t(lang, `stats_${v.level}`);

const fill = (lang: Lang, key: Key, values: Record<string, string | number>): string =>
  Object.entries(values).reduce((text, [name, value]) => text.replace(`{${name}}`, String(value)), t(lang, key));

const num = (lang: Lang, value: number, digits = 0) => new Intl.NumberFormat(lang, { maximumFractionDigits: digits }).format(value);

export const clock = (lang: Lang, at: number): string => new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(at);

const millis = (lang: Lang, ms: number) => (ms < 1000 ? `${num(lang, ms)} ms` : `${num(lang, ms / 1000, 1)} s`);

export function duration(lang: Lang, seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s} s`;
  if (s < 3600) return `${Math.floor(s / 60)} min`;
  return `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
}

/** Decimal units. */
export function size(lang: Lang, bytes: number | null): string {
  if (bytes === null) return DASH;
  return bytes < 1e6 ? `${num(lang, bytes / 1000)} KB` : `${num(lang, bytes / 1e6, 1)} MB`;
}

export const speed = (lang: Lang, bytesPerSecond: number | null): string => (bytesPerSecond === null ? DASH : `${size(lang, bytesPerSecond)}/s`);

const bitrate = (lang: Lang, bytesPerSecond: number) => {
  const bits = bytesPerSecond * 8;
  return bits < 1e6 ? `${num(lang, bits / 1000)} kb/s` : `${num(lang, bits / 1e6, 1)} Mb/s`;
};

export function sentence(lang: Lang, v: Verdict, model?: string): string {
  let text: string;
  if (v.level === 'off') {
    const check = v.route === 'network' ? 'stats_check_network' : v.route === 'usb' ? 'stats_check_usb' : 'stats_check';
    text = `${v.since === null ? t(lang, 'stats_off_now') : fill(lang, 'stats_off_since', { time: clock(lang, v.since) })} ${t(lang, check)}`;
  } else {
    const latency = v.latency === null ? null : fill(lang, 'stats_latency_of', { value: millis(lang, v.latency) });
    const counted = [
      v.drops ? fill(lang, v.drops === 1 ? 'stats_cuts_one' : 'stats_cuts', { n: v.drops }) : null,
      v.fails ? fill(lang, v.fails === 1 ? 'stats_fails_one' : 'stats_fails', { n: v.fails }) : null
    ].filter((part) => part !== null);
    const list = new Intl.ListFormat(lang).format(counted);
    if (v.level === 'stable' && !counted.length) text = `${new Intl.ListFormat(lang).format([latency!, t(lang, 'stats_no_cuts')])}.`;
    else {
      const parts = [latency, counted.length ? fill(lang, 'stats_recent', { list }) : null].filter((part) => part !== null);
      text = parts.length ? `${parts.join('. ')}.` : t(lang, 'stats_measuring_why');
    }
  }
  return forDevice(text, model);
}

export type Rates = { video: number | null; captures: number | null; rest: number | null };

/** Bytes per second of the last measured step. */
export function rates(points: (StatsPoint | null)[], step: number): Rates {
  const last = points.findLast((p) => p !== null);
  const of = (key: keyof Rates) => (last ? last[key] / step : null);
  return { video: of('video'), captures: of('captures'), rest: of('rest') };
}

export function total(points: (StatsPoint | null)[]): number | null {
  const measured = points.filter((p) => p !== null);
  return measured.length ? measured.reduce((sum, p) => sum + p.video + p.captures + p.rest, 0) : null;
}

/** Index ranges of consecutive points that pass. */
function runs(points: (StatsPoint | null)[], pass: (p: StatsPoint | null) => boolean): [number, number][] {
  const found: [number, number][] = [];
  points.forEach((p, i) => {
    if (!pass(p)) return;
    const last = found.at(-1);
    if (last?.[1] === i - 1) last[1] = i;
    else found.push([i, i]);
  });
  return found;
}

const x = (points: unknown[], at: number) => Math.min(CHART.width, Math.max(0, (at / Math.max(1, points.length - 1)) * CHART.width));
const round = (n: number) => Math.round(n * 10) / 10;

/** SVG paths of the three layers, stacked from the bottom: rest, captures, video. */
export function areas(points: (StatsPoint | null)[], floor: number) {
  const top = (p: StatsPoint) => [p.rest, p.rest + p.captures, p.rest + p.captures + p.video];
  const max = Math.max(floor, ...points.map((p) => (p ? top(p)[2] * 1.4 : 0)));
  const y = (value: number) => round(CHART.height - (max ? value / max : 0) * CHART.height);
  const layer = (index: number) =>
    runs(points, (p) => p !== null)
      .map(([from, to]) => {
        const line = points.slice(from, to + 1).map((p, i) => [x(points, from + i), y(top(p!)[index])]);
        // One point alone has no width to draw.
        if (from === to) line.splice(0, 1, [x(points, from - 0.5), line[0][1]], [x(points, from + 0.5), line[0][1]]);
        return `M${round(line[0][0])},${CHART.height} ${line.map(([px, py]) => `L${round(px)},${py}`).join(' ')} L${round(line.at(-1)![0])},${CHART.height}Z`;
      })
      .join(' ');
  return { rest: layer(0), captures: layer(1), video: layer(2), max };
}

export const gaps = (points: (StatsPoint | null)[]): { x: number; width: number }[] =>
  runs(points, (p) => !!p?.down).map(([from, to]) => {
    const start = x(points, from - 0.5);
    return { x: round(start), width: round(x(points, to + 0.5) - start) };
  });

/** Whether to offer data saving: an unstable network with it off. */
export const suggestsSaver = (v: Verdict, route: Stats['link']['route'], saver?: boolean): boolean => v.level === 'unstable' && route === 'network' && saver === false;

/** What kept arriving while no video did: the traffic of a paused viewer, or of nobody watching. */
export function withoutVideo(points: (StatsPoint | null)[], step: number): { seconds: number; bytes: number } | null {
  const quiet = points.filter((p) => p !== null && !p.down && p.video === 0) as StatsPoint[];
  return quiet.length ? { seconds: quiet.length * step, bytes: quiet.reduce((sum, p) => sum + p.captures + p.rest, 0) } : null;
}

export function facts(lang: Lang, stats: Stats, model?: string, saver?: boolean): { connection: Fact[]; video: Fact[]; orders: Fact[] } {
  const { now, link, video, captures, inputs, points, step } = stats;
  const fact = (label: Key, value: string | null, tone?: Tone): Fact => ({ label: t(lang, label, model), value: value ?? DASH, ...(tone && value !== null && { tone }) });
  const off = video.state === 'off';
  const path = link.path && (link.path.kind === 'direct' ? t(lang, 'stats_direct') : [t(lang, 'stats_relay'), link.path.relay].filter(Boolean).join(' · '));
  const videoRate = rates(points, step).video;
  return {
    connection: [
      fact('stats_route', link.route && t(lang, `stats_route_${link.route}`)),
      ...(path ? [fact('stats_path', path, link.path!.kind === 'relay' ? 'warn' : undefined)] : []),
      fact('stats_latency', link.latency_ms === null ? null : `${num(lang, link.latency_ms)} ms`, (link.latency_ms ?? 0) >= SLOW_MS ? 'warn' : undefined),
      link.connected_at === null
        ? fact('stats_last_contact', link.last_contact === null ? null : clock(lang, link.last_contact))
        : fact('stats_uptime', duration(lang, (now - link.connected_at) / 1000))
    ],
    video: [
      fact('stats_state', t(lang, video.state === 'live' ? 'stats_live' : off ? 'stats_no_signal' : 'stats_idle')),
      fact('stats_bitrate', off || videoRate === null ? null : bitrate(lang, videoRate)),
      fact('stats_fps', off ? null : `${video.fps} fps`),
      fact('stats_screen', video.screen && `${video.screen[0]} × ${video.screen[1]}`),
      fact('stats_codec', video.codec && { hevc: 'HEVC', h264: 'H.264' }[video.codec]),
      fact('stats_light', t(lang, video.light ? 'stats_on' : 'stats_off_value')),
      ...(saver === undefined ? [] : [fact('data_saver', t(lang, saver ? 'stats_on' : 'stats_off_value'))])
    ],
    orders: [
      fact('stats_typical', captures.typical_ms === null ? null : millis(lang, captures.typical_ms), (captures.typical_ms ?? 0) >= SLOW_CAPTURE_MS ? 'warn' : undefined),
      fact('stats_failed', captures.total ? fill(lang, 'stats_of', { n: captures.failed, total: captures.total }) : null, captures.failed ? 'err' : undefined),
      fact('stats_weight', captures.typical_bytes === null ? null : size(lang, captures.typical_bytes)),
      fact('stats_lost', String(inputs.lost), inputs.lost ? 'warn' : undefined)
    ]
  };
}

export function eventLine(lang: Lang, event: StatsEvent, model?: string): { time: string; text: string; tone?: Tone } {
  const line = (key: Key, tone?: Tone, time = '') => ({ time: clock(lang, event.at), text: forDevice(fill(lang, key, { time }), model), tone });
  switch (event.kind) {
    case 'connected':
      return line(`stats_ev_${event.link}`);
    case 'reconnected':
      return line('stats_ev_reconnected', undefined, duration(lang, event.seconds));
    case 'capture_failed':
      return line(`stats_ev_${event.reason}`, 'err');
    case 'unreachable':
      return line('stats_ev_unreachable', 'err');
    case 'dropped':
      return line('stats_ev_dropped', 'warn');
    case 'input_lost':
      return line('stats_ev_input', 'warn');
  }
}

export const periodKey = (minutes: number): Key => (minutes === 60 ? 'stats_min60' : minutes === 30 ? 'stats_min30' : 'stats_min5');

/** The text to paste in a support chat. Built from the numbers alone: no name, address or key. */
export function diagnosis(lang: Lang, stats: Stats, version: string, model?: string, saver?: boolean): string {
  const v = verdict(stats);
  const rows = facts(lang, stats, model, saver);
  const measured = stats.points.filter((p) => p !== null);
  const layer = (key: keyof Rates) => size(lang, measured.length ? measured.reduce((sum, p) => sum + p[key], 0) : null);
  const split = (['video', 'captures', 'rest'] as const).map((key) => `${t(lang, `stats_${key}`)} ${layer(key)}`).join(' · ');
  const quiet = withoutVideo(stats.points, stats.step);
  const paused = quiet
    ? `${fill(lang, 'stats_quiet', { time: duration(lang, quiet.seconds) })}: ${size(lang, quiet.bytes)}, ${speed(lang, quiet.bytes / quiet.seconds)}`
    : `${t(lang, 'stats_quiet_none')}`;
  return [
    `${title(lang, v)}. ${sentence(lang, v, model)}`,
    `${t(lang, 'stats_version')}: ${version || DASH}`,
    ...[...rows.connection, ...rows.video, ...rows.orders].map((r) => `${r.label}: ${r.value}`),
    `${t(lang, 'stats_period')}: ${t(lang, periodKey(stats.minutes))}. ${fill(lang, 'stats_total', { value: size(lang, total(stats.points)) })}`,
    split,
    paused,
    `${t(lang, 'stats_events')}:`,
    ...(stats.events.length ? stats.events.map((e) => eventLine(lang, e, model)).map((e) => `${e.time} ${e.text}`) : [t(lang, 'stats_no_events')])
  ].join('\n');
}
