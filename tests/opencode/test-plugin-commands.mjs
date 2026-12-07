import assert from 'node:assert/strict';
import { cpSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { readdir, readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import test from 'node:test';

const __dirname = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(__dirname, '../..');
const pluginPath = resolve(repoRoot, '.opencode/plugins/forge-anything.js');
const commandsDir = resolve(repoRoot, '.opencode/commands');

// Minimal stand-in for the OpenCode V2 plugin context, same shape as the
// one in test-plugin-agents.mjs: the command editor has only `add`
// (packages/core/src/command.ts: CommandEditor), and the Promise adapter
// (packages/plugin/src/promise/adapter.ts: command.transform) wraps the
// Promise a command's execute returns into an Effect — so session.prompt
// here is an async function whose returned Promise the execute passes
// straight through, exactly like the real adapter receives it.
function fakeCtx(seedCommands = {}) {
  const commands = { ...seedCommands };
  const promptCalls = [];
  return {
    commands,
    promptCalls,
    agent: {
      async transform(callback) {
        callback({ list: () => [], get: () => undefined, default: () => {}, update: () => {}, remove: () => {} });
      },
    },
    skill: {
      async transform(callback) {
        callback({ list: () => [], get: () => undefined, add: () => {}, update: () => {}, remove: () => {} });
      },
    },
    command: {
      async transform(callback) {
        const editor = {
          add: (definition) => {
            commands[definition.name] = definition;
          },
        };
        callback(editor);
      },
    },
    session: {
      async hook() {},
      async prompt(input) {
        promptCalls.push(input);
        return {};
      },
    },
    mcp: {
      async transform(callback) {
        callback({ list: () => [], get: () => undefined, set: () => {}, update: () => {}, remove: () => {} });
      },
    },
  };
}

async function loadPlugin() {
  const mod = await import(pathToFileURL(pluginPath).href + `?cachebust=${Date.now()}-${Math.random()}`);
  const plugin = mod.default;
  assert.equal(typeof plugin.id, 'string', 'plugin default export must have a string id');
  assert.ok(plugin.id.length > 0, 'plugin id must not be empty');
  assert.equal(typeof plugin.setup, 'function', 'plugin default export must have a setup function');
  return plugin;
}

function stripFrontmatter(content) {
  const match = content.match(/^---\n[\s\S]*?\n---\n([\s\S]*)$/);
  return match ? match[1].trim() : content.trim();
}

function frontmatterDescription(content) {
  const match = content.match(/^---\n([\s\S]*?)\n---\n/);
  if (!match) return undefined;
  const line = match[1].split('\n').find((l) => l.startsWith('description:'));
  if (!line) return undefined;
  return line.slice('description:'.length).trim().replace(/^["']|["']$/g, '');
}

test('setup registers every rendered command as a native command', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx();
  await plugin.setup(ctx);

  const files = (await readdir(commandsDir)).filter((f) => f.endsWith('.md'));
  assert.ok(files.length === 30, `expected 30 command renders, found ${files.length}`);
  assert.equal(Object.keys(ctx.commands).length, 30, 'every command must be registered');

  for (const file of files) {
    const name = file.slice(0, -3);
    const command = ctx.commands[name];
    assert.ok(command, `command ${name} missing from the command domain`);
    assert.equal(command.name, name, `${name} name must be its file slug`);
    const rendered = await readFile(resolve(commandsDir, file), 'utf8');
    const description = frontmatterDescription(rendered);
    assert.ok(description && description.length > 10, `${name} needs a frontmatter description`);
    assert.equal(command.description, description, `${name} description must be the rendered frontmatter`);
    assert.equal(typeof command.execute, 'function', `${name} needs an execute function`);
    assert.ok(stripFrontmatter(rendered).includes('$ARGUMENTS'), `${name} template must take $ARGUMENTS`);
  }
});

test('command execute substitutes $ARGUMENTS and prompts the session', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx();
  await plugin.setup(ctx);

  const rendered = await readFile(resolve(commandsDir, 'research.md'), 'utf8');
  const template = stripFrontmatter(rendered);
  assert.ok(template.includes('$ARGUMENTS'), 'research template must take $ARGUMENTS');

  await ctx.commands.research.execute({
    sessionID: 'session-1',
    prompt: { text: 'my topic', files: [], agents: [], skills: [] },
    delivery: 'steer',
  });

  assert.equal(ctx.promptCalls.length, 1, 'execute must prompt the session exactly once');
  const call = ctx.promptCalls[0];
  assert.equal(call.sessionID, 'session-1', 'prompt must go to the invoking session');
  assert.equal(call.delivery, 'steer', 'prompt must carry the requested delivery mode');
  assert.deepEqual(call.files, [], 'prompt attachments must pass through');
  assert.equal(call.text, template.replaceAll('$ARGUMENTS', () => 'my topic'), 'prompt text must be the template with arguments substituted');
  assert.doesNotMatch(call.text, /\$ARGUMENTS/, 'no $ARGUMENTS placeholder may survive substitution');
});

test('command execute with no arguments sends the bare template', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx();
  await plugin.setup(ctx);

  const rendered = await readFile(resolve(commandsDir, 'ceo.md'), 'utf8');
  const template = stripFrontmatter(rendered);

  await ctx.commands.ceo.execute({
    sessionID: 'session-1',
    prompt: { text: '', files: [], agents: [], skills: [] },
    delivery: 'queue',
  });

  assert.equal(ctx.promptCalls.length, 1, 'execute must prompt the session exactly once');
  assert.equal(ctx.promptCalls[0].delivery, 'queue', 'prompt must carry the requested delivery mode');
  assert.equal(ctx.promptCalls[0].text, template.replaceAll('$ARGUMENTS', () => ''), 'bare invocation must substitute an empty argument');
});

test('setup keeps pre-existing commands', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx({ custom: { name: 'custom', description: 'mine', execute: async () => {} } });
  await plugin.setup(ctx);

  assert.equal(ctx.commands.custom.description, 'mine', 'pre-existing command must survive');
  assert.ok(ctx.commands.research, 'rendered commands must be added alongside');
});

test('plugin loaded from a copied install tree still finds all 30 commands', async () => {
  // Simulates the real install layout: OpenCode clones the git plugin
  // into its package cache (~/.cache/opencode/packages/...) and imports
  // the plugin file from there, not from the repo checkout. The plugin
  // resolves commands relative to its own file (import.meta.url), so a
  // copy anywhere must still register all 30 — if it resolved them
  // relative to the process cwd or a hardcoded repo path, the transform
  // would silently register nothing on a real install. This is the
  // layout that made the shipped .opencode/commands/ files dead weight
  // before #244: the directory is inside the npm cache, never scanned.
  const installDir = mkdtempSync(resolve(tmpdir(), 'forge-opencode-install-'));
  try {
    cpSync(resolve(repoRoot, '.opencode'), resolve(installDir, '.opencode'), { recursive: true });
    // A template without $ARGUMENTS must get the arguments appended
    // after it (same as OpenCode's own built-in commands), not dropped.
    writeFileSync(
      resolve(installDir, '.opencode', 'commands', 'zzz-noargs.md'),
      '---\ndescription: "Synthetic command with no placeholder"\n---\n\nDo the thing.\n',
    );
    const copiedPlugin = resolve(installDir, '.opencode', 'plugins', 'forge-anything.js');
    const mod = await import(pathToFileURL(copiedPlugin).href + `?cachebust=${Date.now()}-${Math.random()}`);
    const plugin = mod.default;
    assert.equal(plugin.id, 'forge-anything', 'copied plugin must keep its id');

    const ctx = fakeCtx();
    await plugin.setup(ctx);

    assert.equal(Object.keys(ctx.commands).length, 31, 'every command must register from the copied tree');
    assert.ok(ctx.commands.research, 'research must register from the copied tree');
    assert.ok(ctx.commands['zzz-noargs'], 'synthetic no-placeholder command must register from the copied tree');

    await ctx.commands['zzz-noargs'].execute({
      sessionID: 'session-1',
      prompt: { text: 'extra words', files: [], agents: [], skills: [] },
      delivery: 'steer',
    });
    assert.equal(ctx.promptCalls.length, 1, 'execute must prompt the session exactly once');
    assert.equal(
      ctx.promptCalls[0].text,
      'Do the thing.\n\nextra words',
      'arguments must be appended after a template with no $ARGUMENTS',
    );
  } finally {
    rmSync(installDir, { recursive: true, force: true });
  }
});
