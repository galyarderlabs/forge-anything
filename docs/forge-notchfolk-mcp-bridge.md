# Forge Anything ↔ Notchfolk MCP bridge

## Goal and boundaries

The bridge makes selected [Forge Anything MCP](../crates/forge/src/mcp.rs) tools available through [Notchfolk MCP](https://github.com/galyarderlabs/notchfolk/blob/main/mcp/server.py), and selected Notchfolk MCP tools available through Forge Anything. Each server remains independently installable and usable. Bridge configuration is optional, there is no startup probe, and an absent or failed peer produces a plain tool error without affecting unrelated tools.

This change adds no release, version, site, or deployment work. It uses each server's existing streamable HTTP JSON-RPC endpoint and bearer authentication. Calls have a deadline of at most 30 seconds.

## Architecture

### Forge tools in Notchfolk

`mcp/tools/forge.py` registers typed wrappers for the default read-only Forge surface and one conservative escape hatch for explicit opt-ins. The wrappers call Forge's `POST /mcp` endpoint through FastMCP's existing streamable HTTP client support.

| Notchfolk tool | Input schema | Upstream Forge tool |
| --- | --- | --- |
| `forge_list_skills` | `{}` | `list_skills` |
| `forge_read_skill` | `{name: string}` | `read_skill` |
| `forge_read_command` | `{name: string}` | `read_command` |
| `forge_skills_search` | `{query: string, case_insensitive?: boolean = true, max_results?: integer = 20}` | `skills-search` |
| `forge_memory_search` | `{query: string, case_insensitive?: boolean = false, max_results?: integer = 50}` | `memory-search` |
| `forge_call` | `{tool: string, arguments?: object = {}}` | the named explicitly allowed Forge tool |

The five typed wrappers use `forge:read`. `forge_call` uses `forge:write`, is hidden from clients without that scope, and for keyless loopback callers also requires `forge_call` in `NOTCHFOLK_MCP_WRITE_TOOLS`. `FORGE_MCP_TOOLS` is the upstream-name allowlist. When it is unset, it contains only `list_skills`, `read_skill`, `read_command`, `skills-search`, and `memory-search`; setting it replaces that list. This makes shell, file mutation, execution, browser mutation, and every other Forge write or destructive tool unavailable unless the operator names it explicitly.

### Notchfolk tools in Forge

Forge adds one action-based tool, following its existing `clipboard`, `packages`, and `security` pattern:

`notchfolk({action: string, arguments?: object = {}})`

`action` is the exact upstream Notchfolk tool name and `arguments` is its existing MCP argument object. The default `NOTCHFOLK_MCP_ACTIONS` allowlist is the real read-only core surface:

`list_tasks`, `list_calendar_events`, `list_calendars`, `get_meeting_link`, `parse_event_text`, `list_reminders`, `list_reminder_history`, `list_food_entries`, `get_water_entries`, `prayer_schedule`, `now_playing`, `list_media_players`, `get_lyrics`, `focus_state`, `focus_config`, `get_app_usage`, `list_notifications`, `get_notification_summary`, `get_system_state`, `get_router_stats`, `get_usage_quota`, `list_shelf_items`, `get_latest_update`, `search_clipboard`, and `get_clipboard_text`.

Setting `NOTCHFOLK_MCP_ACTIONS` replaces the default with a comma-separated exact allowlist. An operator can therefore opt into real write actions such as `add_task`, `add_reminder`, or `open_url`; the downstream Notchfolk token must independently carry the matching `:write` scope. The Forge tool is conservatively annotated as mutating and open-world because its configured action set may include writes. It performs the MCP initialize/initialized handshake, preserves the returned session id, then calls `tools/call` over streamable HTTP.

## Configuration

No credential is stored in source, documentation examples, generated files, or logs.

| Server | Environment variable | Meaning |
| --- | --- | --- |
| Notchfolk | `FORGE_MCP_URL` | Exact Forge streamable HTTP endpoint, normally `http://127.0.0.1:8931/mcp` |
| Notchfolk | `FORGE_MCP_KEY` | Forge HTTP bearer key |
| Notchfolk | `FORGE_MCP_TOOLS` | Optional replacement comma-separated upstream tool allowlist |
| Forge | `NOTCHFOLK_MCP_URL` | Exact Notchfolk streamable HTTP endpoint, normally `http://127.0.0.1:8765/mcp` |
| Forge | `NOTCHFOLK_MCP_TOKEN` | Notchfolk bearer token |
| Forge | `NOTCHFOLK_MCP_ACTIONS` | Optional replacement comma-separated upstream action allowlist |

Both URL and credential are required on their respective bridge side. Missing values return an actionable not-configured error. URLs and peer error bodies may appear in returned diagnostics; bearer values never do.

## Security and loop prevention

- Both directions use explicit allowlists, exact names, bounded request bodies, bearer authentication, and the peer's own authorization checks.
- Notchfolk's typed Forge wrappers are read-only. Its generic proxy is treated as a write even when an operator adds another read tool, so it cannot weaken Notchfolk's scope and keyless-write gates.
- Forge's one mixed-action tool is annotated conservatively. Notchfolk remains the final authority for per-domain read/write scopes.
- Calls do not forward arbitrary headers or credentials. Errors are reduced to plain messages with no traceback.
- The loop guard is allowlist exclusion, not a caller-controlled depth field. Notchfolk always rejects upstream Forge tool `notchfolk`; Forge always rejects Notchfolk bridge tools (`forge_call` and every `forge_` name), even if an environment allowlist names one. Thus Forge → Notchfolk → Forge and Notchfolk → Forge → Notchfolk cannot be constructed.

## Failure modes

| Failure | Tool result |
| --- | --- |
| URL or bearer variable missing | Names the missing variables and says how to configure them |
| Peer refuses authentication or authorization | Plain peer/HTTP error; other local tools remain available |
| DNS, connection, TLS, or timeout failure | Plain `unreachable` error with the endpoint and bounded timeout; no stack trace |
| Tool/action absent from the allowlist | Plain rejection naming the allowlist variable |
| Loop target requested | Plain loop-guard rejection, regardless of allowlist contents |
| Malformed JSON-RPC, SSE, missing session id, or upstream tool error | Plain protocol/tool error; server process continues |

## Test plan

### Notchfolk

- Unit-test the Forge proxy with a mocked FastMCP client transport: successful text/data responses, missing configuration, connection/timeout failure, allowlist rejection, and `notchfolk` loop rejection.
- Assert the registered wrapper schemas and `forge:read` / `forge:write` mappings through the existing MCP test conventions.
- Run the focused bridge test, the existing MCP Python tests, Python byte-compilation, and the repository's applicable formatting/lint checks.

### Forge Anything

- Unit-test the Notchfolk client against a local mock HTTP transport: initialize/session handshake and success, missing configuration, unreachable/timeout, action allowlist rejection, bridge-name loop rejection, HTTP errors, SSE parsing, and upstream `isError` mapping.
- Extend the MCP list/call acceptance test and pinned internal tool count.
- Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --locked`, and the repository smoke check used by CI.

### Live path

After mocked tests pass, start local Forge HTTP and Notchfolk FastMCP processes on loopback and make at least one protocol-level call in each direction where the local environment permits it. GNOME/D-Bus-backed results may remain unproved on the VPS; record that distinction in the handoff report.

## Rollout

1. Merge and deploy either repository independently; with no bridge environment variables, existing behavior is unchanged.
2. Start the peer on loopback HTTP and create a least-privilege bearer credential.
3. Configure the URL, credential, and only the desired allowlist entries in the service environment, then restart that one service.
4. Verify a default read call before opting into any write action.
5. Add write/destructive names one at a time. On Notchfolk, also grant `forge:write` (or the keyless `NOTCHFOLK_MCP_WRITE_TOOLS` entry); on Forge, grant the downstream Notchfolk token only the matching write scopes.
6. Roll back by removing the bridge environment variables and restarting; no data migration or uninstall is required.
