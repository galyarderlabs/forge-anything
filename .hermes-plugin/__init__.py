import json
import logging
import os
import re
from pathlib import Path

BOOTSTRAP_MARKER = "forge-anything:using-forge-anything bootstrap for hermes"

# Forge command names that collide with Hermes built-ins. Hermes skips a
# plugin command whose name a built-in already owns (verified on Hermes
# v1.0.4, 15 Dec 2026: /plan and /review were silently dropped), so those
# two register namespaced on Hermes only. Every other harness keeps the
# plain names from rendered.json.
HERMES_COMMAND_RENAMES = {"plan": "forge-plan", "review": "forge-review"}

# Sessions whose bootstrap was compacted away and must be re-injected on
# their next turn. Armed by the post_compaction hook, delivered by
# pre_llm_call (see _on_compaction). An insertion-ordered dict, not a
# set: there is no session-delete hook in the Hermes API surface this
# plugin targets, so a session that is compacted and then deleted
# without another turn would otherwise leave its id here forever.
# The cap is only a backstop — the set is normally 0-2 entries, since
# each mark is consumed on the session's next turn.
_PENDING_BOOTSTRAP_MAX = 512
_PENDING_BOOTSTRAP: dict[str, None] = {}

# Slash-command text whose inject_message was refused, keyed by session.
# Gateway/mobile/web sessions refuse injection unless the operator granted
# allow_gateway_injection (disabled by default in Hermes), so /agent and
# every Forge command died with "could not be injected" there while bare
# /agent (a plain reply) worked. The fallback queues the text here and
# pre_llm_call delivers it as context on the session's next turn.
_PENDING_INJECT_MAX = 512
_PENDING_INJECT: dict[str, str] = {}


def _queue_pending_inject(session_id, session_key, text) -> bool:
    key = session_id or session_key
    if not key:
        return False
    _PENDING_INJECT[key] = text
    if len(_PENDING_INJECT) > _PENDING_INJECT_MAX:
        _PENDING_INJECT.pop(next(iter(_PENDING_INJECT)))
    return True


def _on_compaction(
    session_id=None, kind=None, reason=None, old_session_id=None, **kwargs
):
    """Arm a bootstrap re-injection after a compaction.

    Hermes' post_compaction hook (main, 18 Oct 2026) is an observer: its
    return value is ignored and it cannot put text into the model's
    context. The working pattern is to record the session here and let
    the next pre_llm_call deliver the bootstrap. Only the kinds that
    rewrite the transcript arm it — prune_tool_results only drops tool
    results, and provider_native compaction happens on the provider's
    side. The session_id here is the session holding the compacted
    transcript now, so a rotation is already followed; the old id is
    dropped from the pending set because no future turn arrives under
    it — a mark for it could never be delivered.
    """
    if old_session_id:
        _PENDING_BOOTSTRAP.pop(old_session_id, None)
    if kind in ("summarize", "micro_summarize") and session_id:
        _PENDING_BOOTSTRAP[session_id] = None
        if len(_PENDING_BOOTSTRAP) > _PENDING_BOOTSTRAP_MAX:
            _PENDING_BOOTSTRAP.pop(next(iter(_PENDING_BOOTSTRAP)))


def _skills_dir() -> str:
    """Locate the stock skills/ tree for either supported install layout.

    - git-clone install (`hermes plugins install galyarderlabs/forge-anything`): the plugin
      dir is the repo root, so `.hermes-plugin/` and `skills/` are siblings and
      this module resolves `../skills`.
    - flattened install (plugin files copied to the plugin dir root): `skills/`
      sits next to this module.

    Raises loudly when neither matches — a bootstrap that silently skips is how
    a broken install masquerades as a working one.
    """
    here = os.path.dirname(os.path.realpath(__file__))
    candidates = (
        os.path.realpath(os.path.join(here, "..", ".agents", "skills")),
        os.path.realpath(os.path.join(here, ".agents", "skills")),
    )
    for cand in candidates:
        if os.path.isfile(os.path.join(cand, "using-forge-anything", "SKILL.md")):
            return cand
    raise RuntimeError(
        "forge-anything plugin: cannot find the .agents/skills/ tree "
        f"(looked at {candidates}). Reinstall with "
        "`hermes plugins install galyarderlabs/forge-anything`."
    )


def _strip_frontmatter(content: str) -> str:
    match = re.match(r"^---\n[\s\S]*?\n---\n([\s\S]*)$", content)
    return (match.group(1) if match else content).strip()


def _frontmatter_value(content: str, key: str) -> str:
    """Return a flat ``key: value`` scalar from a SKILL.md frontmatter block.

    Hermes reads a skill's description from ``register_skill``'s ``description``
    argument, which defaults to "" — registering only the path left every stock
    skill with a blank description in the skill catalogue, so the model had
    nothing to select on. Stock frontmatter is a flat block of single-line
    scalars, so a line scan covers it without a YAML dependency.
    """
    match = re.match(r"^---\n([\s\S]*?)\n---\n", content)
    if not match:
        return ""
    for line in match.group(1).splitlines():
        name, sep, value = line.partition(":")
        if sep and name.strip() == key:
            return value.strip().strip("\"'")
    return ""


def _build_bootstrap(skills_dir: str) -> str:
    with open(
        os.path.join(skills_dir, "using-forge-anything", "SKILL.md"),
        encoding="utf-8",
    ) as f:
        body = _strip_frontmatter(f.read())

    tools_path = os.path.join(
        skills_dir, "using-forge-anything", "references", "hermes-tools.md"
    )
    with open(tools_path, encoding="utf-8") as f:
        tool_mapping = f.read().strip()

    return (
        f"<EXTREMELY_IMPORTANT>\n"
        f"{BOOTSTRAP_MARKER}\n\n"
        f"You have Forge Anything.\n\n"
        f"The using-forge-anything skill below is already loaded for this "
        f"session. Follow it; do not load it again.\n\n"
        f"{body}\n\n"
        f"## Loading Skills on Hermes\n\n"
        f"Skills are registered with Hermes' native loader: "
        f'invoke one with `skill_view("forge-anything:skill-name")` '
        f'(for example `skill_view("forge-anything:brainstorming")`). '
        f"If a namespaced lookup returns 'not found', read the file "
        f"directly instead:\n"
        f'`read_file("{skills_dir}/skill-name/SKILL.md")`\n\n'
        f"Skills directory: `{skills_dir}`\n\n"
        f"{tool_mapping}\n"
        f"</EXTREMELY_IMPORTANT>"
    )


def _commands_file() -> str | None:
    """Locate .agents/commands/rendered.json for either supported install layout.

    Same two layouts as _skills_dir: the plugin dir is the repo root in a
    git-clone install, or the plugin files sit flattened in the plugin dir
    root. Returns None when the file is absent (an older checkout): commands
    are additive, so the plugin keeps working without them.

    The path used to be docs/commands/rendered.json; commit 5d6819cb moved
    the renders into .agents/ and this lookup was never moved with it, so
    the plugin silently registered zero commands until this fix.
    """
    here = os.path.dirname(os.path.realpath(__file__))
    candidates = (
        os.path.realpath(
            os.path.join(here, "..", ".agents", "commands", "rendered.json")
        ),
        os.path.realpath(
            os.path.join(here, ".agents", "commands", "rendered.json")
        ),
    )
    for cand in candidates:
        if os.path.isfile(cand):
            return cand
    return None


def _agents_dir() -> str | None:
    """Locate the stock .agents/agents/ for either supported install layout.

    Same two layouts as _skills_dir: the plugin dir is the repo root in a
    git-clone install, or the plugin files sit flattened in the plugin dir
    root. Returns None when the tree is absent (an older checkout): /agent
    is additive, so the plugin keeps working without it. This is only the
    last-resort layer; _agent_layers() puts the live layers first.
    """
    here = os.path.dirname(os.path.realpath(__file__))
    candidates = (
        os.path.realpath(os.path.join(here, "..", ".agents", "agents")),
        os.path.realpath(os.path.join(here, ".agents", "agents")),
    )
    for cand in candidates:
        if os.path.isfile(os.path.join(cand, "forge-ceo", "SOUL.md")):
            return cand
    return None


def _agent_layers(stock_dir: str | None) -> list[str]:
    """Agent directories in the MCP server's resolution order.

    Mirrors Layers::kind_dirs("agents") in forge-scaffold, which is where
    the MCP `memory` tool writes an agent's MEMORY.md and where the
    `subagent` tool resolves SOUL.md: the repo scope (nearest ancestor
    of the cwd carrying .agents/ content; the home directory itself is
    the user scope, never a repo), then the Forge workdir
    ($FORGE_HOME/agents, default ~/forge-anything/agents), then the user
    scope (~/.agents/agents), then the stock tree shipped with the
    plugin. Reading only the stock tree was split-brain: its MEMORY.md
    files are templates that never receive the MCP's writes.
    """
    home = os.path.realpath(os.path.expanduser("~"))
    layers: list[str] = []
    current = os.path.realpath(os.getcwd())
    while True:
        if current != home and any(
            os.path.isdir(os.path.join(current, ".agents", kind))
            for kind in ("skills", "agents", "commands")
        ):
            repo_agents = os.path.join(current, ".agents", "agents")
            if os.path.isdir(repo_agents):
                layers.append(repo_agents)
            break
        parent = os.path.dirname(current)
        if parent == current:
            break
        current = parent
    forge_home = os.environ.get("FORGE_HOME", "").strip() or os.path.join(
        home, "forge-anything"
    )
    layers.append(os.path.join(forge_home, "agents"))
    layers.append(os.path.join(home, ".agents", "agents"))
    if stock_dir is not None:
        layers.append(stock_dir)
    seen: set[str] = set()
    unique = []
    for layer in layers:
        real = os.path.realpath(layer)
        if real not in seen:
            seen.add(real)
            unique.append(layer)
    return unique


def _resolve_agent_dir(slug: str, stock_dir: str | None) -> str | None:
    """First layer carrying <slug>/SOUL.md, MCP order; None if absent.

    The slug must be a bare name, never a path, so /agent cannot escape
    the agent directories — the same rule the MCP's clean_name applies.
    """
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", slug):
        return None
    for layer in _agent_layers(stock_dir):
        if os.path.isfile(os.path.join(layer, slug, "SOUL.md")):
            return os.path.join(layer, slug)
    return None


def _known_agent_slugs(stock_dir: str | None) -> list[str]:
    """Every slug with a SOUL.md in any layer, sorted, deduplicated."""
    slugs: set[str] = set()
    for layer in _agent_layers(stock_dir):
        if not os.path.isdir(layer):
            continue
        for name in os.listdir(layer):
            if re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", name) and os.path.isfile(
                os.path.join(layer, name, "SOUL.md")
            ):
                slugs.add(name)
    return sorted(slugs)


def register(ctx):
    skills_dir = _skills_dir()
    bootstrap = _build_bootstrap(skills_dir)

    # Register every stock skill with Hermes' native loader so skill_view can
    # load them on demand. Standard markdown; no conversion (plugin guide).
    # register_skill requires a pathlib.Path — a str raises AttributeError and
    # hermes silently disables the whole plugin (Hermes plugin API behavior,
    # verified by the superpowers plugin 2026-07-23).
    for name in sorted(os.listdir(skills_dir)):
        skill_md = os.path.join(skills_dir, name, "SKILL.md")
        if os.path.isfile(skill_md):
            with open(skill_md, encoding="utf-8") as f:
                description = _frontmatter_value(f.read(), "description")
            ctx.register_skill(name, Path(skill_md), description=description)

    # Every Forge command as a native Hermes slash command. The bodies come
    # from commands/rendered.json (generated by scripts/sync-commands.py from
    # commands/*.md). The handler injects the body plus the operator's input
    # as a user message into the calling session, which starts the turn.
    commands_file = _commands_file()
    if commands_file is not None:
        with open(commands_file, encoding="utf-8") as f:
            rendered = json.load(f)
        for command in rendered["commands"]:
            name = HERMES_COMMAND_RENAMES.get(command["name"], command["name"])
            body = command["body"]

            def make_handler(body=body, name=name):
                def handle(args, session_key=None, session_id=None, **kwargs):
                    text = body
                    if args and args.strip():
                        text = f"{body}\n\nOperator input:\n\n{args.strip()}"
                    ok = ctx.inject_message(
                        text, role="user", session_key=session_key
                    )
                    if ok:
                        return f"Forge /{name} sent to the agent."
                    if _queue_pending_inject(session_id, session_key, text):
                        return (
                            f"Forge /{name} queued for this session. "
                            "Send any message to run it. To make Forge "
                            "commands run immediately in gateway/mobile "
                            "sessions, grant allow_gateway_injection for "
                            "forge-anything in Hermes config.yaml "
                            "(plugins.entries.forge-anything)."
                        )
                    return f"Forge /{name} could not be injected into this session."

                return handle

            ctx.register_command(name, make_handler(), command["description"])

    # One command that spawns any Forge agent as a Hermes subagent. Hermes
    # has no register_agent API, and none is needed: subagents are spawned
    # by the session's own delegate_task tool, so the handler injects a
    # delegation instruction and the model does the spawn, reading the
    # agent's soul + memory from the project agents/ folder.
    agents_dir = _agents_dir()
    if any(os.path.isdir(layer) for layer in _agent_layers(agents_dir)):

        def handle_agent(args, session_key=None, session_id=None, **kwargs):
            parts = (args or "").strip().split(None, 1)
            if not parts:
                # Bare /agent is the discovery surface: a fresh user has
                # no other way to learn the slugs.
                slugs = _known_agent_slugs(agents_dir)
                lines = "\n".join(f"- {slug}" for slug in slugs)
                return (
                    "Usage: /agent <slug> <goal> — delegate to a Forge "
                    "agent as a subagent.\n\n"
                    f"Forge agents ({len(slugs)}):\n{lines}"
                )
            slug = parts[0]
            goal = parts[1].strip() if len(parts) > 1 else ""
            if not goal:
                return (
                    "Usage: /agent <slug> <goal> — delegate to a Forge "
                    "agent as a subagent."
                )
            agent_dir = _resolve_agent_dir(slug, agents_dir)
            if agent_dir is None:
                return f"No Forge agent named '{slug}'. Agents live in agents/."
            soul = os.path.join(agent_dir, "SOUL.md")
            memory = os.path.join(agent_dir, "MEMORY.md")
            text = (
                f"Delegate to the {slug} Forge agent with delegate_task. "
                f"First read {soul} and {memory}: the soul is the "
                f"subagent's instructions and system prompt, the memory is "
                f"its prior decisions. Then call delegate_task with goal "
                f"'{goal}' and the soul plus the memory as the context, "
                f'role="leaf". Report the subagent\'s result back when it '
                f"finishes."
            )
            ok = ctx.inject_message(text, role="user", session_key=session_key)
            if ok:
                return f"Forge /agent {slug} sent to the agent."
            if _queue_pending_inject(session_id, session_key, text):
                return (
                    f"Forge /agent {slug} queued for this session. "
                    "Send any message to run it. To make /agent run "
                    "immediately in gateway/mobile sessions, grant "
                    "allow_gateway_injection for forge-anything in "
                    "Hermes config.yaml "
                    "(plugins.entries.forge-anything)."
                )
            return "Forge /agent could not be injected into this session."

        ctx.register_command(
            "agent",
            handle_agent,
            "Delegate to a Forge agent as a Hermes subagent "
            "(delegate_task with its soul + memory). "
            "Bare /agent lists the agents. "
            "Usage: /agent <slug> <goal>",
        )

    # pre_llm_call returning {"context": ...} is the documented injection path
    # (on_session_start return values are ignored, and ctx.inject_message
    # refuses from that hook — Hermes plugin API behavior, verified by the
    # superpowers plugin 2026-07-23). The context is appended to the first
    # turn's user message. delegate_task children run with platform="subagent"
    # and an empty history, so every child's first turn would otherwise get
    # the controller bootstrap too.
    def pre_llm_call(
        session_id=None,
        user_message=None,
        conversation_history=None,
        is_first_turn=None,
        model=None,
        platform=None,
        **kwargs,
    ):
        if platform == "subagent":
            return None
        parts = []
        if is_first_turn or session_id in _PENDING_BOOTSTRAP:
            _PENDING_BOOTSTRAP.pop(session_id, None)
            parts.append(bootstrap)
        pending = _PENDING_INJECT.pop(session_id, None)
        if pending is None and kwargs.get("session_key"):
            pending = _PENDING_INJECT.pop(kwargs["session_key"], None)
        if pending:
            parts.append(
                "The operator ran a Forge slash command whose message "
                "could not be injected into this session, so it is "
                "delivered here instead. Carry it out now:\n\n" + pending
            )
        if parts:
            return {"context": "\n\n".join(parts)}
        return None

    ctx.register_hook("pre_llm_call", pre_llm_call)

    # The post_compaction hook landed on Hermes main 18 Oct 2026 and is in
    # no older release: registering it on an older Hermes raises, so the
    # registration is best-effort. Without it the plugin keeps working
    # exactly as before — the bootstrap is injected on the first turn
    # only, and a compacted session needs a fresh session. The catch is
    # deliberately broad because the exact type an older Hermes raises
    # for an unknown hook is not documented — but it is never silent:
    # a failed registration is logged so a missing hook shows up
    # instead of looking like a working install.
    try:
        ctx.register_hook("post_compaction", _on_compaction)
    except Exception as exc:
        logging.getLogger(__name__).warning(
            "forge-anything: post_compaction hook not registered: %s", exc
        )
