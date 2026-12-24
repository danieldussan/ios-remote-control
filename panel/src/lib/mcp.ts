/** How each assistant registers the agent's MCP server. `file` is set when the text goes in a file. */
export const AGENTS = [
  { id: 'claude', name: 'Claude Code' },
  { id: 'codex', name: 'Codex' },
  { id: 'gemini', name: 'Gemini CLI' },
  { id: 'vscode', name: 'VS Code' },
  { id: 'cursor', name: 'Cursor' },
  { id: 'desktop', name: 'Claude Desktop' },
  { id: 'other', name: 'Otro · Other' }
] as const;

export type AgentId = (typeof AGENTS)[number]['id'];

const config = (command: string) => JSON.stringify({ mcpServers: { iphone: { command, args: ['mcp'] } } }, null, 2);

const DESKTOP_FILE =
  'Linux: ~/.config/Claude/claude_desktop_config.json · macOS: ~/Library/Application Support/Claude/claude_desktop_config.json · Windows: %APPDATA%\\Claude\\claude_desktop_config.json';

export function setup(id: AgentId, command: string): { code: string; file?: string } {
  const quoted = `"${command}"`;
  switch (id) {
    case 'claude':
      return { code: `claude mcp add --scope user iphone -- ${quoted} mcp` };
    case 'codex':
      return { code: `codex mcp add iphone -- ${quoted} mcp` };
    case 'gemini':
      return { code: `gemini mcp add -s user iphone ${quoted} mcp` };
    case 'vscode':
      return { code: `code --add-mcp '${JSON.stringify({ name: 'iphone', type: 'stdio', command, args: ['mcp'] })}'` };
    case 'cursor':
      return { code: config(command), file: '~/.cursor/mcp.json' };
    case 'desktop':
      return { code: config(command), file: DESKTOP_FILE };
    case 'other':
      return { code: config(command) };
  }
}
