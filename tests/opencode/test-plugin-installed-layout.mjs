import assert from 'node:assert/strict';
import { cpSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import test from 'node:test';

const __dirname = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(__dirname, '../..');

// Minimal stand-in for the OpenCode V2 plugin context, same shape as the
// one in test-plugin-agents.mjs: the agent editor's update creates the
// agent when the id is new, exactly like the real registry
// (packages/core/src/agent.ts: update seeds from Agent.Info.default).
function fakeCtx() {
  const agents = {};
  return {
    agents,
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
        callback({ list: () => [], get: () => undefined, add: () => {}, update: () => {}, remove: () => {} });
      },
    },
    mcp: {
      async transform(callback) {
        callback({ list: () => [], get: () => undefined, set: () => {}, update: () => {}, remove: () => {} });
      },
    },
    command: {
      async transform(callback) {
        callback({ add: () => {} });
      },
    },
    session: {
      async hook() {},
    },
  };
}

test('plugin loaded from a copied install tree still finds all 54 agents', async () => {
  // Simulates the real install layout: OpenCode clones the git plugin
  // into its package cache (~/.cache/opencode/packages/...) and imports
  // the plugin file from there, not from the repo checkout. The plugin
  // resolves agents/skills relative to its own file (import.meta.url),
  // so a copy anywhere must still register all 54 — if it resolved
  // them relative to the process cwd or a hardcoded repo path, the
  // transform would silently register nothing on a real install.
  const installDir = mkdtempSync(resolve(tmpdir(), 'forge-opencode-install-'));
  try {
    cpSync(resolve(repoRoot, '.opencode'), resolve(installDir, '.opencode'), { recursive: true });
    const copiedPlugin = resolve(installDir, '.opencode', 'plugins', 'forge-anything.js');
    const mod = await import(pathToFileURL(copiedPlugin).href + `?cachebust=${Date.now()}-${Math.random()}`);
    const plugin = mod.default;
    assert.equal(plugin.id, 'forge-anything', 'copied plugin must keep its id');

    const ctx = fakeCtx();
    await plugin.setup(ctx);

    assert.equal(Object.keys(ctx.agents).length, 54, 'every agent must register from the copied tree');
    for (const [slug, agent] of Object.entries(ctx.agents)) {
      assert.equal(agent.mode, 'all', `${slug} must be mode all to be listed`);
      assert.ok(agent.description && agent.description.length > 20, `${slug} needs a description`);
      assert.ok(agent.system.includes('# SOUL'), `${slug} system prompt must be the soul`);
    }
    assert.ok(ctx.agents['forge-ceo'], 'forge-ceo must register from the copied tree');
  } finally {
    rmSync(installDir, { recursive: true, force: true });
  }
});
