import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [sveltekit()],
  server: {
    proxy: {
      // An object: a string here would rewrite `Host`, and the agent compares it with `Origin`.
      '/api': { target: 'http://127.0.0.1:8765' },
      '/ws': { target: 'ws://127.0.0.1:8765', ws: true }
    }
  }
});
