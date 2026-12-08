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

// OpenCode 2.4.5 V2 shape: role and content live on the message itself.
function userMessageV2(text) {
  return {
    id: 'msg-1',
    role: 'user',
    content: [{ type: 'text', text }],
  };
}

function firstUserText(event) {
  const firstUser = event.messages.find(
    (m) => m && m.info && m.info.role === 'user' && Array.isArray(m.parts)
  );
  return firstUser.parts.filter((p) => p.type === 'text').map((p) => p.text).join('\n');
}

function firstUserTextV2(event) {
  const firstUser = event.messages.find(
    (m) => (m?.role ?? m?.info?.role) === 'user' && Array.isArray(m?.content ?? m?.parts)
  );
  const parts = firstUser.content ?? firstUser.parts;
  return parts.filter((p) => p.type === 'text').map((p) => p.text).join('\n');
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

test('context hook prepends the bootstrap to a V2 first user message', async () => {
  // #253: OpenCode 2.4.5 delivers `{ id, role, content: [...] }`, not the
  // V1 `{ info: { role }, parts: [...] }` shape — the V1-only lookup
  // silently no-opped and the bootstrap never reached the model.
  const hook = await contextHook();
  const event = { messages: [userMessageV2('Let us make a react todo list')] };

  await hook(event);

  assert.equal(event.messages.length, 1);
  const text = firstUserTextV2(event);
  assert.match(text, /You have Forge Anything/);
  assert.match(text, /EXTREMELY_IMPORTANT/);
  assert.match(text, /Let us make a react todo list/);
  assert.ok(text.indexOf('You have Forge Anything') < text.indexOf('Let us make a react todo list'));
});

test('context hook does not inject twice on a V2 message', async () => {
  const hook = await contextHook();
  const event = { messages: [userMessageV2('Let us make a react todo list')] };

  await hook(event);
  const afterFirst = firstUserTextV2(event);
  await hook(event);
  const afterSecond = firstUserTextV2(event);

  assert.equal(afterSecond, afterFirst, 'second hook call must not duplicate the bootstrap');
  assert.equal((afterSecond.match(/You have Forge Anything/g) || []).length, 1);
});

test('context hook handles mixed V1 and V2 shapes in one event', async () => {
  const hook = await contextHook();
  const event = {
    messages: [
      { id: 'msg-0', role: 'assistant', content: [{ type: 'text', text: 'hi' }] },
      userMessage('Let us make a react todo list'),
      userMessageV2('second user turn'),
    ],
  };

  await hook(event);

  // The bootstrap lands on the first user message (V1 shape here) and
  // only there — the later V2 user message stays untouched.
  assert.match(firstUserText(event), /You have Forge Anything/);
  const v2Text = event.messages[2].content.map((p) => p.text).join('\n');
  assert.doesNotMatch(v2Text, /You have Forge Anything/);
});

test('context hook warns once when no user message is found', async () => {
  // #253: the silent return is what made the bug invisible — a missing
  // user message now logs one warning instead of returning quietly.
  const hook = await contextHook();
  const warnings = [];
  const origWarn = console.warn;
  console.warn = (...args) => warnings.push(args.join(' '));
  try {
    await hook({ messages: [{ id: 'msg-1', role: 'assistant', content: [{ type: 'text', text: 'hi' }] }] });
    await hook({ messages: [{ id: 'msg-2', role: 'assistant', content: [{ type: 'text', text: 'hi' }] }] });
  } finally {
    console.warn = origWarn;
  }
  assert.equal(warnings.length, 1, 'warning must be rate-limited to once');
  assert.match(warnings[0], /no user message found/);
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
