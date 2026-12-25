import { deepEqual, equal } from 'node:assert/strict';
import { test } from 'node:test';
import { crop, pack, unpack } from './decoder';

const message = () =>
  new Uint8Array([0, 0, 1, 2, 4, 146, 9, 228, 4, ...new TextEncoder().encode('avc1'), 7, 8]).buffer;

test('a job is unpacked and its answer packed', () => {
  const job = unpack(message())!;
  deepEqual([job.id, job.screen, job.codec], [258, { width: 1170, height: 2532 }, 'avc1']);
  deepEqual([...job.data], [7, 8]);
  deepEqual([...pack(258, new Uint8Array([255, 216]))], [0, 0, 1, 2, 255, 216]);
  // The id alone: it cannot be decoded.
  deepEqual([...pack(258)], [0, 0, 1, 2]);
});

test('a message too short is nothing', () => {
  const whole = message();
  equal(unpack(whole.slice(0, 8)), null);
  equal(unpack(whole.slice(0, 12)), null);
});

test('the padding of the video is cut to the screen, turned as the frame is', () => {
  const frame = { width: 1184, height: 2576 };
  const screen = { width: 1170, height: 2532 };
  deepEqual(crop(frame, screen), screen);
  deepEqual(crop({ width: 2576, height: 1184 }, screen), { width: 2532, height: 1170 });
});

test('a screen that does not fit the frame leaves it whole', () => {
  const frame = { width: 1184, height: 2576 };
  // Unknown, larger than the frame, and in points.
  for (const [width, height] of [[0, 0], [1290, 2796], [390, 844]]) {
    deepEqual(crop(frame, { width, height }), frame);
  }
});
