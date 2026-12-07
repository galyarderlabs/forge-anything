import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import test from 'node:test';

const __dirname = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(__dirname, '../..');
const pluginPath = resolve(repoRoot, '.opencode/plugins/forge-anything.js');
const agentsDir = resolve(repoRoot, '.opencode/agents');
const skillsDir = resolve(repoRoot, '.agents/skills');

// Minimal stand-in for the OpenCode V2 plugin context: records what the
// plugin registers through the agent/skill/command/mcp transforms and session hooks.
function fakeCtx(seedAgents = {}) {
  const agents = { ...seedAgents };
  const skills = {};
  const commands = {};
  const servers = {};
  const hooks = {};
  return {
    agents,
    skills,
    commands,
    servers,
    hooks,
    agent: {
      async transform(callback) {
        const editor = {
          list: () => Object.values(agents),
          get: (id) => agents[id],
          default: () => {},
          update(id, update) {
            if (!agents[id]) agents[id] = {};
            update(agents[id]);
          },
          remove: (id) => {
            delete agents[id];
          },
        };
        callback(editor);
      },
    },
    skill: {
      async transform(callback) {
        const editor = {
          list: () => Object.values(skills),
          get: (id) => skills[id],
          add: (skill) => {
            skills[skill.id] = skill;
          },
          update: (id, update) => {
            if (skills[id]) update(skills[id]);
          },
          remove: (id) => {
            delete skills[id];
          },
        };
        callback(editor);
      },
    },
    session: {
      async hook(name, callback) {
        hooks[name] = callback;
      },
    },
    command: {
      async transform(callback) {
        // The command editor has only add (packages/core/src/command.ts:
        // CommandEditor); there is no update/remove/list.
        const editor = {
          add: (definition) => {
            commands[definition.name] = definition;
          },
        };
        callback(editor);
      },
    },
    mcp: {
      async transform(callback) {
        const editor = {
          list: () => Object.entries(servers),
          get: (name) => servers[name],
          set: (name, config) => {
            servers[name] = config;
          },
          update: (name, update) => {
            if (servers[name]) update(servers[name]);
          },
          remove: (name) => {
            delete servers[name];
          },
        };
        callback(editor);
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

async function skillSlugs() {
  // Every SKILL.md under .agents/skills, including nested ones (8 under
  // playwright-pro/skills/): the id is the directory path relative to
  // .agents/skills with `/` as `-`.
  const slugs = [];
  const walk = async (dir, prefix) => {
    for (const entry of await readdir(dir, { withFileTypes: true })) {
      if (entry.isDirectory()) {
        // A directory literally named `skills` is a layout container, not
        // part of the skill's identity (same rule as the plugin).
        const id = entry.name === 'skills' ? prefix : (prefix ? `${prefix}-${entry.name}` : entry.name);
        await walk(resolve(dir, entry.name), id);
      } else if (entry.name === 'SKILL.md' && prefix) {
        slugs.push(prefix);
      }
    }
  };
  await walk(skillsDir, '');
  return slugs.sort();
}

test('setup registers every rendered agent as a native agent (mode all)', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx();
  await plugin.setup(ctx);

  const files = (await readdir(agentsDir)).filter((f) => f.endsWith('.md'));
  assert.ok(files.length === 54, `expected 54 agent renders, found ${files.length}`);
  assert.equal(Object.keys(ctx.agents).length, 54, 'every agent must be registered');

  for (const file of files) {
    const slug = file.slice(0, -3);
    const agent = ctx.agents[slug];
    assert.ok(agent, `agent ${slug} missing from the agent domain`);
    // Mode all, not subagent: OpenCode's selectable rule excludes mode
    // subagent from the Agents list and the Tab cycle, so subagent
    // registered fine but never showed up. Mode all keeps the agent
    // @mentionable and delegatable and also lists it.
    assert.equal(agent.mode, 'all', `${slug} must be mode all to be listed`);
    assert.ok(agent.description && agent.description.length > 20, `${slug} needs a description`);
    assert.match(agent.description, /Use when/, `${slug} description must say when to delegate`);
    assert.ok(agent.system.includes('# SOUL'), `${slug} system prompt must be the soul`);
  }
});

test('registered agents pass OpenCode\'s selectable rule', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx();
  await plugin.setup(ctx);

  // The upstream rule, packages/core/src/agent.ts: an agent is pickable
  // as the session agent only when mode !== 'subagent' and not hidden.
  // This test pins the exact rule that made mode subagent invisible.
  const selectable = (agent) => agent && agent.mode !== 'subagent' && !agent.hidden;
  assert.equal(Object.keys(ctx.agents).length, 54, 'every agent must be registered');
  for (const [slug, agent] of Object.entries(ctx.agents)) {
    assert.ok(selectable(agent), `${slug} must be selectable in the Agents list`);
  }
});

test('setup keeps pre-existing agents', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx({ custom: { description: 'mine', mode: 'subagent', system: 'do it' } });
  await plugin.setup(ctx);

  assert.equal(ctx.agents.custom.description, 'mine', 'pre-existing agent must survive');
  assert.ok(ctx.agents.research, 'rendered agents must be added alongside');
});

test('registered agent system matches the rendered file body', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx();
  await plugin.setup(ctx);

  const rendered = await readFile(resolve(agentsDir, 'research.md'), 'utf8');
  const body = rendered.replace(/^---\n[\s\S]*?\n---\n/, '').trim();
  assert.equal(ctx.agents.research.system, body, 'research system is the rendered body');
});

test('setup registers every skill under .agents/skills', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx();
  await plugin.setup(ctx);

  const slugs = await skillSlugs();
  assert.ok(slugs.length > 100, `expected the skill library, found ${slugs.length}`);
  assert.equal(
    Object.keys(ctx.skills).length,
    slugs.length,
    'every skill must be registered exactly once'
  );

  const bootstrap = ctx.skills['using-forge-anything'];
  assert.ok(bootstrap, 'using-forge-anything must be registered');
  assert.equal(bootstrap.name, 'using-forge-anything');
  assert.ok(bootstrap.description.length > 20, 'bootstrap skill needs a description');
  assert.equal(bootstrap.path, resolve(skillsDir, 'using-forge-anything', 'SKILL.md'));
  assert.match(bootstrap.content, /operating protocols/, 'skill body must be registered');

  // A folded block-scalar description (`description: >`) must register
  // as the folded text, not the bare `>` marker.
  const companyCreator = ctx.skills['company-creator'];
  assert.ok(companyCreator, 'company-creator must be registered');
  assert.match(companyCreator.description, /Create agent company packages/, 'folded description must be unfolded');
  assert.doesNotMatch(companyCreator.description, /^>$/, 'description must not be the block marker');

  // A nested skill registers under its path-derived id.
  const testrail = ctx.skills['playwright-pro-testrail'];
  assert.ok(testrail, 'nested playwright-pro-testrail must be registered');
  assert.equal(testrail.name, 'testrail');
  assert.equal(testrail.path, resolve(skillsDir, 'playwright-pro/skills/testrail/SKILL.md'));

  for (const slug of slugs) {
    const skill = ctx.skills[slug];
    assert.ok(skill, `skill ${slug} missing from the skill domain`);
    assert.equal(skill.id, slug, `${slug} id must be its directory name`);
    assert.ok(skill.description.length > 10, `${slug} needs a description`);
    assert.ok(skill.path.endsWith('/SKILL.md'), `${slug} path must be its SKILL.md`);
    assert.ok(skill.content.length > 0, `${slug} needs a body`);
    // The leading frontmatter block must be stripped; the body itself
    // may legitimately show a frontmatter example (writing-skills does).
    assert.ok(!skill.content.startsWith('---'), `${slug} body must not carry its frontmatter block`);
  }
});

test('setup registers the forge-anything MCP server', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx();
  await plugin.setup(ctx);

  const server = ctx.servers['forge-anything'];
  assert.ok(server, 'forge-anything MCP server must be registered');
  assert.equal(server.type, 'local', 'MCP server must be a local stdio server');
  assert.deepEqual(server.command, ['forge-anything', 'mcp'], 'MCP server must run forge-anything mcp');
  assert.equal(server.enabled, true, 'MCP server must be enabled');
});

test('setup registers the bootstrap context hook', async () => {
  const plugin = await loadPlugin();
  const ctx = fakeCtx();
  await plugin.setup(ctx);

  assert.equal(typeof ctx.hooks.context, 'function', 'plugin must register the session context hook');
});
