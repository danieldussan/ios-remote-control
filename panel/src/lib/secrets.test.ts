import { equal, ok } from 'node:assert/strict';
import { test } from 'node:test';
import { T } from './i18n';
import { bypassNotice, orderUrl, toName, validName } from './secrets';

test('names are upper case, digits and underscores, starting with a letter', () => {
  for (const name of ['A', 'PIN_CODE', 'K2', `A${'B'.repeat(63)}`]) ok(validName(name), name);
  for (const name of ['', 'pin', '1PIN', '_PIN', 'PIN-CODE', 'PIN CODE', 'PIN\n', 'Ñ', `A${'B'.repeat(64)}`]) ok(!validName(name), JSON.stringify(name));
});

test('typed text becomes a name', () => {
  equal(toName('pin code'), 'PIN_CODE');
  equal(toName('my-bank key'), 'MY_BANK_KEY');
});

test('an order carries the nonce, and there is none without it', () => {
  const id = 'a'.repeat(32);
  equal(orderUrl('allow', id, 'n0'), `ares-connect://secret/allow/${id}?k=n0`);
  equal(orderUrl('deny', id, 'n0'), `ares-connect://secret/deny/${id}?k=n0`);
  equal(orderUrl('bypass', 'on', 'n0'), 'ares-connect://secret/bypass/on?k=n0');
  equal(orderUrl('bypass', 'off', 'n0'), 'ares-connect://secret/bypass/off?k=n0');
  equal(orderUrl('attention', null, 'n0'), 'ares-connect://secret/attention?k=n0');
  equal(orderUrl('allow', id, undefined), null);
  equal(orderUrl('attention', null, ''), null);
});

test('the notice stays while the bypass is on or its end could not be saved', () => {
  equal(bypassNotice(undefined), null);
  equal(bypassNotice({ owner: true, bypass: false }), null);
  equal(bypassNotice({ owner: true, bypass: true })?.text, 'bypass_active');
  const unsaved = bypassNotice({ owner: true, bypass: false, unsaved: 1 });
  equal(unsaved?.text, 'bypass_unsaved');
  equal(unsaved?.action, 'retry');
  ok(T.bypass_unsaved.es && T.bypass_unsaved.en);
});
