import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import test from 'node:test';

const __dirname = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(__dirname, '../..');
const packageJsonPath = resolve(repoRoot, 'package.json');
const extensionPath = resolve(repoRoot, '.pi/extensions/forge-anything.ts');
const extensionSourcePath = extensionPath;

async function readPackageJson() {
  return JSON.parse(await readFile(packageJsonPath, 'utf8'));
}

async function loadExtension({ withMcpServer = true } = {}) {
  const handlers = new Map();
  const pi = {
    commands: new Map(),
    mcpServers: new Map(),
    sentMessages: [],
    on(event, handler) {
      if (!handlers.has(event)) handlers.set(event, []);
      handlers.get(event).push(handler);
    },
    registerCommand(name, options) {
      pi.commands.set(name, options);
    },
    registerMcpServer(name, config) {
      pi.mcpServers.set(name, config);
    },
    async sendUserMessage(content) {
      pi.sentMessages.push(content);
    },
  };
  if (!withMcpServer) delete pi.registerMcpServer;
  const mod = await import(pathToFileURL(extensionPath).href + `?cachebust=${Date.now()}-${Math.random()}`);
  mod.default(pi);
  return { handlers, pi };
}

function firstHandler(handlers, event) {
  const eventHandlers = handlers.get(event) ?? [];
  assert.equal(eventHandlers.length, 1, `expected one ${event} handler`);
  return eventHandlers[0];
}

// Fire an event the way pi does: every registered handler runs, and an event
// the extension does not subscribe to is a no-op.
async function emit(handlers, event, payload) {
  for (const handler of handlers.get(event) ?? []) {
    await handler({ type: event, ...payload }, {});
  }
}

function textOf(message) {
  if (typeof message.content === 'string') return message.content;
  return message.content
    .filter((part) => part.type === 'text')
    .map((part) => part.text)
    .join('\n');
}

test('package.json declares a pi package with skills and extension resources', async () => {
  const pkg = await readPackageJson();

  assert.equal(pkg.name, 'forge-anything');
  assert.ok(pkg.keywords.includes('pi-package'));
  assert.deepEqual(pkg.pi.skills, ['./.agents/skills']);
  assert.deepEqual(pkg.pi.extensions, ['./.pi/extensions/forge-anything.ts']);
  // OMP resolves extension entry points from package.json `omp.extensions`
  // (legacy `pi.extensions` also resolves, but the explicit declaration is
  // what makes a marketplace install load the extension); the same file
  // serves both hosts.
  assert.deepEqual(pkg.omp.extensions, ['./.pi/extensions/forge-anything.ts']);
});

test('extension leaves package skill discovery to Pi and registers lifecycle hooks', async () => {
  const { handlers } = await loadExtension();

  assert.equal((handlers.get('resources_discover') ?? []).length, 0, 'extension must not bypass package skill filters');
  for (const event of ['session_start', 'session_compact', 'context']) {
    assert.equal((handlers.get(event) ?? []).length, 1, `missing ${event} handler`);
  }
  assert.equal((handlers.get('session_before_compact') ?? []).length, 0);
});

test('extension registers the Forge MCP server from the extension', async () => {
  const { pi } = await loadExtension();

  assert.equal(pi.mcpServers.size, 1, 'one MCP server registered');
  const server = pi.mcpServers.get('forge-anything');
  assert.equal(server.command, 'forge-anything');
  assert.deepEqual(server.args, ['mcp']);
  assert.match(server.description, /Forge Anything MCP server/);
});

test('extension loads on a Pi without registerMcpServer, just without the MCP server', async () => {
  const { handlers, pi } = await loadExtension({ withMcpServer: false });

  assert.equal(pi.mcpServers.size, 0, 'no MCP server registered');
  assert.ok(pi.commands.has('agent'), 'commands still register');

  // The OMP shape: no registerMcpServer on the API (OMP loads MCP from the
  // plugin's root mcp.json instead), but the session-start bootstrap must
  // still inject through the context handler.
  const sessionStart = firstHandler(handlers, 'session_start');
  const context = firstHandler(handlers, 'context');
  await sessionStart({ type: 'session_start', reason: 'startup' }, {});
  const originalMessages = [
    { role: 'user', content: [{ type: 'text', text: 'hello' }], timestamp: 1 },
  ];
  const result = await context({ type: 'context', messages: originalMessages }, {});
  assert.equal(result.messages.length, 2);
  assert.match(textOf(result.messages[0]), /You have Forge Anything/);
});

test('startup context injects the bootstrap as one user message', async () => {
  const { handlers } = await loadExtension();
  const sessionStart = firstHandler(handlers, 'session_start');
  const context = firstHandler(handlers, 'context');

  await sessionStart({ type: 'session_start', reason: 'startup' }, {});

  const originalMessages = [
    { role: 'user', content: [{ type: 'text', text: 'Let us make a react todo list' }], timestamp: 1 },
  ];
  const result = await context({ type: 'context', messages: originalMessages }, {});

  assert.equal(result.messages.length, 2);
  assert.equal(result.messages[0].role, 'user');
  assert.match(textOf(result.messages[0]), /You have Forge Anything/);
  assert.match(textOf(result.messages[0]), /Pi tool mapping/);
  assert.equal(result.messages[1], originalMessages[0]);

  const repeatedProviderRequest = await context({ type: 'context', messages: originalMessages }, {});
  assert.equal(repeatedProviderRequest.messages.length, 2);
  assert.match(textOf(repeatedProviderRequest.messages[0]), /You have Forge Anything/);

  const alreadyInjected = await context({ type: 'context', messages: result.messages }, {});
  assert.equal(alreadyInjected, undefined, 'bootstrap should not duplicate when already present');
});

// pi emits agent_start/agent_end around every user prompt, not once per
// session, and the messages a context handler returns are never written back
// to session history. So every provider request of every prompt needs the
// bootstrap injected again (#2083).
test('every provider request of every prompt in a session carries the bootstrap', async () => {
  const { handlers } = await loadExtension();
  const context = firstHandler(handlers, 'context');

  await emit(handlers, 'session_start', { reason: 'startup' });

  const history = [];
  const prompts = [
    { text: 'first prompt', providerRequests: 1 },
    { text: 'second prompt with a tool call', providerRequests: 2 },
    { text: 'third prompt', providerRequests: 1 },
  ];
  for (const [promptIndex, prompt] of prompts.entries()) {
    history.push({ role: 'user', content: [{ type: 'text', text: prompt.text }], timestamp: promptIndex });
    await emit(handlers, 'agent_start', {});
    for (let request = 1; request <= prompt.providerRequests; request += 1) {
      await emit(handlers, 'turn_start', {});
      const result = await context({ type: 'context', messages: structuredClone(history) }, {});
      const label = `prompt ${promptIndex + 1}, provider request ${request}`;
      assert.ok(result, `${label}: bootstrap missing`);
      assert.equal(result.messages.length, history.length + 1, `${label}: expected exactly one bootstrap message`);
      assert.match(textOf(result.messages[0]), /You have Forge Anything/, `${label}: bootstrap not first`);
      history.push({ role: 'assistant', content: [{ type: 'text', text: 'ok' }], timestamp: promptIndex });
      await emit(handlers, 'turn_end', {});
    }
    await emit(handlers, 'agent_end', { messages: [] });
    await emit(handlers, 'agent_settled', {});
  }
});

test('session_compact injects bootstrap after compaction summaries, not before compaction', async () => {
  const { handlers } = await loadExtension();
  const sessionCompact = firstHandler(handlers, 'session_compact');
  const context = firstHandler(handlers, 'context');

  await sessionCompact({ type: 'session_compact', compactionEntry: {}, fromExtension: false }, {});

  const summary = { role: 'compactionSummary', summary: 'Prior work summary', tokensBefore: 123, timestamp: 1 };
  const user = { role: 'user', content: [{ type: 'text', text: 'Continue' }], timestamp: 2 };
  const result = await context({ type: 'context', messages: [summary, user] }, {});

  assert.equal(result.messages.length, 3);
  assert.equal(result.messages[0], summary);
  assert.equal(result.messages[1].role, 'user');
  assert.match(textOf(result.messages[1]), /You have Forge Anything/);
  assert.equal(result.messages[2], user);
});

test('pi tools reference documents pi-specific mappings', async () => {
  // Forge Anything inlines the Pi tool mapping in the extension itself
  // (piToolMapping in forge-anything.ts), instead of a separate pi-tools.md
  // reference file, so check the extension source for the mapping.
  const source = await readFile(extensionSourcePath, 'utf8');
  assert.match(source, /## Pi tool mapping/, 'extension documents the Pi tool mapping');
  assert.match(source, /subagent/i, 'mapping documents subagent dispatch');
  assert.match(source, /todo|task/i, 'mapping documents task tracking');
});

async function readCommandSources() {
  const { readdir, readFile } = await import('node:fs/promises');
  const dir = resolve(repoRoot, '.agents', 'commands');
  const names = (await readdir(dir)).filter((f) => f.endsWith('.md')).sort();
  const commands = new Map();
  for (const file of names) {
    const text = await readFile(resolve(dir, file), 'utf8');
    // Mirror scripts/sync-commands.py parse_command: the frontmatter value
    // is double-quoted when it contains ": " (PR #234), and the generator
    // strips the quotes before writing rendered.json.
    const description = text.match(/^description: (.*)$/m)[1].replace(/^["']+|["']+$/g, '');
    commands.set(file.replace(/\.md$/, ''), description);
  }
  return commands;
}

test('extension registers every Forge command as a native Pi slash command, plus /agent', async () => {
  const { pi } = await loadExtension();
  const sources = await readCommandSources();

  assert.equal(pi.commands.size, sources.size + 1, 'one Pi command per commands/*.md, plus /agent');
  for (const [name, description] of sources) {
    assert.ok(pi.commands.has(name), `missing /${name}`);
    assert.equal(pi.commands.get(name).description, description);
    assert.equal(typeof pi.commands.get(name).handler, 'function');
  }
  assert.ok(pi.commands.has('agent'), 'missing /agent');
  assert.match(pi.commands.get('agent').description, /Spawn a Forge agent/);
});

test('a command handler sends the rendered body plus the operator input', async () => {
  const { pi } = await loadExtension();
  const research = pi.commands.get('research');
  const notified = [];
  const ctx = { ui: { notify: (message) => notified.push(message) } };

  await research.handler('compare RAG vs fine-tuning', ctx);
  assert.equal(pi.sentMessages.length, 1);
  assert.match(pi.sentMessages[0], /Act as the `research` agent/);
  assert.match(pi.sentMessages[0], /compare RAG vs fine-tuning/);

  await research.handler('', ctx);
  assert.equal(pi.sentMessages.length, 2);
  assert.match(pi.sentMessages[1], /Act as the `research` agent/);
  assert.doesNotMatch(pi.sentMessages[1], /Operator input/);
});

test('a command handler notifies when the message cannot start a turn', async () => {
  const { pi } = await loadExtension();
  const research = pi.commands.get('research');
  const notified = [];
  const ctx = { ui: { notify: (message) => notified.push(message) } };

  pi.sendUserMessage = async () => {
    throw new Error('dropped');
  };
  await research.handler('x', ctx);
  assert.equal(notified.length, 1);
  assert.match(notified[0], /could not start a turn/);
});

test('/agent spawns a Forge agent with the task tool, naming its definition', async () => {
  const { pi } = await loadExtension();
  const agent = pi.commands.get('agent');
  const notified = [];
  const ctx = { ui: { notify: (message) => notified.push(message) } };

  await agent.handler('research compare RAG vs fine-tuning', ctx);
  assert.equal(notified.length, 0);
  assert.equal(pi.sentMessages.length, 1);
  assert.match(pi.sentMessages[0], /task` tool/);
  assert.match(pi.sentMessages[0], /agent: "research"/);
  assert.match(pi.sentMessages[0], /compare RAG vs fine-tuning/);
  assert.match(pi.sentMessages[0], /\.omp\/agents\/research\.md/);
});

test('/agent without a goal still spawns the agent', async () => {
  const { pi } = await loadExtension();
  const agent = pi.commands.get('agent');
  const ctx = { ui: { notify: () => {} } };

  await agent.handler('research', ctx);
  assert.equal(pi.sentMessages.length, 1);
  assert.match(pi.sentMessages[0], /agent: "research"/);
});

test('/agent notifies instead of spawning an unknown agent', async () => {
  const { pi } = await loadExtension();
  const agent = pi.commands.get('agent');
  const notified = [];
  const ctx = { ui: { notify: (message) => notified.push(message) } };

  await agent.handler('no-such-agent do the thing', ctx);
  assert.equal(pi.sentMessages.length, 0);
  assert.equal(notified.length, 1);
  assert.match(notified[0], /No Forge agent named 'no-such-agent'/);
});

test('/agent with no args notifies usage', async () => {
  const { pi } = await loadExtension();
  const agent = pi.commands.get('agent');
  const notified = [];
  const ctx = { ui: { notify: (message) => notified.push(message) } };

  await agent.handler('', ctx);
  assert.equal(pi.sentMessages.length, 0);
  assert.match(notified[0], /Usage: \/agent <slug> <goal>/);
});
