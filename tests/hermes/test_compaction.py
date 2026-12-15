import importlib
import importlib.util
import logging
import os
import sys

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


def _fire_post_compaction(ctx, **kwargs):
    hook = ctx._hooks["post_compaction"]
    defaults = {
        "session_id": "s1",
        "kind": "summarize",
        "reason": "overflow",
    }
    defaults.update(kwargs)
    return hook(**defaults)


class TestCompactionReinjection:
    def test_post_compaction_reinjects_bootstrap_once(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        _fire_post_compaction(mock_ctx)
        result = _fire_pre_llm(mock_ctx, is_first_turn=False)
        assert isinstance(result, dict)
        assert BOOTSTRAP_MARKER in result["context"]
        # Delivered once: the next turn is clean.
        assert _fire_pre_llm(mock_ctx, is_first_turn=False) is None

    @pytest.mark.parametrize(
        "kind, arms",
        [
            ("summarize", True),
            ("micro_summarize", True),
            ("prune_tool_results", False),
            ("provider_native", False),
        ],
    )
    def test_only_transcript_rewriting_kinds_arm(self, mock_ctx, kind, arms):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        _fire_post_compaction(mock_ctx, kind=kind)
        result = _fire_pre_llm(mock_ctx, is_first_turn=False)
        if arms:
            assert isinstance(result, dict)
            assert BOOTSTRAP_MARKER in result["context"]
        else:
            assert result is None

    def test_subagent_turn_does_not_consume_the_mark(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        _fire_post_compaction(mock_ctx)
        assert (
            _fire_pre_llm(mock_ctx, is_first_turn=False, platform="subagent")
            is None
        )
        result = _fire_pre_llm(mock_ctx, is_first_turn=False, platform="cli")
        assert isinstance(result, dict)
        assert BOOTSTRAP_MARKER in result["context"]

    def test_compaction_rotation_marks_the_new_session(self, mock_ctx):
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        _fire_post_compaction(
            mock_ctx, session_id="new", old_session_id="old"
        )
        assert (
            _fire_pre_llm(
                mock_ctx, is_first_turn=False, session_id="old"
            )
            is None
        )
        result = _fire_pre_llm(
            mock_ctx, is_first_turn=False, session_id="new"
        )
        assert isinstance(result, dict)
        assert BOOTSTRAP_MARKER in result["context"]

    def test_rotation_discards_a_pending_mark_for_the_old_id(
        self, mock_ctx
    ):
        # A session compacted twice, then rotated: the mark armed under
        # the old id can never be delivered (no turn arrives under it),
        # so rotation must drop it instead of leaking it.
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        _fire_post_compaction(mock_ctx, session_id="old")
        _fire_post_compaction(
            mock_ctx, session_id="new", old_session_id="old"
        )
        assert (
            _fire_pre_llm(
                mock_ctx, is_first_turn=False, session_id="old"
            )
            is None
        )
        result = _fire_pre_llm(
            mock_ctx, is_first_turn=False, session_id="new"
        )
        assert isinstance(result, dict)
        assert BOOTSTRAP_MARKER in result["context"]

    def test_pending_set_is_capped(self, mock_ctx, monkeypatch):
        # No session-delete hook exists to clean up a session that is
        # compacted and then deleted without another turn, so the
        # pending set is capped; the oldest mark is evicted first.
        plugin = _load_plugin()
        monkeypatch.setattr(plugin, "_PENDING_BOOTSTRAP_MAX", 3)
        plugin.register(mock_ctx)
        for i in range(1, 5):
            _fire_post_compaction(mock_ctx, session_id=f"s{i}")
        assert (
            _fire_pre_llm(mock_ctx, is_first_turn=False, session_id="s1")
            is None
        )
        result = _fire_pre_llm(
            mock_ctx, is_first_turn=False, session_id="s2"
        )
        assert isinstance(result, dict)
        assert BOOTSTRAP_MARKER in result["context"]

    def test_failed_post_compaction_registration_is_logged(
        self, mock_ctx, caplog
    ):
        # Best-effort registration must never fail silently: an older
        # Hermes that rejects the hook logs the failure instead.
        real_register = mock_ctx.register_hook.side_effect

        def raising_register(event, fn):
            if event == "post_compaction":
                raise ValueError("unknown hook: post_compaction")
            return real_register(event, fn)

        mock_ctx.register_hook.side_effect = raising_register
        with caplog.at_level(logging.WARNING):
            plugin = _load_plugin()
            plugin.register(mock_ctx)
        assert "post_compaction" in caplog.text
        assert "post_compaction" not in mock_ctx._hooks

    def test_missing_post_compaction_hook_keeps_plugin_working(
        self, mock_ctx
    ):
        # An older Hermes has no post_compaction hook: registering it
        # raises, and the plugin must keep working exactly as before.
        real_register = mock_ctx.register_hook.side_effect

        def raising_register(event, fn):
            if event == "post_compaction":
                raise ValueError("unknown hook: post_compaction")
            return real_register(event, fn)

        mock_ctx.register_hook.side_effect = raising_register
        plugin = _load_plugin()
        plugin.register(mock_ctx)
        assert "using-forge-anything" in mock_ctx._skills
        assert "pre_llm_call" in mock_ctx._hooks
        assert "post_compaction" not in mock_ctx._hooks
        assert "research" in mock_ctx._commands
        assert "agent" in mock_ctx._commands
        result = _fire_pre_llm(mock_ctx, is_first_turn=True)
        assert BOOTSTRAP_MARKER in result["context"]
