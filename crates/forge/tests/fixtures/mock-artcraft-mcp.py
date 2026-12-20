#!/usr/bin/env python3
"""Mock ArtCraft MCP server for Forge's ArtCraft bridge tests.

A small stdio MCP server speaking newline-delimited JSON-RPC 2.0, the
same shape a real `<app>-cli mcp` speaks. It exists only so the bridge
tests can prove forwarding end-to-end without a real app installed.

Tools:
  echo          returns "mock echo: <arguments JSON>" as text.
  fail_me       returns an isError result ("mock tool failed").
  render_page   returns a 1x1 PNG image part plus a text part.
  request_test  first sends a server-initiated request (sampling) and
                reads the client's reply back, then returns text; proves
                the client answers server requests with -32601 instead
                of hanging.
Any other tool name gets a JSON-RPC -32602 "unknown tool" error.
A notification (no id) before a response is also sent for every call,
to prove the client drops notifications.
"""

import json
import os
import sys

# A 1x1 transparent PNG.
PNG_1X1_B64 = (
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="
)


def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()


def result(msg_id, payload):
    send({"jsonrpc": "2.0", "id": msg_id, "result": payload})


def error(msg_id, code, message):
    send(
        {
            "jsonrpc": "2.0",
            "id": msg_id,
            "error": {"code": code, "message": message},
        }
    )


def text_content(text):
    return {"content": [{"type": "text", "text": text}], "isError": False}


def main():
    # Record the spawn argv when the test asks for it, so the test can
    # prove the bridge spawns a fresh server per launch shape instead
    # of reusing one child across different roots or attach modes.
    log = os.environ.get("MOCK_ARTCRAFT_SPAWN_LOG")
    if log:
        with open(log, "a", encoding="utf-8") as f:
            f.write(json.dumps({"argv": sys.argv[1:]}) + "\n")
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except json.JSONDecodeError:
            continue
        method = req.get("method")
        msg_id = req.get("id")
        if method == "initialize":
            result(
                msg_id,
                {
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "serverInfo": {"name": "mock-artcraft", "version": "0"},
                },
            )
        elif method == "notifications/initialized":
            # No reply for a notification.
            continue
        elif method == "tools/call":
            params = req.get("params") or {}
            tool = params.get("name")
            arguments = params.get("arguments") or {}
            # A notification first: the client must drop it and still
            # answer the call.
            send(
                {
                    "jsonrpc": "2.0",
                    "method": "notifications/progress",
                    "params": {"progress": 1},
                }
            )
            if tool == "echo":
                payload = text_content("mock echo: " + json.dumps(arguments))
                # cua-driver shape: snapshot_id/element_token live only
                # in structuredContent; the bridge must forward them.
                payload["structuredContent"] = {
                    "snapshot_id": "s00000001",
                    "elements": [{"element_index": 3, "element_token": "s00000001:3"}],
                    "tree_markdown": "duplicate of the text part",
                }
                result(msg_id, payload)
            elif tool == "fail_me":
                result(
                    msg_id,
                    {"content": [{"type": "text", "text": "mock tool failed"}], "isError": True},
                )
            elif tool == "render_page":
                result(
                    msg_id,
                    {
                        "content": [
                            {
                                "type": "image",
                                "data": PNG_1X1_B64,
                                "mimeType": "image/png",
                            },
                            {"type": "text", "text": "rendered page 1"},
                        ],
                        "isError": False,
                    },
                )
            elif tool == "request_test":
                # Send a server-initiated request and read the
                # client's reply back before answering the call.
                send(
                    {
                        "jsonrpc": "2.0",
                        "id": "srv-1",
                        "method": "sampling/createMessage",
                        "params": {},
                    }
                )
                reply = sys.stdin.readline()
                try:
                    parsed = json.loads(reply)
                    err = parsed.get("error") or {}
                    if err.get("code") != -32601:
                        result(msg_id, text_content("server request not answered -32601"))
                        continue
                except (json.JSONDecodeError, AttributeError):
                    result(msg_id, text_content("server request reply was not JSON"))
                    continue
                result(msg_id, text_content("server request answered"))
            else:
                error(msg_id, -32602, "unknown tool: " + str(tool))
        elif msg_id is not None:
            error(msg_id, -32601, "method not found: " + str(method))


if __name__ == "__main__":
    main()
