"""Hermes plugin entry point (repository root).

Current Hermes (v1.0.4, verified 15 Dec 2026 on a fresh profile) expects
``plugin.yaml`` and ``__init__.py`` at the plugin root; a manifest nested
in ``.hermes-plugin/`` is refused at enable time ("doesn't contain
plugin.yaml, plugin.json, or __init__.py"). The implementation stays in
``.hermes-plugin/__init__.py`` — the layout older Hermes builds and the
test suite load — and this shim delegates to it, so there is one
implementation and two entry points. Both manifests (``plugin.yaml``
here and ``.hermes-plugin/plugin.yaml``) are version-synced by
``scripts/sync-plugin-version.py``.
"""

import importlib.util
import os


def _load_impl():
    path = os.path.join(
        os.path.dirname(os.path.realpath(__file__)),
        ".hermes-plugin",
        "__init__.py",
    )
    spec = importlib.util.spec_from_file_location(
        "forge_anything_hermes_plugin", path
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


_impl = _load_impl()
register = _impl.register
