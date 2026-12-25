import { equal } from 'node:assert/strict';
import { test } from 'node:test';
import type { DeviceState } from './agent.svelte';
import { checkResult } from './update';
import { pickTarget, wizardStep, type WizardStep } from './wizard';

const iphone = (id: string, name: string | null, stage = 'streaming', state?: string): DeviceState => ({ id, name, stage, state, video: true });
const step = (stage: string, state?: string, extra = { paired: false, skipped: false }) => wizardStep({ stage, state }, extra);

test('every state of the status has its step', () => {
  const table: [string, string | undefined, WizardStep][] = [
    ['devmode', 'no_usbmuxd', 'cable'],
    ['devmode', 'no_device', 'cable'],
    ['starting', undefined, 'cable'],
    ['connecting', undefined, 'cable'],
    ['unreachable', undefined, 'cable'],
    ['devmode', 'not_trusted', 'trust'],
    ['devmode', 'ready', 'devmode'],
    ['devmode', 'waiting', 'devmode'],
    ['devmode', 'error', 'devmode'],
    ['devmode', 'checking', 'devmode'],
    ['mounting', undefined, 'pairing'],
    ['starting_viewer', undefined, 'pairing'],
    ['streaming', undefined, 'pairing'],
    ['reconnecting', undefined, 'pairing'],
    ['error', undefined, 'pairing'],
    ['unsupported', undefined, 'unsupported']
  ];
  for (const [stage, state, expected] of table) equal(step(stage, state), expected, `${stage}/${state}`);
  equal(wizardStep(undefined, { paired: false, skipped: false }), 'cable');
});

test('a finished or skipped pairing goes to the name', () => {
  equal(step('streaming', undefined, { paired: true, skipped: false }), 'name');
  equal(step('streaming', undefined, { paired: false, skipped: true }), 'name');
  equal(step('devmode', 'ready', { paired: true, skipped: true }), 'devmode');
});

test('reopening resumes the iPhone being added, even once it has a name', () => {
  const devices = [iphone('a', 'Ana'), iphone('b', 'iPhone')];
  equal(pickTarget(devices, 'b'), 'b');
});

test('an unfinished or unassigned entry is taken, never added twice', () => {
  equal(pickTarget([iphone('a', null, 'devmode', 'no_device')], ''), 'a');
  equal(pickTarget([iphone('a', 'Ana'), iphone('b', null, 'devmode', 'not_trusted')], 'gone'), 'b');
  equal(pickTarget([iphone('a', 'Ana')], ''), '');
});

test('an update check ends in one of three words', () => {
  equal(checkResult('ok', false), 'current');
  equal(checkResult('ok', true), 'available');
  equal(checkResult('error', false), 'failed');
  equal(checkResult(undefined, true), 'failed');
});
