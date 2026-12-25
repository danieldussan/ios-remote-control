import { equal } from 'node:assert/strict';
import { test } from 'node:test';
import { nextWait } from './thumbs';

test('a tile without a picture asks again soon, backing off to the usual rate', () => {
  const waits = [];
  for (let wait = 0, n = 0; n < 5; n++) waits.push((wait = nextWait(false, wait)));
  equal(waits.join(), '1000,2000,4000,8000,10000');
  equal(nextWait(true, 1000), 10_000);
});
