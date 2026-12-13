#!/usr/bin/env python3
"""Cross-platform smoke: drive the built binary over MCP stdio and
call a few tools that must work on every OS (shell, packages list).
Usage: ci-smoke.py <path-to-forge-anything-binary>"""
import json, subprocess, sys

binary = sys.argv[1]
proc = subprocess.Popen([binary, "mcp"], stdin=subprocess.PIPE,
                        stdout=subprocess.PIPE, text=True)
_id = 0

def call(method, params=None):
    global _id
    _id += 1
    proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": _id,
                                 "method": method, "params": params or {}}) + "\n")
    proc.stdin.flush()
    line = proc.stdout.readline()
    if not line:
        raise SystemExit(f"server closed on {method}")
    return json.loads(line)

init = call("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                           "clientInfo": {"name": "ci-smoke", "version": "1"}})
assert "result" in init, init
proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
proc.stdin.flush()

tools = call("tools/list")["result"]["tools"]
names = {t["name"] for t in tools}
print(f"tools: {len(tools)}")
for required in ("shell", "memory", "read_skill"):
    assert required in names, f"missing tool {required}"

def tool(name, args):
    r = call("tools/call", {"name": name, "arguments": args})["result"]
    text = "".join(c.get("text", "") for c in r.get("content", []))
    print(f"{name}: {text[:200]}")
    return text

out = tool("shell", {"command": "echo forge-ci-smoke"})
assert "forge-ci-smoke" in out, out
if "packages" in names:
    tool("packages", {"op": "outdated"})
proc.stdin.close()
print("ci-smoke OK")
