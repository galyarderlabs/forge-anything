/**
 * Forge Anything plugin for OpenCode.ai (V2).
 *
 * Default-exports `{ id, setup }` — the shape OpenCode 2.x loads. The
 * loader (packages/core/src/plugin/module.ts) decodes the default export
 * against `{ id: string, effect: fn } | { id: string, setup: fn }` and
 * ignores named exports, so the V1 `export const ForgeAnythingPlugin`
 * never ran. No `@opencode/plugin` dependency: the loader accepts the
 * plain object, so there is no package version to pin against the
 * user's OpenCode release.
 *
 * What it does, ported from the V1 implementation:
 * - registers the 54 rendered agents (.opencode/agents/*.md) as native
 *   OpenCode agents via `ctx.agent.transform` (the V1 `config` hook),
 *   with `mode: "all"`: a `subagent` never appears in the Agents list
 *   or the Tab cycle — OpenCode only lets the session pick agents whose
 *   mode is not `subagent` (packages/core/src/agent.ts: `selectable`)
 *   — so mode `subagent` made all 54 invisible where the operator
 *   looks, even though the transform registered them. Mode `all`
 *   keeps them @mentionable and delegatable as subagents and also
 *   lists them and makes them Tab-switchable;
 * - registers the 30 rendered commands (.opencode/commands/*.md) as
 *   native OpenCode slash commands via `ctx.command.transform`:
 *   OpenCode reads file commands only from config-entry directories
 *   (project/global `.opencode/commands/`), never from inside an
 *   installed plugin package, so the files alone never registered
 *   (#244);
 * - registers every skill under `.agents/skills` via
 *   `ctx.skill.transform` (V2 has no skills-paths API, so the V1 silo
 *   path injection becomes one registration per skill);
 * - registers the forge-anything MCP server via `ctx.mcp.transform`
 *   (plugins manage MCP servers only through transforms — the server
 *   used to live only in .opencode/opencode.json, which applies solely
 *   inside the repo directory, so other projects got no MCP);
 * - injects the using-forge-anything bootstrap into the first user
 *   message via `ctx.session.hook("context")` (the V1
 *   `experimental.chat.messages.transform` hook). Only `context`: title,
 *   generate, and compaction requests do not need the bootstrap.
 */

import path from 'path';
import fs from 'fs';
import { fileURLToPath } from 'url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));

// The plugin file lives at <package>/.opencode/plugins/, so the package
// root is two levels up. Skills and agents resolve from the installed
// package, not from the session directory.
const repoRoot = path.resolve(__dirname, '../../');

const extractAndStripFrontmatter = (content) => {
  const match = content.match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/);
  if (!match) return { frontmatter: {}, content };

  const frontmatterStr = match[1];
  const body = match[2];
  const frontmatter = {};
  const lines = frontmatterStr.split('\n');

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const colonIdx = line.indexOf(':');
    if (colonIdx <= 0) continue;
    const key = line.slice(0, colonIdx).trim();
    let value = line.slice(colonIdx + 1).trim();
    // YAML block scalar (`>`, `>-`, `|`, ...): the value continues on
    // the indented lines below. Folded (>) joins with spaces, literal
    // (|) keeps newlines. 25 skills write `description: >`, so without
    // this the description registers as the bare `>` marker — and the
    // continuation lines would be misread as top-level keys.
    const block = value.match(/^([>|])([+-]?)$/);
    if (block) {
      const folded = block[1] === '>';
      const collected = [];
      while (i + 1 < lines.length && (lines[i + 1] === '' || /^\s/.test(lines[i + 1]))) {
        i++;
        collected.push(lines[i].replace(/^\s+/, ''));
      }
      value = folded
        ? collected.join('\n').replace(/(?<!\n)\n(?!\n)/g, ' ').replace(/\n{2,}/g, '\n\n').trim()
        : collected.join('\n').trim();
    } else {
      value = value.replace(/^["']|["']$/g, '');
    }
    frontmatter[key] = value;
  }

  return { frontmatter, content: body };
};

const getBootstrapContent = () => {
  // Bootstrap always comes from the using-forge-anything skill, at its
  // post-4.10.0 path. (The V1 candidates — Executive/skills and
  // skills/ at the repo root — have been dead since the move to
  // .agents/skills/; with them the bootstrap returned null and no
  // injection happened.)
  const skillPath = path.join(repoRoot, '.agents', 'skills', 'using-forge-anything', 'SKILL.md');
  if (!fs.existsSync(skillPath)) return null;

  const fullContent = fs.readFileSync(skillPath, 'utf8');
  const { content } = extractAndStripFrontmatter(fullContent);

  const toolMapping = `**Tool Mapping for OpenCode:**
When skills reference tools you don't have, substitute OpenCode equivalents:
- \`TodoWrite\`  \`todowrite\`
- \`Task\` tool with subagents  Use OpenCode's subagent system (@mention)
- \`Skill\` tool  OpenCode's native \`skill\` tool
- \`Read\`, \`Write\`, \`Edit\`, \`Bash\`  Your native tools`;

  return `<EXTREMELY_IMPORTANT>
You have Forge Anything.

${content}

${toolMapping}
</EXTREMELY_IMPORTANT>`;
};

const getAgents = () => {
  // Agents ship as .opencode/agents/*.md, rendered from agents/*/SOUL.md
  // by scripts/sync-agents.py. The plugin injects them as native
  // OpenCode agents, the same way Claude Code reads
  // .claude/agents/ through its plugin manifest. Mode is `all`, not
  // `subagent`: OpenCode's `selectable` rule (packages/core/src/agent.ts)
  // excludes mode `subagent` from the Agents list and the Tab cycle, so
  // `subagent` registered fine but never showed up.
  const agentsDir = path.join(repoRoot, '.opencode', 'agents');
  if (!fs.existsSync(agentsDir)) return {};
  const agents = {};
  for (const file of fs.readdirSync(agentsDir).sort()) {
    if (!file.endsWith('.md')) continue;
    const slug = file.slice(0, -3);
    const { frontmatter, content } = extractAndStripFrontmatter(
      fs.readFileSync(path.join(agentsDir, file), 'utf8')
    );
    if (!frontmatter.description || frontmatter.mode !== 'all') continue;
    agents[slug] = {
      description: frontmatter.description,
      mode: 'all',
      prompt: content.trim(),
    };
  }
  return agents;
};

const getSkills = () => {
  // Every skill under .agents/skills, registered one by one: V2 has no
  // skills-paths API, so the V1 silo-directory injection
  // (<silo>/skills for 17 pre-4.10.0 silos) becomes per-skill
  // registration with its file path and body. The walk is recursive —
  // the V1 path scan found nested skills too (8 under
  // playwright-pro/skills/); a nested skill's id is its path relative
  // to .agents/skills with `/` as `-` (playwright-pro-testrail), so it
  // can never collide with a top-level skill's bare name.
  const skillsDir = path.join(repoRoot, '.agents', 'skills');
  if (!fs.existsSync(skillsDir)) return [];
  const skills = [];
  const walk = (dir, prefix) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        // A directory literally named `skills` is a layout container,
        // not part of the skill's identity: playwright-pro/skills/
        // testrail registers as playwright-pro-testrail.
        const next = entry.name === 'skills' ? prefix : (prefix ? `${prefix}-${entry.name}` : entry.name);
        walk(full, next);
      } else if (entry.name === 'SKILL.md' && prefix) {
        const { frontmatter, content } = extractAndStripFrontmatter(
          fs.readFileSync(full, 'utf8')
        );
        if (!frontmatter.name || !frontmatter.description) continue;
        skills.push({
          id: prefix,
          name: frontmatter.name,
          description: frontmatter.description,
          path: full,
          content: content.trim(),
        });
      }
    }
  };
  walk(skillsDir, '');
  return skills;
};

// Same shape as OpenCode's own built-in command plugin
// (packages/core/src/plugin/command.ts: append): substitute the typed
// arguments where the template asks for them; when a template has no
// $ARGUMENTS placeholder, append the arguments after it instead of
// dropping them.
const appendArguments = (template, input) => {
  const value = input.trim();
  if (template.includes('$ARGUMENTS')) return template.replaceAll('$ARGUMENTS', () => value);
  return [template, value].filter(Boolean).join('\n\n');
};

const getCommands = () => {
  // Commands ship as .opencode/commands/*.md, rendered from
  // .agents/commands/*.md by scripts/sync-commands.py. OpenCode reads
  // file commands only from config-entry directories (project/global
  // .opencode/commands/), never from inside an installed plugin
  // package (packages/core/src/config/plugin/command.ts:
  // sourceDirectories + loadDirectory) — so the plugin must register
  // them through ctx.command.transform, or they never appear (#244).
  const commandsDir = path.join(repoRoot, '.opencode', 'commands');
  if (!fs.existsSync(commandsDir)) return [];
  const commands = [];
  for (const file of fs.readdirSync(commandsDir).sort()) {
    if (!file.endsWith('.md')) continue;
    const { frontmatter, content } = extractAndStripFrontmatter(
      fs.readFileSync(path.join(commandsDir, file), 'utf8')
    );
    if (!frontmatter.description) continue;
    commands.push({
      name: file.slice(0, -3),
      description: frontmatter.description,
      template: content.trim(),
    });
  }
  return commands;
};

// Prepend the bootstrap to the first user message, exactly once. The
// V2 `context` hook receives one mutable event instead of separate
// input/output objects, and its messages carry the V2 shape
// `{ id, role, content: [...] }` — not the V1 shape
// `{ info: { role }, parts: [...] }` this function used to assume. On
// OpenCode 2.4.5 the V1-only lookup found no user message and returned
// silently, so the bootstrap never reached the model (#253). Both
// shapes are handled here so an older OpenCode keeps working too.
// Not every message carries the fields we read, so every access is
// guarded, and the hook itself never throws: a failed injection
// degrades to "no bootstrap", never to a dead chat. A missing user
// message is logged once instead of failing silently again.
let _noUserMessageWarned = false;

const roleOf = (m) => m?.role ?? m?.info?.role;
const partsOf = (m) => m?.content ?? m?.parts;

const injectBootstrap = (bootstrap, messages) => {
  if (!bootstrap || !Array.isArray(messages) || !messages.length) return;
  const firstUser = messages.find(
    (m) => roleOf(m) === 'user' && Array.isArray(partsOf(m)) && partsOf(m).length > 0
  );
  if (!firstUser) {
    if (!_noUserMessageWarned) {
      _noUserMessageWarned = true;
      console.warn(
        '[forge-anything] context hook: no user message found, bootstrap not injected'
      );
    }
    return;
  }
  const parts = partsOf(firstUser);
  if (parts.some((p) => p && p.type === 'text' && typeof p.text === 'string' && p.text.includes('EXTREMELY_IMPORTANT'))) return;
  parts.unshift({ type: 'text', text: bootstrap });
};

export default {
  id: 'forge-anything',
  async setup(ctx) {
    // Load external data before registering: transform callbacks must
    // stay synchronous, cheap, and free of one-time side effects.
    const bootstrap = getBootstrapContent();
    const agents = getAgents();
    const skills = getSkills();
    const commands = getCommands();

    // Agents on the agent domain. editor.update creates the agent when
    // the id is new, so this both adds and overrides. Mode `all`: the
    // agent stays @mentionable and delegatable as a subagent, and also
    // appears in the Agents list and the Tab cycle (mode `subagent`
    // never does — see getAgents above).
    await ctx.agent.transform((editor) => {
      for (const [slug, agent] of Object.entries(agents)) {
        editor.update(slug, (draft) => {
          draft.description = agent.description;
          draft.mode = 'all';
          draft.system = agent.prompt;
        });
      }
    });

    // Skills on the skill domain, one registration per skill.
    await ctx.skill.transform((editor) => {
      for (const skill of skills) {
        editor.add(skill);
      }
    });

    // Commands on the command domain. editor.add is the only method the
    // command editor has (packages/core/src/command.ts: CommandEditor);
    // there is no update/remove/list. execute returns the
    // ctx.session.prompt call: the Promise adapter
    // (packages/plugin/src/promise/adapter.ts: command.transform)
    // wraps the returned Promise into an Effect, so returning the
    // prompt call directly is the documented shape
    // (opencode.ai/docs/build/plugins/server). The template's
    // $ARGUMENTS placeholder takes the typed arguments; a template
    // without it gets the arguments appended instead (same as
    // OpenCode's own built-in commands).
    await ctx.command.transform((editor) => {
      for (const cmd of commands) {
        editor.add({
          name: cmd.name,
          description: cmd.description,
          execute: (input) =>
            ctx.session.prompt({
              ...input.prompt,
              sessionID: input.sessionID,
              text: appendArguments(cmd.template, input.prompt.text ?? ''),
              delivery: input.delivery,
            }),
        });
      }
    });

    // MCP server on the mcp domain. Same config as
    // .opencode/opencode.json (local `forge-anything mcp`, enabled), but
    // registered by the plugin so every project gets it, not only the
    // repo directory the opencode.json lives in. `editor.set` adds or
    // replaces the server; OpenCode reconciles the connection from it.
    await ctx.mcp.transform((editor) => {
      editor.set('forge-anything', {
        type: 'local',
        command: ['forge-anything', 'mcp'],
        enabled: true,
      });
    });

    // Bootstrap on the session domain, before every agent model request.
    // Never throws: a context-hook throw aborts the user's request, so a
    // failed injection logs to the server log and degrades to no
    // bootstrap instead of breaking the chat.
    await ctx.session.hook('context', (event) => {
      try {
        injectBootstrap(bootstrap, event && event.messages);
      } catch (err) {
        console.error('[forge-anything] context hook failed:', err);
      }
    });
  },
};
