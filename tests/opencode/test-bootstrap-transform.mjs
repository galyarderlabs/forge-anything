import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import test from 'node:test';

const __dirname = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(__dirname, '../..');
const pluginPath = resolve(repoRoot, '.opencode/plugins/forge-anything.js');
const bootstrapPath = resolve(repoRoot, '.agents/skills/using-forge-anything/SKILL.md');

// Same minimal V2 context stand-in as test-plugin-agents.mjs: the setup
// registers the bootstrap on the session `context` hook, and the tests
// drive that hook with fake request events.
function fakeCtx() {
  const hooks = {};
  return {
    hooks,
    agent: {
      async transform() {},
    },
    skill: {
      async transform() {},
    },
    session: {
      async hook(name, callback) {
        hooks[name] = callback;
      },
    },
    mcp: {
      async transform() {},
    },
    command: {
      async transform() {},
    },
  };
}

async function contextHook() {
  const mod = await import(pathToFileURL(pluginPath).href + `?cachebust=${Date.now()}-${Math.random()}`);
  const plugin = mod.default;
  assert.equal(typeof plugin.id, 'string', 'plugin default export must have a string id');
  assert.equal(typeof plugin.setup, 'function', 'plugin default export must have a setup function');
  const ctx = fakeCtx();
  await plugin.setup(ctx);
  const hook = ctx.hooks.context;
  assert.equal(typeof hook, 'function', 'plugin must register the session context hook');
  return hook;
}

function userMessage(text) {
  return {
    info: { role: 'user' },
    parts: [{ type: 'text', text }],
  };
}

function firstUserText(event) {
  const firstUser = event.messages.find(
    (m) => m && m.info && m.info.role === 'user' && Array.isArray(m.parts)
  );
  return firstUser.parts.filter((p) => p.type === 'text').map((p) => p.text).join('\n');
}

test('context hook prepends the bootstrap to the first user message', async () => {
  const hook = await contextHook();
  const event = { messages: [userMessage('Let us make a react todo list')] };

  await hook(event);

  assert.equal(event.messages.length, 1);
  const text = firstUserText(event);
  assert.match(text, /You have Forge Anything/);
  assert.match(text, /EXTREMELY_IMPORTANT/);
  assert.match(text, /Let us make a react todo list/);
  // Bootstrap comes first, the user prompt stays intact after it.
  assert.ok(text.indexOf('You have Forge Anything') < text.indexOf('Let us make a react todo list'));
});

test('context hook skips messages without info instead of throwing', async () => {
  const hook = await contextHook();
  // OpenCode 2.4.5 sends messages that carry no `info` — the unguarded
  // `m.info.role` threw `undefined is not an object` and broke the chat.
  const event = {
    messages: [
      { parts: [{ type: 'text', text: 'no info here' }] },
      {},
      userMessage('Let us make a react todo list'),
    ],
  };

  await hook(event);

  const text = firstUserText(event);
  assert.match(text, /You have Forge Anything/);
  assert.match(text, /Let us make a react todo list/);
});

test('context hook tolerates an event without a messages array', async () => {
  const hook = await contextHook();

  await hook({});
  await hook({ messages: undefined });
  await hook(undefined);
});

test('context hook does not inject twice on a second call', async () => {
  const hook = await contextHook();
  const event = { messages: [userMessage('Let us make a react todo list')] };

  await hook(event);
  const afterFirst = firstUserText(event);
  await hook(event);
  const afterSecond = firstUserText(event);

  assert.equal(afterSecond, afterFirst, 'second hook call must not duplicate the bootstrap');
  assert.equal((afterSecond.match(/You have Forge Anything/g) || []).length, 1);
});

test('context hook leaves messages without a user prompt alone', async () => {
  const hook = await contextHook();
  const event = { messages: [] };
  await hook(event);
  assert.equal(event.messages.length, 0);

  const noParts = { messages: [{ info: { role: 'user' }, parts: [] }] };
  await hook(noParts);
  assert.equal(noParts.messages[0].parts.length, 0);
});

test('injected bootstrap is the using-forge-anything skill body', async () => {
  const hook = await contextHook();
  const event = { messages: [userMessage('hello')] };
  await hook(event);
  const text = firstUserText(event);

  const skill = await readFile(bootstrapPath, 'utf8');
  const body = skill.replace(/^---\n[\s\S]*?\n---\n/, '').trim();
  // A distinctive line from the skill body must survive into the injection.
  const probe = body.split('\n').find((line) => line.trim().length > 40);
  assert.ok(probe, 'skill body has no long line to probe with');
  assert.ok(text.includes(probe.trim()), 'injected bootstrap is not the skill body');
  // Frontmatter must be stripped, not injected: the name line from the
  // frontmatter block must not appear in the injection.
  assert.doesNotMatch(text, /name: using-forge-anything/);
});
