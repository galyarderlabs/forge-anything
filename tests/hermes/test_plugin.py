import importlib
import importlib.util
import os
import re
import shutil
import sys
from pathlib import Path

import pytest

# Point at the plugin directory
_PLUGIN_DIR = os.path.abspath(
    os.path.join(os.path.dirname(__file__), "../../.hermes-plugin")
)
sys.path.insert(0, _PLUGIN_DIR)

BOOTSTRAP_MARKER = "forge-anything:using-forge-anything bootstrap for hermes"


def _load_plugin():
    """Load the plugin module fresh by path.

    By path, not ``import __init__``: the repo root now carries its own
    ``__init__.py`` (the Hermes entry shim), so the bare name is ambiguous
    under pytest.
    """
    spec = importlib.util.spec_from_file_location(
        "forge_hermes_plugin", os.path.join(_PLUGIN_DIR, "__init__.py")
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _fire_pre_llm(ctx, **kwargs):
    hook = ctx._hooks["pre_llm_call"]
    defaults = {
        "session_id": "s1",
        "user_message": "hi",
        "conversation_history": [],
        "is_first_turn": False,
        "model": "test-model",
        "platform": "cli",
    }
    defaults.update(kwargs)
    return hook(**defaults)


class TestPluginRegistration:
    def test_register_attaches_pre_llm_call_and_post_compaction_hooks(
        self, mock_ctx
    ):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        assert list(mock_ctx._hooks.keys()) == [
            "pre_llm_call",
            "post_compaction",
        ]

    def test_register_registers_every_stock_skill_as_path(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        # The conftest mock raises on non-Path (mirroring hermes' real
        # register_skill), so reaching these asserts proves every
        # registration passed a pathlib.Path.
        assert "using-forge-anything" in mock_ctx._skills
        assert "brainstorming" in mock_ctx._skills
        for name, path in mock_ctx._skills.items():
            assert isinstance(path, Path)
            assert path.name == "SKILL.md"
            assert path.parent.name == name
            assert path.is_file()

    def test_registered_skills_match_skill_directories(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        skills_root = plugin._skills_dir()
        expected = {
            entry
            for entry in os.listdir(skills_root)
            if os.path.isfile(os.path.join(skills_root, entry, "SKILL.md"))
        }
        assert set(mock_ctx._skills.keys()) == expected


class TestBootstrapInjection:
    def test_first_turn_returns_bootstrap_context(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        result = _fire_pre_llm(mock_ctx, is_first_turn=True)
        assert isinstance(result, dict)
        content = result["context"]
        assert BOOTSTRAP_MARKER in content
        assert content.startswith("<EXTREMELY_IMPORTANT>")
        assert content.rstrip().endswith("</EXTREMELY_IMPORTANT>")

    def test_later_turns_return_none(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        assert _fire_pre_llm(mock_ctx, is_first_turn=False) is None
        assert _fire_pre_llm(mock_ctx, is_first_turn=None) is None

    def test_subagent_platform_skips_bootstrap_on_first_turn(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        assert (
            _fire_pre_llm(mock_ctx, is_first_turn=True, platform="subagent")
            is None
        )

    def test_non_subagent_platforms_receive_bootstrap(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        for platform in ("cli", "desktop", "cron", "telegram"):
            result = _fire_pre_llm(
                mock_ctx, is_first_turn=True, platform=platform
            )
            assert isinstance(result, dict)
            assert BOOTSTRAP_MARKER in result["context"]

    def test_hook_tolerates_future_kwargs(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        result = _fire_pre_llm(
            mock_ctx, is_first_turn=True, telemetry_schema_version=3
        )
        assert BOOTSTRAP_MARKER in result["context"]


class TestLayoutResolution:
    def _stage(self, tmp_path, layout):
        """Copy the plugin module + a minimal skills tree in the given layout."""
        src_skills = Path(_PLUGIN_DIR).parent / ".agents" / "skills"
        if layout == "clone":
            plugdir = tmp_path / "forge-anything" / ".hermes-plugin"
        else:  # flat: module at the plugin dir root, skills nested inside it
            plugdir = tmp_path / "forge-anything"
        skills = tmp_path / "forge-anything" / ".agents" / "skills"
        plugdir.mkdir(parents=True, exist_ok=True)
        shutil.copy(Path(_PLUGIN_DIR) / "__init__.py", plugdir / "__init__.py")
        for skill in ("using-forge-anything", "brainstorming"):
            shutil.copytree(src_skills / skill, skills / skill)
        return plugdir

    def _load_from(self, plugdir):
        spec = importlib.util.spec_from_file_location(
            f"hermes_plugin_test_{plugdir.parent.name}_{plugdir.name}",
            plugdir / "__init__.py",
        )
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        return mod

    def test_clone_layout_resolves_sibling_skills(self, tmp_path, mock_ctx):
        # git-clone install: .hermes-plugin/ and skills/ are siblings.
        plugdir = self._stage(tmp_path, "clone")
        mod = self._load_from(plugdir)
        mod.register(mock_ctx)
        assert "using-forge-anything" in mock_ctx._skills

    def test_flat_layout_resolves_nested_skills(self, tmp_path, mock_ctx):
        # flattened install: module at the plugin dir root, skills/ inside it.
        plugdir = self._stage(tmp_path, "flat")
        mod = self._load_from(plugdir)
        mod.register(mock_ctx)
        assert "using-forge-anything" in mock_ctx._skills

    def test_missing_skills_raises_loudly(self, tmp_path, mock_ctx):
        plugdir = tmp_path / "forge-anything"
        plugdir.mkdir(parents=True)
        shutil.copy(Path(_PLUGIN_DIR) / "__init__.py", plugdir / "__init__.py")
        mod = self._load_from(plugdir)
        with pytest.raises(
            RuntimeError, match="cannot find the .agents/skills/ tree"
        ):
            mod.register(mock_ctx)


class TestSkillDescriptions:
    """Hermes builds its skill catalogue from register_skill(description=...),
    which defaults to "". Registering the path alone left every stock skill
    blank in that catalogue, so the model had nothing to select on."""

    def test_every_stock_skill_registers_a_description(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        assert set(mock_ctx._descriptions) == set(mock_ctx._skills)
        blank = sorted(n for n, d in mock_ctx._descriptions.items() if not d.strip())
        assert blank == [], f"registered without a description: {blank}"

    def test_descriptions_match_the_skill_frontmatter(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        skills_dir = Path(plugin._skills_dir())
        for name, description in mock_ctx._descriptions.items():
            text = (skills_dir / name / "SKILL.md").read_text(encoding="utf-8")
            declared = re.search(r"^description:\s*(.+)$", text, re.M).group(1)
            assert description == declared.strip().strip('"').strip("'")

    @pytest.mark.parametrize(
        "block, expected",
        [
            ('---\nname: demo\ndescription: "Quoted value."\n---\nbody', "Quoted value."),
            ("---\nname: demo\ndescription: Bare value\n---\nbody", "Bare value"),
            ("---\nname: demo\n---\nbody", ""),
            ("no frontmatter at all", ""),
        ],
    )
    def test_frontmatter_value_parsing(self, block, expected):
        plugin = _load_plugin()
        assert plugin._frontmatter_value(block, "description") == expected


class TestCommandRegistration:
    """Every command in commands/rendered.json becomes a native hermes
    slash command via ctx.register_command, plus /agent."""

    def test_register_registers_every_command(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        rendered = Path(plugin._commands_file())
        expected = {
            plugin.HERMES_COMMAND_RENAMES.get(entry["name"], entry["name"]): entry[
                "description"
            ]
            for entry in __import__("json").loads(rendered.read_text())["commands"]
        }
        expected["agent"] = (
            "Delegate to a Forge agent as a Hermes subagent "
            "(delegate_task with its soul + memory). "
            "Bare /agent lists the agents. "
            "Usage: /agent <slug> <goal>"
        )
        assert len(mock_ctx._commands) == len(expected)
        assert set(mock_ctx._commands) == set(expected)
        for name, (_, description) in mock_ctx._commands.items():
            assert description == expected[name], f"/{name} description drift"

    def test_command_handler_injects_body_and_args(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        handler, _ = mock_ctx._commands["research"]
        result = handler(args="compare RAG vs fine-tuning", session_key="s1")
        assert len(mock_ctx._injected) == 1
        injected = mock_ctx._injected[0]
        assert injected["role"] == "user"
        assert injected["session_key"] == "s1"
        assert "Act as the `research` agent" in injected["content"]
        assert "compare RAG vs fine-tuning" in injected["content"]
        assert result.startswith("Forge /research")

    def test_command_handler_without_args_injects_body_only(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        handler, _ = mock_ctx._commands["research"]
        handler(args="")
        injected = mock_ctx._injected[0]
        assert "Act as the `research` agent" in injected["content"]
        assert "Operator input" not in injected["content"]

    def test_no_commands_when_rendered_json_is_missing(
        self, tmp_path, mock_ctx, monkeypatch
    ):
        # Isolate the live agent layers too: /agent registers from the
        # repo/workdir layers even without a stock tree, so cwd and HOME
        # must not point at a real Forge checkout or workdir.
        monkeypatch.chdir(tmp_path)
        monkeypatch.setenv("HOME", str(tmp_path / "home"))
        monkeypatch.delenv("FORGE_HOME", raising=False)
        # A checkout without commands/rendered.json (older layout) keeps
        # working: skills and the bootstrap still register, no commands.
        plugdir = tmp_path / "forge-anything"
        plugdir.mkdir(parents=True)
        shutil.copy(Path(_PLUGIN_DIR) / "__init__.py", plugdir / "__init__.py")
        spec = importlib.util.spec_from_file_location(
            "hermes_plugin_no_commands", plugdir / "__init__.py"
        )
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        # Point the module at a skills tree so only the commands are absent.
        src_skills = Path(_PLUGIN_DIR).parent / ".agents" / "skills"
        skills = tmp_path / "forge-anything" / ".agents" / "skills"
        for skill in ("using-forge-anything", "brainstorming"):
            shutil.copytree(src_skills / skill, skills / skill)
        mod.register(mock_ctx)
        assert mock_ctx._commands == {}
        assert "using-forge-anything" in mock_ctx._skills


class TestAgentCommand:
    """One /agent command spawns any Forge agent as a Hermes subagent
    through delegate_task, reading the soul + memory from agents/<slug>/."""

    def test_agent_handler_injects_delegation_with_soul_and_memory(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        handler, _ = mock_ctx._commands["agent"]
        result = handler(
            args="research compare RAG vs fine-tuning", session_key="s1"
        )
        assert len(mock_ctx._injected) == 1
        injected = mock_ctx._injected[0]
        assert injected["role"] == "user"
        assert injected["session_key"] == "s1"
        assert "delegate_task" in injected["content"]
        assert "agents/research/SOUL.md" in injected["content"]
        assert "agents/research/MEMORY.md" in injected["content"]
        assert "compare RAG vs fine-tuning" in injected["content"]
        assert 'role="leaf"' in injected["content"]
        assert result.startswith("Forge /agent research")

    def test_agent_handler_rejects_unknown_slug_without_injecting(
        self, mock_ctx
    ):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        handler, _ = mock_ctx._commands["agent"]
        result = handler(args="no-such-agent do the thing", session_key="s1")
        assert mock_ctx._injected == []
        assert "No Forge agent named 'no-such-agent'" in result

    def test_agent_handler_without_args_lists_all_agents(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        handler, _ = mock_ctx._commands["agent"]
        result = handler(args="")
        assert mock_ctx._injected == []
        assert result.startswith("Usage: /agent <slug> <goal>")
        expected = plugin._known_agent_slugs(plugin._agents_dir())
        assert f"Forge agents ({len(expected)}):" in result
        for slug in expected:
            assert f"- {slug}" in result

    def test_agent_handler_without_goal_returns_usage(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        handler, _ = mock_ctx._commands["agent"]
        result = handler(args="research")
        assert mock_ctx._injected == []
        assert result.startswith("Usage: /agent <slug> <goal>")


class TestAgentLookupOrder:
    """Lookup mirrors the MCP layers (forge-scaffold kind_dirs): repo
    .agents/agents, then the Forge workdir agents/ where the MCP memory
    tool writes, then ~/.agents/agents, then the plugin stock tree."""

    def _make_agent(self, base, slug="research"):
        agent = base / slug
        agent.mkdir(parents=True)
        (agent / "SOUL.md").write_text("# soul\n")
        (agent / "MEMORY.md").write_text("# memory\n")
        return agent

    def _layers(self, tmp_path, monkeypatch):
        home = tmp_path / "home"
        repo = tmp_path / "project"
        stock = tmp_path / "stock" / "agents"
        self._make_agent(stock)
        monkeypatch.setenv("HOME", str(home))
        monkeypatch.delenv("FORGE_HOME", raising=False)
        monkeypatch.chdir(repo if repo.exists() else tmp_path)
        return home, repo, stock

    def test_workdir_beats_stock(self, tmp_path, monkeypatch):
        plugin = _load_plugin()
        home, _, stock = self._layers(tmp_path, monkeypatch)
        workdir_agent = self._make_agent(home / "forge-anything" / "agents")
        resolved = plugin._resolve_agent_dir("research", str(stock))
        assert resolved == str(workdir_agent)

    def test_repo_beats_workdir(self, tmp_path, monkeypatch):
        plugin = _load_plugin()
        home, repo, stock = self._layers(tmp_path, monkeypatch)
        self._make_agent(home / "forge-anything" / "agents")
        repo_agent = self._make_agent(repo / ".agents" / "agents")
        monkeypatch.chdir(repo)
        resolved = plugin._resolve_agent_dir("research", str(stock))
        assert resolved == str(repo_agent)

    def test_user_scope_beats_stock_and_forge_home_env_wins(
        self, tmp_path, monkeypatch
    ):
        plugin = _load_plugin()
        home, _, stock = self._layers(tmp_path, monkeypatch)
        user_agent = self._make_agent(home / ".agents" / "agents")
        assert plugin._resolve_agent_dir("research", str(stock)) == str(
            user_agent
        )
        custom = tmp_path / "custom-home"
        custom_agent = self._make_agent(custom / "agents")
        monkeypatch.setenv("FORGE_HOME", str(custom))
        assert plugin._resolve_agent_dir("research", str(stock)) == str(
            custom_agent
        )

    def test_handler_injects_workdir_paths_and_lists_union(
        self, tmp_path, monkeypatch, mock_ctx
    ):
        plugin = _load_plugin()
        home, _, stock = self._layers(tmp_path, monkeypatch)
        workdir_agent = self._make_agent(
            home / "forge-anything" / "agents", slug="workdir-only"
        )
        # register() reads the real stock tree, not the tmp one, so point
        # the module's stock lookup at the tmp tree for this handler test.
        monkeypatch.setattr(plugin, "_agents_dir", lambda: str(stock))
        plugin.register(mock_ctx)
        handler, _ = mock_ctx._commands["agent"]
        result = handler(args="workdir-only do it", session_key="s1")
        assert result.startswith("Forge /agent workdir-only")
        content = mock_ctx._injected[0]["content"]
        assert str(workdir_agent / "SOUL.md") in content
        assert str(workdir_agent / "MEMORY.md") in content
        listing = handler(args="")
        assert "- workdir-only" in listing
        assert "- research" in listing

    def test_stock_fallback_and_traversal_rejected(
        self, tmp_path, monkeypatch
    ):
        plugin = _load_plugin()
        _, _, stock = self._layers(tmp_path, monkeypatch)
        assert plugin._resolve_agent_dir("research", str(stock)) == str(
            stock / "research"
        )
        assert plugin._resolve_agent_dir("../research", str(stock)) is None
        assert plugin._resolve_agent_dir("no-such", str(stock)) is None


class TestHermesBuiltInConflicts:
    """Hermes owns /plan and /review; Forge registers namespaced names."""

    def test_plan_and_review_register_namespaced(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        assert "plan" not in mock_ctx._commands
        assert "review" not in mock_ctx._commands
        assert "forge-plan" in mock_ctx._commands
        assert "forge-review" in mock_ctx._commands


class TestRootShim:
    """Current Hermes requires plugin.yaml + __init__.py at the plugin
    root; the root shim must delegate to .hermes-plugin/."""

    def test_root_manifest_matches_nested(self):
        root = Path(__file__).resolve().parents[2]
        assert (root / "plugin.yaml").read_text() == (
            root / ".hermes-plugin" / "plugin.yaml"
        ).read_text()

    def test_root_shim_registers(self, mock_ctx):
        root = Path(__file__).resolve().parents[2]
        spec = importlib.util.spec_from_file_location(
            "forge_root_shim", root / "__init__.py"
        )
        shim = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(shim)
        shim.register(mock_ctx)
        assert "pre_llm_call" in mock_ctx._hooks
        assert "forge-plan" in mock_ctx._commands


class TestInjectionRefusedFallback:
    """Gateway/mobile sessions refuse inject_message unless
    allow_gateway_injection is granted (Hermes default off): the command
    text must queue and arrive via pre_llm_call on the next turn instead
    of dying with "could not be injected"."""

    def test_agent_queues_when_injection_refused(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        mock_ctx.inject_message.side_effect = lambda *a, **k: False
        handler, _ = mock_ctx._commands["agent"]
        result = handler(
            args="forge-ceo test all agents",
            session_key="agent:main:web:1",
            session_id="ses_1",
        )
        assert "queued" in result
        assert "allow_gateway_injection" in result
        hook = mock_ctx._hooks["pre_llm_call"]
        out = hook(session_id="ses_1", is_first_turn=False, platform="web")
        assert "delegate_task" in out["context"]
        assert "test all agents" in out["context"]
        # Delivered once only.
        assert hook(session_id="ses_1", is_first_turn=False, platform="web") is None

    def test_command_queues_when_injection_refused(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        mock_ctx.inject_message.side_effect = lambda *a, **k: False
        handler, _ = mock_ctx._commands["research"]
        result = handler(args="compare x", session_id="ses_2")
        assert "queued" in result
        hook = mock_ctx._hooks["pre_llm_call"]
        out = hook(session_id="ses_2", is_first_turn=False, platform="web")
        assert "compare x" in out["context"]
