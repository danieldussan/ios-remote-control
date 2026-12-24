import { equal, ok } from 'node:assert/strict';
import { test } from 'node:test';
import config from '../../vite.config';

// The agent refuses a request whose `Origin` is not its `Host`, so the dev proxy
// must keep the `Host`. Vite's string shorthand rewrites it.
test('the dev proxy keeps the Host of the panel', () => {
  const proxy = (config as { server: { proxy: Record<string, unknown> } }).server.proxy;
  for (const [path, to] of Object.entries(proxy)) {
    ok(typeof to === 'object' && to !== null, path);
    equal((to as { changeOrigin?: boolean }).changeOrigin, undefined, path);
  }
});
