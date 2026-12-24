import { equal } from 'node:assert/strict';
import { test } from 'node:test';
import { setup } from './mcp';

const mac = '/Applications/Ares Connect.app/Contents/MacOS/ares-connect-agent';

test('a path with spaces stays one argument', () => {
  equal(setup('claude', mac).code, `claude mcp add --scope user iphone -- "${mac}" mcp`);
  equal(setup('codex', mac).code, `codex mcp add iphone -- "${mac}" mcp`);
  equal(setup('gemini', mac).code, `gemini mcp add -s user iphone "${mac}" mcp`);
});

test('editors get JSON with Windows backslashes escaped', () => {
  const windows = 'C:\\Apps\\ares-connect-agent.exe';
  equal(JSON.parse(setup('cursor', windows).code).mcpServers.iphone.command, windows);
  equal(setup('cursor', windows).file, '~/.cursor/mcp.json');
});
