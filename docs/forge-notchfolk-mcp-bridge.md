# Forge Anything ↔ Notchfolk MCP bridge

## Goal and boundaries

MCP-as-tools means one generic tool that calls the existing MCP server — the
same shape as Forge's `artcraft-call` forwarding to FigCraft and the other
Crafting Apps, and `computer-call` forwarding to cua-driver. It does not mean
new typed tools, typed wrappers, or a curated allowlist plan.

So the bridge is exactly one generic tool in each direction:

- Forge Anything exposes `notchfolk-call`, which forwards one call to the
  existing [Notchfolk MCP](https://github.com/galyarderlabs/notchfolk/blob/main/mcp/server.py).
- Notchfolk exposes `forge_call`, which forwards one call to the existing
  [Forge Anything MCP](../crates/forge/src/mcp.rs).

Each server remains independently installable and usable. Bridge configuration
is optional, there is no startup probe, and an absent or failed peer produces
a plain tool error without affecting unrelated tools.

This change adds no release, version, site, or deployment work. It uses each
server's existing streamable HTTP JSON-RPC endpoint and bearer authentication.
Calls have a deadline of at most 30 seconds.

## Architecture

### Notchfolk tools in Forge

Forge adds one generic forwarding tool, following its existing
`artcraft-call`/`computer-call` pattern:

`notchfolk-call({tool: string, arguments?: object = {}})`

`tool` is the exact existing Notchfolk MCP tool name (for example
`list_tasks` or `add_task`) and `arguments` is that tool's existing MCP
argument object. Any existing Notchfolk tool name forwards; there is no
allowlist. The downstream Notchfolk token and its scopes are the authority:
a read needs the matching read scope, a write such as `add_task` needs the
matching `:write` scope, and a tool the token cannot call fails on the
Notchfolk side. The Forge tool is conservatively annotated as destructive
and open-world because the forwarded tool may write. It performs the MCP
initialize/initialized handshake, preserves the returned session id, then
calls `tools/call` over streamable HTTP.

### Forge tools in Notchfolk

Notchfolk adds one generic forwarding tool, and it is the sole Forge tool
there — no typed wrappers:

`forge_call({tool: string, arguments?: object = {}})`

`tool` is the exact existing Forge Anything MCP tool name and `arguments`
is that tool's existing MCP argument object. Any existing Forge tool name
forwards; there is no allowlist. `forge_call` is gated by the `forge:write`
scope (hidden from clients without that scope), because the forwarded Forge
tool may write. The downstream Forge bearer key is the authority on the
Forge side. It calls Forge's `POST /mcp` endpoint through FastMCP's
existing streamable HTTP client support.

## Configuration

No credential is stored in source, documentation examples, generated files,
or logs. Configuration is only the peer endpoint and peer credential on
each side; there are no allowlist variables.

| Server | Environment variable | Meaning |
| --- | --- | --- |
| Notchfolk | `FORGE_MCP_URL` | Exact Forge streamable HTTP endpoint, normally `http://127.0.0.1:8931/mcp` |
| Notchfolk | `FORGE_MCP_KEY` | Forge HTTP bearer key |
| Forge | `NOTCHFOLK_MCP_URL` | Exact Notchfolk streamable HTTP endpoint, normally `http://127.0.0.1:8765/mcp` |
| Forge | `NOTCHFOLK_MCP_TOKEN` | Notchfolk bearer token |

Both URL and credential are required on their respective bridge side.
Missing values return an actionable not-configured error. URLs and peer
error bodies may appear in returned diagnostics; bearer values never do,
and the Forge side passes its bearer to curl through a config file, never
in curl's argv.

## Security and loop prevention

- The peer credential and its scopes are the authority in each direction.
  Neither side curates which peer tools may be named; least privilege is
  set by issuing a peer credential with only the scopes that direction
  needs. A write forwarded without the matching peer scope is refused by
  the peer, not by an allowlist on the forwarding side.
- Notchfolk's `forge_call` is itself gated by `forge:write`, so a
  read-only Notchfolk client cannot reach Forge through it at all.
- Forge's `notchfolk-call` is annotated conservatively (destructive,
  open-world) because the forwarded Notchfolk tool may write; Notchfolk
  remains the final authority for per-domain read/write scopes.
- Calls have a deadline of at most 30 seconds and request/response bodies
  are capped (1 MiB on the Forge side). Calls do not forward arbitrary
  headers or credentials. Errors are reduced to plain messages with no
  traceback.
- The loop guard is a structural name check, not a caller-controlled depth
  field. Forge always rejects the Notchfolk-side bridge names (`forge_call`
  and every `forge_` name); Notchfolk always rejects the Forge-side bridge
  name `notchfolk-call`. Thus Forge → Notchfolk → Forge and
  Notchfolk → Forge → Notchfolk cannot be constructed.

## Failure modes

| Failure | Tool result |
| --- | --- |
| URL or bearer variable missing | Names the missing variables and says how to configure them |
| Peer refuses authentication or authorization (scope) | Plain peer/HTTP error; other local tools remain available |
| DNS, connection, TLS, or timeout failure | Plain `unreachable` error with the endpoint and bounded timeout; no stack trace |
| Unknown peer tool name | Plain peer error from the peer that owns the tool list |
| Loop target requested | Plain loop-guard rejection |
| Oversized request or response body | Plain size-cap error |
| Malformed JSON-RPC, SSE, missing session id, or upstream tool error | Plain protocol/tool error; server process continues |

## Test plan

### Notchfolk

- Unit-test the Forge proxy with a mocked FastMCP client transport:
  successful text/data responses, missing configuration,
  connection/timeout failure, generic forwarding of an arbitrary existing
  Forge tool name, and `notchfolk-call` loop rejection.
- Assert `forge_call` is the sole registered Forge tool and carries the
  `forge:write` gate, through the existing MCP test conventions.
- Run the focused bridge test, the existing MCP Python tests, Python
  byte-compilation, and the repository's applicable formatting/lint checks.

### Forge Anything

- Unit-test the Notchfolk client against a local mock HTTP transport:
  initialize/session handshake and success, missing configuration,
  unreachable/timeout, generic forwarding validation (a write name such as
  `add_task` passes; authority is the downstream token), bridge-name loop
  rejection, HTTP errors, SSE parsing, oversized peer response, and
  upstream `isError` mapping.
- Extend the MCP list/call acceptance test and pinned internal tool count.
- Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test --locked`, and the repository smoke check used by CI.

### Live path

After mocked tests pass, start local Forge HTTP and Notchfolk FastMCP
processes on loopback and make at least one protocol-level call in each
direction where the local environment permits it. GNOME/D-Bus-backed
results may remain unproved on a headless host; record that distinction in
the handoff report.

## Rollout

1. Merge and deploy either repository independently; with no bridge
   environment variables, existing behavior is unchanged.
2. Start the peer on loopback HTTP and create a least-privilege bearer
   credential for the direction being enabled.
3. Configure only the peer URL and credential in the service environment,
   then restart that one service.
4. Verify one read call and one scope refusal (a write the peer credential
   cannot perform) before widening the credential's scopes.
5. Widen access by widening the peer credential's scopes, never by adding
   names anywhere; on Notchfolk, callers also need `forge:write` to see
   `forge_call` at all.
6. Roll back by removing the bridge environment variables and restarting;
   no data migration or uninstall is required.
