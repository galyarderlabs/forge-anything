# Changelog

All notable changes to Forge Anything will be documented in this file.

## [Unreleased]

## [4.29.0] - 2026-12-31

### Added

- **Blood language skill.** `.agents/skills/blood/` teaches the
  pre-alpha Blood language (Anomaly) guide-first: setup, the
  incremental `blood test` loop, services (`needs`/`provide`),
  syntax traps for Rust habits, and pre-alpha guardrails (no
  backward compatibility before 1.0, ownership-checker gaps,
  unaudited crypto/TLS, pin the version). Adapted from Anomaly's
  official guide (MIT) with attribution in the skill.
- **bloodmotion video engine + skill.** `video-render` gains a
  third engine: `engine: "bloodmotion"` forces it, and an HTML
  composition folder (`index.html` + `data-composition-id`) with
  no Node declaration auto-detects it when the binary is
  installed (Remotion/HyperFrames declarations still win).
  bloodmotion renders HTML to video with its own engine, no
  browser, ffmpeg only; Forge bridges to the operator-installed
  binary and vendors none of it. The adapted skill in
  `.agents/skills/bloodmotion/` carries Ginanjar Noviawan's
  copyright, the Apache-2.0 notice, and the changes made; the
  same attribution is recorded in the new root `NOTICE.md`.

Skill count is now 188.

## [4.28.0] - 2026-12-31

### Added

- **Kimi Code native plugin.** `.kimi-plugin/plugin.json` wires the
  whole system into Kimi Code: the 186 skills (`.agents/skills/`,
  invoked as `/skill:forge-anything:<skill>`), the 54 agents
  (`agents/<slug>.md`, the same renders Claude Code and OMP load —
  Kimi Code's custom-agent format ignores the unknown `skills:`
  field, so no Kimi-specific render), the 30 commands
  (`.agents/commands/`, typed as `/forge-anything:<command>`), the
  `using-forge-anything` bootstrap at session start through
  `sessionStart.skill` (no hook script), the Kimi Code tool mapping
  in `skillInstructions` and the bootstrap skill's
  `references/kimi-tools.md`, and the `forge-anything` MCP server
  declared inline. Install with
  `/plugins install https://github.com/galyarderlabs/forge-anything`;
  Kimi Code manages plugins only through the TUI, so
  `forge-anything upgrade --plugins` reports it as a manual step,
  like Cursor.

### Fixed

- **Mock-server test waits are bounded.** The notchfolk bridge
  tests' `accept()`/`join()` had no deadline, so a client that
  errored before sending every expected request hung the Windows
  CI job for the full 6-hour GitHub limit. Accepts and joins now
  fail fast with a clear message, `temp_file` names carry an
  atomic counter so parallel calls cannot collide, and every
  `rust.yml` job has a `timeout-minutes` cap.
- **Security alerts cleared.** All open plugin-scanner and
  Dependabot alerts fixed at the source: the three unpinned
  GitHub Actions in `pages.yml` are pinned to full commit SHAs,
  the anatomy print-sheet test compiles its script with
  `node:vm` instead of `new Function`, and the web lockfile's
  transitive `domutils` (3.2.2 -> 4.1.2) and `css-what`
  (7.0.0 -> 8.1.0) are updated past the advisories via overrides.

## [4.27.0] - 2026-12-28

### Added

- **`notchfolk-call` MCP tool.** One generic tool forwards any
  existing Notchfolk MCP tool by name (the MCP-as-a-tool pattern,
  like `artcraft-call` for FigCraft) instead of typed wrappers.
  Same-machine default: `http://127.0.0.1:8765/mcp` keyless
  loopback, no URL or key to configure; `NOTCHFOLK_MCP_URL` /
  `NOTCHFOLK_MCP_TOKEN` remain optional remote overrides, and a
  loop guard refuses to proxy Forge's own tools back.

## [4.26.18] - 2026-12-25

### Fixed

- **`/desktop` mobile controls no longer crop off-screen.** The
  five-button controller bar was ~484px wide with no cap, so on
  a phone it overflowed both edges and Left / Ctrl+Alt+Del were
  cut off. It is now capped to the viewport, wraps to a second
  row, and compacts under 560px.
- **`/desktop` overlay cursor matches the laptop cursor.** The
  overlay was a fixed 24px arrow; on a phone portrait frame
  (whole desktop in 390x219 CSS px) it spanned several rows, so
  its body sat a row below the laptop cursor. It now scales
  with the frame (~14 frame px, clamped 12-24px), anchors to
  the img rect instead of offset rounding, and the SVG tip is
  the exact point. Trackpad vertical gain uses the y scale,
  layout rounds instead of flooring both axes, and
  visualViewport resizes (mobile chrome/keyboard) relayout.

## [4.26.17] - 2026-12-25

### Fixed

- **GNOME typing focus via AT-SPI `grab_focus`, not coordinate
  guessing.** Entry extents mix pixel spaces (maximized
  Xwayland reports 2x logical, windowed reports physical
  pixels); live on BitChord both divisors missed the search
  entry in one state or the other and the typed text fired
  app shortcuts. The keyboard fallback now focuses the entry
  with `grab_focus` first — no coordinates — and only retries
  a coordinate click when the value stayed completely
  unchanged.

## [4.26.16] - 2026-12-25

### Fixed

- **GNOME computer-use typing actually lands and verifies.** The
  AT-SPI probe read the entry value through
  `iface.get_text(0, -1)`, which hits the PyGObject
  `Accessible.get_text()` override and always raised, so the
  value was always empty and the keyboard fallback never
  verified. It now calls `Atspi.Text.get_text` explicitly.
  The focus click also divided entry extents by the compositor
  scale factor (or 1), but Xwayland apps report physical
  pixels (BitChord: 3072-wide frame on a 1536 logical
  desktop), so both clicks missed the entry, focus never
  landed, and typed text fired app shortcuts. The divisor
  now comes from the app's own frame width over the logical
  screen width, and verification requires the value to have
  changed and contain the text.
- **`end_session` proves portal cleanup.** Portal session
  paths are snapshotted before the driver spawns; after
  shutdown Forge polls until every session created during
  the run is gone and reports pre-existing other-app
  sessions as untouched instead of counting them as a
  leftover, and errors naming any session still open.

## [4.26.15] - 2026-12-24

### Fixed

- **Computer-use session no longer refused by overlay check.**
  cua-driver 0.84 `get_agent_cursor_state` has no `visible`
  field; hidden overlay reports `position: null`.

## [4.26.14] - 2026-12-24

### Fixed

- **GNOME Wayland detection reads the live session, not inherited
  env.** The linger service can carry no `WAYLAND_DISPLAY` /
  `XDG_CURRENT_DESKTOP` at all, which silently disabled the portal
  path: `/desktop` fell back to `gnome-screenshot` (exit 1, no
  remote-allow dialog), and computer use spawned cua-driver with
  `DISPLAY`, so Xwayland opened its own oeffis portal session and
  the remote indicator stayed on after `end_session`, the overlay
  hid panel/dock, and background typing timed out on uinput.
  Detection now uses the live wayland socket + mutter auth file /
  gnome-shell process in the runtime dir; driver and helper spawns
  get fresh runtime dir + session bus; session label is injected
  into every computer call; input tools go foreground on GNOME.
- **`/desktop` streams over one WebSocket.** Frame polling + input
  posts each paid a tunnel round trip (measured ~1.4s), which was
  the delay and the phone/laptop pointer mismatch. The server now
  pushes frames and input streams up the same connection; HTTP
  polling remains the fallback. Pointer mapping uses separate
  x/y scales, floor pixel mapping, and the stream position offset;
  a quiet desktop heartbeats its frame so the stall watchdog no
  longer restarts a healthy session.


## [4.26.13] - 2026-12-23

### Fixed

- **GNOME keyboard fallback no longer claims unverified success.**
  `type_text` through the AT-SPI fallback is gated on the entry
  value actually containing the typed text; a mis-targeted click
  or unreadable entry now surfaces as failure instead of success.

## [4.26.12] - 2026-12-23

### Fixed

- **Computer-use keyboard works on GNOME Wayland again.**
  Foreground `type_text`/`press_key` refused when cua-driver
  had no trusted compositor adapter (its WinRects Shell helper
  not loaded), and AT-SPI text writes refuse on egui/canvas
  entries. Forge now proves focus itself via AT-SPI — entry
  extents for a real pointer click, active-window pid for bare
  keys — and retries through the driver's own libei portal
  session at desktop scope. Still no X11 display, so Xwayland
  never opens its own portal session and the remote indicator
  dies with the driver at `end_session`.

## [4.26.11] - 2026-12-23

### Fixed

- **`/desktop` logout stops the GNOME remote session again.**
  The stop was gated on live sessions, and every login mints a
  12-hour session, so stale sessions from earlier logins counted
  as viewers and the indicator stayed on after logout. It is now
  gated on sessions that polled a frame or sent input in the last
  15 seconds.
- **`/desktop` pointer lands where the overlay cursor is.** The
  viewer image is sized to the exact displayed frame rect instead
  of `object-fit` letterboxing inside a full-viewport box, the
  frame-to-logical scale is endpoint-exact, `videoscale` no
  longer bakes in borders, and input posts time out so moves
  cannot trail behind a hung request.

## [4.26.10] - 2026-12-23

### Fixed

- **GNOME's orange remote indicator no longer stays on after
  `end_session`.** The holder was never cua-driver: with an X11
  display the driver injects via XTest, and Xwayland
  (`-enable-ei-portal`) opens its own liboeffis RemoteDesktop
  portal session for that input — owned by Xwayland for the whole
  login, and the portal refuses `Close` from any other client, so
  no cleanup could turn the indicator off. Forge now spawns the
  driver Wayland-only on GNOME Wayland (no `DISPLAY`/`XAUTHORITY`),
  so input goes through the driver's own libei/portal session,
  which closes with it at `end_session`. Verified by listing
  portal sessions before/during/after a run. An indicator already
  stuck from an older XTest run clears at the next relogin and
  does not recur. The priming move also falls back to screen
  centre, never the top-left hot corner.

## [4.26.9] - 2026-12-23

### Fixed

- **Computer use no longer covers the GNOME panel/dock, the remote
  indicator closes with the session, and relogin no longer breaks
  the driver.** Sessions always run under a known label so the
  agent-cursor overlay can be addressed; it is disabled after the
  portal prime and verified hidden, or the session is refused.
  `end_session` kills the driver's whole process group and stops
  any cua-driver daemon holding the portal session. The driver
  and portal helper spawn with a fresh display environment
  resolved from the runtime dir, so the lingered service's stale
  XAUTHORITY from before a relogin cannot kill the driver before
  it requests remote interaction.

### Added

- **`anatomy` skill: explain an idea as a crafted isometric machine.**
  Adopted from [wheresryan22/anatomy](https://github.com/wheresryan22/anatomy)
  (MIT, vendored at upstream `1482e84`): detailed interactive isometric
  SVG figures with many small solid parts, four-tone shading, optional
  WebGL shaders inside the drawing, a beta true-3D mode, and printable
  A4 sheets. Kit, references, and scripts ship in
  `.agents/skills/anatomy/`; upstream examples stay upstream.

## [4.26.8] - 2026-12-22

### Fixed

- **One GNOME remote-interaction dialog per computer-use run.**
  A portal grant belongs to the process that opened it, so Forge
  asking upfront in its own helper only added a second dialog when
  cua-driver's first foreground click/Enter opened its own session.
  Forge's helper is gone; `start_session` now primes the driver's
  own portal session with a harmless pointer move to its current
  position, so the single dialog appears upfront and later input
  reuses it. `end_session` shuts the driver down, closing its
  portal session and turning the indicator off.

## [4.26.7] - 2026-12-22

### Fixed

- **Computer-use permission flow; `/desktop` mouse buttons.**
  On GNOME Wayland `start_session` now requests the
  remote-interaction permission upfront instead of mid-run, and
  `end_session` closes that portal session so the indicator
  turns off. The desktop viewer gains explicit Left/Right mouse
  buttons and faster, lighter frames.

## [4.26.6] - 2026-12-22

### Fixed

- **`/desktop` logout, cursor, and lag; computer-use panel/indicator.**
  Chunked request bodies are decoded (the tunnel forwards the
  empty logout POST chunked, which was rejected and left the user
  logged in), logout stops the GNOME portal session when the last
  viewer leaves, the viewer no longer clamps the cursor against a
  mid-decode frame size (pointer teleported top-left), frames are
  smaller with ETag revalidation over keep-alive connections, and
  cua-driver runs `--direct` so end_session actually ends its
  portal session and cursor overlay instead of a daemon proxy.

## [4.26.5] - 2026-12-21

### Fixed

- **GNOME remote-desktop indicator stuck after `end_session`.**
  Shutdown used SIGKILL for both cua-driver and the `/desktop`
  portal helper, so `org.freedesktop.portal.Session.Close` never
  ran and the indicator stayed on after the session was gone.
  Both now stop gracefully: the helper closes its portal session
  and terminates gst on stdin EOF/SIGTERM, `desktop.rs` stops it
  by closing stdin with a grace period before killing, and
  cua-driver gets stdin EOF, then SIGTERM (unix), then SIGKILL
  only after the grace period.

## [4.26.4] - 2026-12-21

### Fixed

- **Voice narration never speaks tokens, ids, or coordinates.**
  Narrator shape is allowlisted to plain descriptors and every
  spoken line is sanitized; clicks name the label in plain words.

- **Agent-cursor overlay disabled on `start_session`.** Its X11
  overlay window on GNOME Wayland correlates with the same cogl
  assertion floods as portal capture; Forge now turns it off
  (best effort) right after a session starts.

## [4.26.2] - 2026-12-21

### Added

- **`forge-anything voice test [text...]`.** One synchronous speech
  request through the saved voice config, played on the machine,
  result in plain words (HTTP code, bytes, model). Narration is
  silent by design, so this is the diagnostic when nothing is
  heard; a 403 names the gateway allowed-models fix.

### Fixed

- **GNOME panel/dock vanishing after computer use.** cua-driver's
  `get_window_state` grabbed a portal screencast screenshot by
  default, and a logical `end_session` left the driver process
  (and its stuck capture session) alive; the shell then stopped
  drawing panel and dock. Computer use is now element-only by
  default (`include_screenshot=false` forced; `get_desktop_state`
  and `zoom` refused on Wayland unless `allow_capture=true`), and
  `end_session` closes the driver process so the portal session
  is truly released.

## [4.26.1] - 2026-12-21

### Fixed

- **/desktop pointer snapped to the top-left corner on GNOME
  fractional scaling.** Portal input takes logical coordinates
  (`logical_size`), but the helper sent stream pixels; past the
  logical bounds the portal rejects the move ("Invalid position")
  and the pointer resets. Input now maps frame pixels to logical
  coordinates per axis and clamps inside the stream.
- **/desktop lag.** Frames were 1280px wide with the full height
  kept (1280x1080, squashed, ~265KB each); now 1024 wide at the
  correct aspect, quality 40, 10fps, and the viewer's input pump
  keeps only the latest move while a post is in flight instead of
  queueing stale positions behind a slow tunnel.

## [4.26.0] - 2026-12-21

### Added

- **Computer-use voice narration.** Each meaningful `computer-call`
  step speaks one short line on the machine running Forge, through
  an OpenAI-compatible base URL the operator sets (`config set
  voice-api-base` / `voice-model`, optional `voice-api-key`,
  `voice-voice`, `voice-narrator-model`; `voice-narration off`
  mutes). The calling agent may pass its own `narration` line per
  step; otherwise a narrator model through the same router or a
  plain template speaks. Playback is cross-platform (paplay/pw-play/
  aplay/ffplay/mpv, afplay, PowerShell SoundPlayer), serialized and
  deduped, and an unset, muted, or unreachable voice endpoint means
  silent computer use, never a failed call. Forge still holds no
  model key of its own. See docs/computer-use-voice.md.

## [4.25.6] - 2026-12-20

### Fixed

- **computer-call now forwards structuredContent.** The MCP bridge
  dropped it, so cua-driver's snapshot_id, element_token/frame, and
  screenshot size never reached the agent; clicks with a bare
  element_index were rejected and screenshots had no scale metadata.

## [4.25.5] - 2026-12-20

### Fixed

- **`/desktop` no longer freezes after approving the GNOME dialog,
  and the controls moved to a bottom controller bar.** The portal
  frame pump read the GStreamer pipe with a buffered `read(65536)`,
  which blocks until 64 KB or EOF — frame tails sat in the buffer
  until the next frame filled it, a frozen picture on a quiet
  desktop; it now uses `read1`. The viewer's frame fetch had no
  timeout and awaited image decode, so one hung fetch froze the
  page for good; it now times out and always recovers. Pointer
  moves coalesce in the helper so clicks do not backlog, the
  pipeline drops stale frames instead of queueing them, helper
  + GStreamer stderr log to files instead of `/dev/null`, a dead
  frame pump now takes the helper down instead of reporting
  "ready" over a frozen frame, and a frame file stale for 30s
  restarts the portal session automatically. The top
  bar is now just the name and Log out; Keyboard, Fullscreen, and
  Ctrl+Alt+Del sit in a controller bar centered at the bottom.

## [4.25.4] - 2026-12-20

### Fixed

- **`/desktop` is now standard remote mouse + keyboard, and much less
  laggy.** Touch was a touchscreen (tap where you want the click, and
  parallel input fetches could arrive reversed and eat it); now the
  phone screen is a trackpad — drag moves the cursor (drawn as an
  overlay, since GNOME does not embed it), tap clicks at the cursor,
  two-finger tap right-clicks, two-finger drag scrolls,
  press-and-hold drags — input goes through one ordered queue, and a
  Keyboard button opens the phone keyboard. Frames are downscaled to
  1280px wide at lower JPEG quality instead of full-resolution, which
  was the lag through the tunnel; input coordinates scale back.

## [4.25.3] - 2026-12-20

### Added

- **Mistral Vibe plugin hooks.** The Vibe bundle now ships `ai.mistral.vibe/hooks.toml` with the same session-start bootstrap other harnesses inject (using-forge-anything skill plus workdir `MEMORY.md`/`USER.md`), so `/hooks` in Vibe shows `forge-anything:session-start` instead of nothing. Re-run `forge-anything install vibe` and start a new session. The same command now also writes every Forge agent as a selectable agent in `~/.vibe/agents/forge-<name>.toml` — plugins can only ship subagents, so `/agent` showed only `default`; now `/agent forge-<name>` picks a Forge agent.

### Fixed

- **`forge-anything upgrade` now refreshes the installed Vibe plugin.** Vibe has no update command and the bundle ships inside the binary, so upgrading left `~/.vibe/plugins/forge-anything` (and the selectable `forge-*` agents) a version behind until a manual `install vibe`. Every upgrade now re-runs the new binary's `install vibe` when a copy is installed, with or without `--plugins`.

- **`/desktop` viewer on a phone: fullscreen, touch control, less delay.** The viewer only listened to mouse events, so touch did nothing; it now uses pointer events (tap = click, drag = move with button held, via new down/up input on every platform incl. the GNOME portal), has a Fullscreen button that also locks landscape where the browser allows, and polls frames adaptively (next frame as soon as the last lands, ~15 fps) with lighter JPEGs from the portal stream.

### Changed

- **`desktop-key` now speaks the same verbs as `mcp-key`: `show|create|rotate|delete`.** `show` prints the current key raw, `create` refuses when a key exists, `rotate`/`delete` refuse when none does, and rotation is live at once (the key is read fresh per request, no restart). The first-release verbs stay as aliases: `generate`, `set`, `status`, `revoke`. When `FORGE_DESKTOP_KEY` is set in the environment, `create`/`rotate`/`delete`/`revoke` say so instead of pretending the saved key is live.

## [4.25.2] - 2026-12-20

### Fixed

- **`/desktop` on GNOME Wayland: the portal dialog never appeared.**
  The portal helper listened for the request response on a path built
  from one handle token while sending a different token in the method
  options, so `CreateSession` timed out and no dialog was ever shown.
  Two more GNOME rejections were found on a real machine and fixed:
  embedded cursor mode is unavailable and remote-desktop sessions
  cannot persist, so the approval dialog now appears and is approved
  once per portal session start.

## [4.25.0] - 2026-12-19

### Added

- **`forge-anything install vibe`.** Mistral Vibe has no plugin install command of its own, so the CLI now installs the bundled Vibe plugin itself: the bundle is built into the binary and `install vibe` writes it to `~/.vibe/plugins/forge-anything` (or `$VIBE_HOME/plugins/forge-anything`), replacing any previous install and printing the `/reload-plugins` next steps. No repo clone, no manual copy.

## [4.24.0] - 2026-12-19

### Added

- **Mistral Vibe plugin.** `.vibe-plugin/forge-anything/` is a native Vibe bundle (Agent Plugins 1.0): the skills, every Forge agent as a Vibe subagent, and an `mcp.json` starting the `forge-anything` stdio MCP server. Copy it to `~/.vibe/plugins/` and `/reload-plugins`; step-by-step in docs/INTEGRATION.md. The bundle is generated by `scripts/sync-vibe-plugin.py` (real copies, no symlinks — Vibe rejects paths escaping the plugin folder) and its version syncs with every other plugin manifest. It deliberately does not live at the repo root: a root `plugin.json` breaks Codex hook loading.

## [4.23.0] - 2026-12-19

### Added

- **`/desktop` on GNOME Wayland, through the xdg-desktop-portal.** GNOME blocks screen capture and synthetic input for other apps, so `/desktop` there now opens a portal RemoteDesktop + ScreenCast session: approve the screen-sharing dialog on the machine once and the desktop goes live in the browser, frames over PipeWire, mouse/keyboard through the portal Notify methods. A restore token is persisted (0600) so later sessions can skip the dialog where supported. Needs `python3-gi` and `gst-launch-1.0` with `pipewiresrc` on the machine; missing pieces and a denied dialog answer with a clear message in the viewer instead of a black screen.

## [4.22.0] - 2026-12-19

### Added

- **`/desktop`: this machine's desktop, live in a browser, on the same domain as `/mcp`.** Forge on a VPS (Xfce/X11), Windows, or macOS serves its desktop at `/desktop` through the tunnel that already exists: open it, enter the desktop key, and the real desktop appears full-screen with mouse, scroll, and keyboard control. The desktop key is separate from the MCP bearer token (agents vs human; revoke either without breaking the other) and is managed with the new `forge-anything desktop-key generate|set|status|revoke`. No key configured means the endpoint is disabled entirely. Linux X11 captures via scrot/ImageMagick/ffmpeg and inputs via xdotool; Wayland via grim/spectacle + ydotool; GNOME Wayland, which blocks both, answers with a clear message instead of a black screen. Windows runs through PowerShell, macOS through screencapture (+ cliclick for the mouse). Logins are rate-limited, the session cookie is HttpOnly + SameSite=Strict, and logins/logouts/input are audit-logged.

## [4.21.5] - 2026-12-19

### Fixed

- **Shell commands containing `)` no longer pin a CPU core forever.** The sudo rewrite scanned each word until a delimiter, and `)` was a delimiter the outer loop never consumed, so any command with an unquoted closing paren — `echo $(date)`, a subshell, `for ...; do echo $(basename $t); done` — looped forever allocating an empty word, one thread at 100% CPU per such call, and the call never returned. The closing paren is now consumed as a word terminator. The next-word peek after a `sudo` also scans in place instead of collecting the rest of the command.

## [4.21.4] - 2026-12-19

### Removed

- **Hermes setup prompt is docs-only.** The `forge-anything hermes-setup-prompt` CLI subcommand and the README paste section are gone; the copy-paste prompt lives only in docs/INTEGRATION.md, and docs/QUICK_START.md links to it.

## [4.21.3] - 2026-12-18

### Added

- **Hermes copy-paste setup.** Hermes' install-time security scan blocks the plain plugin install for this repository (false positives on skill text), and Forge Anything is deliberately not in the official Hermes plugin catalog. The supported path is now one prompt block, prominent in the README and docs/INTEGRATION.md, that users paste into their own Hermes agent: it reads the raw docs, explains why the install is blocked and what Forge gives Hermes (skills, agents via `/agent`, slash commands, hooks), asks explicit confirmation before changing any config, then installs with the scan workaround and the gateway-injection grant and verifies. New `forge-anything hermes-setup-prompt` prints the same text.

## [4.21.2] - 2026-12-18

### Changed

- **Dependency updates.** rusqlite 0.34 to 0.40.2, async-tungstenite 0.32.1 to 0.35.0, tokio 1.54.1 to 1.54.2, and the HOL ai-plugin-scanner GitHub Action 1.2.823 to 1.2.826. No API changes were needed; the full test suite passes on Linux, Windows, and macOS.

## [4.21.1] - 2026-12-18

### Fixed

- **The server no longer pins multiple CPU cores.** A deployed server sat at 452% CPU (90C laptop). Root causes, each reproduced: JSON string parsing was quadratic (the remaining input was re-validated as UTF-8 per character, so a 5 MB string pinned a core for over a minute — any large tool argument or base64 API response did this, several at once pinned several cores); the HTTP accept loop retried accept errors (EMFILE under a connection flood) with no pause, spinning a core and flooding the log; and the session store kept full arguments and results of every tool call forever, growing state.db to gigabytes so every insert cost more. Parsing is now linear with a nesting-depth cap; accept errors back off exponentially; connections are capped at 64 with a 64 KB header budget; stored records truncate at 64 KB and prune to the newest 50k. Also hardened in the same pass: shell pipes drain from spawn (output past the pipe buffer deadlocked until timeout) with a 16 MB capture cap, glob/grep walks skip symlinked directories and stop after 200k entries, glob matching no longer backtracks exponentially, and the browser runtime is capped at two worker threads.

## [4.21.0] - 2026-12-17

### Added

- **Blender, Mobbin, and Colab bridges (71 tools, 185 skills).** `blender` drives installed Blender headless (`blender -b --python`) or through the community MCP-for-Blender addon socket (live session, localhost only), detecting what's present and giving plain-words install guidance instead of downloading anything. `mobbin` reports Mobbin's official hosted MCP state (Streamable HTTP, OAuth, paid plan) and hands back the exact client config; Forge holds no Mobbin token. `colab` does the same for Google's official colab-mcp bridge, with honest free-tier limits (T4 typical, never guaranteed, 12h max session, idle reclaim, mining/torrents/multi-account prohibited) so heavy Cycles/video renders can offload to free GPU when the local one is weak. New skills `blender-3d`, `mobbin-design`, `colab-gpu-offload` rostered to the designer, videomaker, and game-developer agents.

## [4.20.12] - 2026-12-17

### Fixed

- **Media generation failures name their cause.** `image-generate`/`video-generate` transport failures arrived as a bare "HTTP 0" with an empty body because the curl helpers discarded curl's stderr. The diagnosis (DNS, connection reset, timeout) now rides in the error. The Windows CI failure that exposed this was a test-server socket inheriting non-blocking mode on Windows and dropping the connection; the accepted stream is now forced blocking.

## [4.20.11] - 2026-12-17

### Fixed

- **Forge slash commands work in Hermes gateway/mobile/web sessions.** Hermes refuses plugin message injection there unless `allow_gateway_injection` is granted (disabled by default), so `/agent <slug> <goal>` and every Forge command died with "could not be injected into this session" while bare `/agent` (a plain reply) worked. The command text now queues per session and is delivered via the `pre_llm_call` context on the next turn; the reply names the config grant that makes commands run immediately.

## [4.20.10] - 2026-12-16

### Fixed

- **Backgrounded sudo keeps its askpass helper.** `sudo pacman -Syu &` in the `shell` tool failed with "unable to run .../askpass.sh: No such file or directory": the helper was deleted when the shell call returned, before the background sudo authenticated. The helper now survives drop with a 180s grace period (shared cleanup thread, retry on failed removal); the script holds no password. Helper dirs are also unique per call.

## [4.20.9] - 2026-12-16

### Fixed

- **Stored sudo password survives a fingerprint-first PAM stack.** With pam_fprintd ahead of pam_unix, `sudo -S` fed one password line that the fingerprint module consumed; after its timeouts sudo reported "no password was provided" and authentication never happened. The `packages` tool and a literal `sudo` in the `shell` tool now serve the stored password through a temporary SUDO_ASKPASS helper (`sudo -A`, a 0700 script in a 0700 temp dir execing the binary's internal `askpass` command, removed when the command finishes): sudo invokes the helper for every password prompt, so the password is still served when pam_unix prompts after the fingerprint timeout. The password is never written to disk by the helper, put in argv, or fed on stdin; output scrubbing is unchanged. If the helper cannot be created, the fallback is `sudo -S` with the password line repeated. A fed sudo also gets a 120s default shell timeout, since the fingerprint prompt can sit for its full PAM timeout first.

## [4.20.8] - 2026-12-16

### Fixed

- **`config set <key> -` prompts at a terminal.** Reading the value from stdin printed nothing, so at a terminal it looked stuck. It now prints `type the value for <key>, then press Enter: ` to stderr when stdin is a terminal; piped input is unchanged.

## [4.20.7] - 2026-12-16

### Added

- **`sudo-password` setting, Hermes-style.** `forge-anything config set sudo-password -` stores the operator's sudo password in the 0600 config file (plaintext, the Hermes Agent trade; docs say to prefer a narrow passwordless-sudo rule). With it set, the `packages` tool runs system managers (pacman, apt, dnf, snap, fwupd) through `sudo -S`, feeding the password on stdin, and a literal `sudo` at a command position in the synchronous `shell` tool is rewritten the same way. The password never appears in argv, logs, or tool output (scrubbed before output shaping), and `config get`/`list` mask it completely. Without the setting, behavior is unchanged: passwordless `sudo -n`, else the exact command is reported.

## [4.20.6] - 2026-12-15

### Added

- **`video-styles` skill: 66 vertical-video looks with a chooser.** Adapted from satyaxbt/reel-skills (MIT) as one skill, not 66: a style chooser (ask, shortlist, show three with fit, risk and honest shipped/showcase/inferred status), a catalog of all 66 styles by family, per-style art direction (palette, type, light, material, camera, transition, sound, look rules, motion, storyboard, pitfalls), each style's example drawing code, the canvas runtime kit, a working template, a deterministic renderer and a QA gate. Renders through the bundled kit or Forge `video-render` when the project is Remotion/HyperFrames. Preview images (~60 MB) and vendored three.js are not shipped; the skill says how to fetch three.js at project setup for 3D styles. The library is now 182 skills; `video-styles` is rostered to the videomaker agent.

## [4.20.5] - 2026-12-15

### Fixed

- **Status tells the truth about a dead tunnel, and the tunnel revives itself.** After a wifi drop, `cloudflared` can stay alive with a dead connection (public health answers HTTP 530) while `forge-anything status` said `Tunnel: running`, because it only reported process state, and `Restart=always` never fired because the process never exited. `status` now probes the local and public health endpoints and prints a plain-words `Connection:` line (connected, disconnected, or error, with the reason and the `forge-anything restart` fix). `deploy` also installs a tunnel watchdog on every backend (systemd timer + oneshot, launchd `StartInterval` agent, repeating scheduled task) that runs the internal `tunnel-heal` check every two minutes and restarts only the tunnel when the local server answers but the public endpoint fails on two probes about ten seconds apart. Existing installs pick the watchdog up via `restart`/`start`, a re-deploy, or `upgrade` (including an up-to-date run, since the upgrade into this version is run by the old binary); `stop` disarms it.

## [4.20.4] - 2026-12-15

### Fixed

- **Hermes `/agent` reads the live agent memory.** The handler resolved SOUL.md/MEMORY.md only from the plugin clone's stock `.agents/agents/` tree, whose MEMORY.md files are templates the MCP `memory` tool never writes. It now resolves in the MCP's own layer order: repo `.agents/agents/` walking up from the cwd, then the Forge workdir `agents/` (`$FORGE_HOME` or `~/forge-anything/agents`) where the memory tool writes, then `~/.agents/agents/`, then the stock tree. Bare `/agent` lists the union across layers.

## [4.20.3] - 2026-12-15

### Fixed

- **Hermes plugin installs on current Hermes.** A fresh-profile test on Hermes v1.0.4 found enable refused because the manifest lived in `.hermes-plugin/`; current Hermes expects `plugin.yaml` and `__init__.py` at the plugin root. Both now exist at the root (manifest version-synced, `__init__.py` a shim delegating to `.hermes-plugin/`), so `hermes plugins install galyarderlabs/forge-anything --enable` works without breaking the older layout.
- **Hermes `/forge-plan` and `/forge-review`.** Hermes owns `/plan` and `/review` as built-ins and silently skipped Forge's commands with those names; they now register namespaced on Hermes only. Other harnesses keep the plain names.
- The install-time Hermes security scan block (DANGEROUS verdict on skill text, `--force` does not override) and the `plugins.scan_on_install: false` workaround are documented in docs/INTEGRATION.md.

## [4.20.2] - 2026-12-15

### Added

- **Workdir layout rules, enforced per tool call.** The Forge workdir has one canonical layout and the server creates it on start: log files in `logs/`, scripts in `scripts/`, render and build projects in `projects/` with output inside the project, generated images and screenshots in `images/`, generated videos in `videos/`. The rule is written into the workdir `AGENTS.md` (appended once to an existing one), the bootstrap skill, the media skills, and the tool descriptions: never scatter files in the workdir root or the user's home directory.

### Changed

- Scheduler log moves from the workdir root to `logs/schedules.log` (an existing root copy is migrated on start). `start-job` logs live in `logs/jobs/` and shaped `shell` full logs in `logs/`, instead of the temp directory. Browser screenshots save to `images/` instead of a temp file. The Windows upgrade helper log lands in the workdir `logs/` folder instead of beside the binary.

## [4.20.1] - 2026-12-14

### Added

- **Unified process runner.** `start-job` takes deterministic readiness conditions: `wait_for_regex` (pattern in the job log), `wait_for_port` (TCP port open on localhost), and `settle_ms`, all of which must hold before the call returns ready, bounded by `wait_timeout` with fast-fail when the process exits first. `shell` async plus `task-status` stays working for compatibility.
- **Structure-aware output shaping.** A partial `read` of a large file appends an outline of the headings and declarations outside the returned range. Large `shell` output keeps error and stack lines plus the tail instead of a blind head cut, with the full log saved to a session buffer file named in the result.

## [4.20.0] - 2026-12-14

### Added

- **Post-write diagnostics.** After `write`, `edit`, or `patch`, the nearest project marker picks the checker (Cargo.toml, tsconfig.json, go.mod, pyproject.toml) and compiler or linter errors come back in the same tool response. `diagnostics: false` opts out; a checker never fails the write.
- **Regex grep.** `grep` accepts `regex: true` for regular-expression search; literal substring stays the default.
- **Skill self-authoring.** `skill-create` writes a new SKILL.md with validated frontmatter and refuses overwrite; `skill-patch` edits an existing skill by exact-once replacement with frontmatter re-validation.
- **Local scheduler.** `schedule` creates, lists, and removes cron or interval jobs stored in the workdir; a background thread runs due jobs while the server runs and logs results.
- **Video render bridge.** `video-render` renders programmatic video through Remotion or HyperFrames installed on the machine, with plain-words install guidance when neither is present. Tool count 64 to 68.

### Fixed

- Firefox `browser-open` no longer reports a 30 second timeout after the page already loaded.

### Changed

- Docs positioning: Forge is the whole system and the foundation standard, essential tools for an agentic company or a personal assistant, earn as a stage. The flow is unified everywhere, in every skill, agent, and command: intention > goal > shipped > earned > hopeback.

## [4.19.14] - 2026-12-14

### Added

- **Computer use via cua-driver.** `computer-call` forwards one call to cua-driver's MCP server (`cua-driver mcp` over stdio) to drive the real desktop on macOS, Windows, and Linux: list apps and windows, snapshot a window's accessibility tree plus screenshot, click, type, press keys, scroll, drag, launch apps. `computer-list` reports whether the driver is installed and lists its tools. Same bridge shape as ArtCraft; when the driver is absent both tools error in plain words. Tool count 62 to 64.

## [4.19.13] - 2026-12-14

### Added

- **Visible browser by default.** `browser-open` opens a real window when the machine has a screen, so the work can be watched and taken over; headless is the default only on servers and display-less sessions, or when `headless=true` is asked for. Browser profiles persist under the Forge workdir, so a login done once in the visible window survives later sessions.

### Fixed

- `skills-search` and `browser-type` now use their documented defaults: case-insensitive search and clearing the field before typing.
- Display detection on macOS and Windows no longer treats daemons, cron jobs, and services as having a screen.

## [4.19.12] - 2026-12-13

### Added

- **browser-open can pick the browser.** `browser=firefox` forces the Firefox BiDi path even when Chrome/Brave is installed; `browser=chrome` is strict and errors when no Chrome-family binary exists. Unset keeps the old order: Chrome family first, Firefox fallback.

### Fixed

- The `update-scripts` setting is read fresh on every `packages` call, so `config set` applies without a server restart.

## [4.19.11] - 2026-12-13

### Added

- **Packages covers the operator's own update scripts.** Executable `update-*` scripts in `~/.local/bin` and `~/bin` are listed by `outdated` and run by `update`, all at once or one by name. The new `update-scripts` setting (`forge-anything config set update-scripts update-a,update-b`) narrows discovery to the scripts actually in use. Paru, snap, and fwupd joined the manager set.

## [4.19.10] - 2026-12-13

### Added

- **Packages tool.** List pending system updates and run them per manager (pacman, yay, apt, dnf, brew, winget, flatpak, npm global). System managers use passwordless sudo when available and otherwise report the exact command to run.
- **Windows and macOS CI.** The full test suite and a live MCP smoke now run on Windows and macOS, not only the installer.

### Fixed

- **Windows and macOS foundations.** Home from USERPROFILE, config in %APPDATA% and ~/Library/Application Support, PowerShell for the shell tool on Windows, .exe/.cmd/.bat program lookup, Chrome/Brave in Program Files and /Applications, certutil checksum verification, smoke.ps1, and PATH-first service command resolution.

## [4.19.9] - 2026-12-13

### Fixed

- **Desktop screenshot on GNOME 51.** GNOME closed its shell screenshot API even to gnome-screenshot, so on Linux the tool now falls back to the xdg desktop portal, which shows a permission dialog. Other desktops keep capturing directly.

## [4.19.8] - 2026-12-13

### Fixed

- **Clipboard write waits properly off Linux.** Detached success now applies only to Linux selection servers; pbcopy and PowerShell are waited on with a 10-second bound and their error output kept.

## [4.19.7] - 2026-12-13

### Fixed

- **Clipboard write reports success.** wl-copy and xclip stay running to serve the selection, so the write no longer waits for them to exit; still running after a grace second means the clipboard is set.

## [4.19.6] - 2026-12-13

### Fixed

- **Tunnel survives a boot-time network race.** The deployed units now set `StartLimitIntervalSec=0`, so cloudflared exiting fast while DNS is still down at boot retries until the network is up instead of hitting systemd's start limit and staying down.
- **Desktop helpers time out.** `notify`, `clipboard`, and `desktop-screenshot` cap each desktop command at 10 seconds and hard-kill a hung helper (wl-paste waits forever on an empty clipboard). `desktop-screenshot` also tries `spectacle` on KDE.

## [4.19.5] - 2026-12-13

### Added

- **Desktop screenshot tool.** `desktop-screenshot` captures the whole screen as PNG (grim/scrot/import/gnome-screenshot on Linux, screencapture on macOS, PowerShell on Windows), saved under the workdir `images/` folder and returned as image content. Tool count is now 61.

## [4.19.4] - 2026-12-13

### Added

- **Notify and clipboard tools.** `notify` shows a desktop notification and `clipboard` reads or writes clipboard text, on Linux, macOS, and Windows. Tool count is now 60.
- **Session start injects memory.** The plugin hook now reads the workdir `MEMORY.md` and `USER.md` and injects them full alongside the bootstrap skill, frozen at session start, in every harness. The agent begins knowing instead of having to call `memory-snapshot` itself. MCP-only clients still use the tool; the protocol has no hook.

## [4.19.2] - 2026-12-12

### Changed

- **The workdir seeds usable content.** On server start the full bundled agent set is copied into `agents/<slug>/` with `SOUL.md` and `MEMORY.md` each, so every agent is visible, editable, and carries its own writable memory. `company/COMPANY.md` and `docs/design/DESIGN.md` arrive as examples to replace with real values, and `USER.md` as a template with fields to fill. Nothing existing is overwritten.
- **Workdir issues live in `issues/`.** No hidden `.agents/` inside the workdir; repo projects keep `.agents/issues/`.

## [4.19.1] - 2026-12-12

### Changed

- **The workdir carries the full scaffold layout.** `~/forge-anything` now also gets `images/`, `videos/`, `company/`, `docs/reports/`, `docs/design/`, `docs/departments/` with one folder per department, and `WORKFLOW.md`, created on server start without overwriting anything.
- **Generated media lands in the workdir.** `image-generate` defaults into `images/` and `video-generate` into `videos/` with timestamped names, instead of a temp directory. An explicit `output` still wins.

## [4.19.0] - 2026-12-12

### Changed

- **The workdir is the Forge home.** `~/forge-anything` holds `AGENTS.md` rules, `README.md`, `MEMORY.md`, `USER.md`, `state.db`, and `agents/<slug>/` where each agent keeps its own `SOUL.md` and `MEMORY.md`, instead of one shared memory for everything. The layout is created on server start and never overwrites existing files; state from `~/.forge-anything` migrates in. Skills stay in `~/.agents`. `FORGE_HOME` overrides the workdir.
- **Memory budgets rise**: project 32,000 chars, agent 16,000, user 8,000.

## [4.18.1] - 2026-12-12

### Changed

- **Forge user state moves to `~/.forge-anything`.** `.agents` is the skills.sh standard directory, so skills and commands stay there, while Forge's own state (user-layer agents, `USER.md`, the session database) moves out. Legacy `~/.agents/agents` still reads as fallback; `USER.md` and `state.db` migrate on first touch.

## [4.18.0] - 2026-12-12

### Added

- **Memory snapshot.** `memory-snapshot` renders the curated memory once per session (project `MEMORY.md`, user `USER.md`, one agent's `MEMORY.md` when named), with usage headers, and freezes it, so mid-session writes appear next session. CLI: `forge-anything memory snapshot [--agent <slug>]`.
- **Persisted session search.** Every tool call is recorded (name, arguments, result, timestamp, session id) in SQLite with FTS5 at `~/.agents/state.db`. `session-search` searches across restarts, ranked, with an optional session filter. CLI: `forge-anything session-search <query>`.
- **Memory reflect.** `memory-reflect` turns a session or a file into deterministic proposals (new, merge, conflict). Dry run by default; apply writes through the `memory` semantics; conflicts never apply. CLI: `forge-anything memory reflect --source session|<path> [--apply]`.
- **ASD-STE100 at 80% for technical text.** The bootstrap skill and `anti-slop-constraint` now carry the controlled-language mode for docs, instructions, reports, and skill text. Human copy keeps the anti-slop rules.

### Changed

- **`memory-retain` removed.** Blind append broke the memory budget invariant; `memory add` is the write path. The server now carries 58 tools.
- **Plugin upgrade skips too-old harness CLIs** with a plain reason instead of failing the whole run.

## [4.17.8] - 2026-12-12

### Fixed

- **Plugin upgrade finds harness CLIs outside PATH.** Run from a service or MCP shell, `upgrade --plugins` reported installed harnesses as missing when their CLI lives in a user bin directory the service PATH lacks (omp in `~/.bun/bin`, for example). Detection now also checks `~/.bun/bin`, `~/.local/bin`, `~/.cargo/bin`, `~/.npm-global/bin`, `~/.deno/bin`, and `~/go/bin`, and runs the resolved path.

## [4.17.7] - 2026-12-12

### Fixed

- **Generated media reaches remote clients.** `image-generate` and `video-generate` returned only a saved file path on the server's disk, which a client on another machine cannot open. The image now returns as image content like `browser-screenshot`, and the video as an embedded resource (base64, `video/mp4`), each with the saved path as the text fallback.

## [4.17.6] - 2026-12-12

### Added

- **Web endpoint models.** Gateways route web search and fetch by model, and the providers usually differ, so the web endpoint config gains `web-search-model` and `web-fetch-model` (`forge-anything config set`, `--web-search-model`/`--web-fetch-model`, `FORGE_WEB_SEARCH_MODEL`/`FORGE_WEB_FETCH_MODEL`). When set, the request bodies carry the model field; search also sends `max_results`, fetch asks for `format: markdown`, and the fetch parser reads the wrapped `{content: {format, text}}` response shape.

### Fixed

- **`config` help lists the web settings.** It still named only the image and video settings after the web pair landed.

## [4.17.5] - 2026-12-12

### Added

- **Browser tools drive Firefox too.** The six browser tools previously only spoke CDP, so they only worked with the Chromium family. Firefox dropped CDP; its protocol is WebDriver BiDi. When no Chromium-family binary exists, `browser-open` now launches a Firefox-family browser (Firefox, Firefox ESR, LibreWolf, Waterfox) headless on an isolated temp profile, never your own, and drives it over one BiDi websocket. Same tools, same result shapes.
- **Optional OpenAI-compatible web endpoint.** `websearch` and `webfetch` can now call your own gateway: set `web-api-base` (and `web-api-key` when it needs one) with `forge-anything config set`, the `--web-api-base`/`--web-api-key` flags, or `FORGE_WEB_API_BASE`/`FORGE_WEB_API_KEY`, the same way image and video endpoints are configured. Search posts to `{base}/search`, fetch to `{base}/web/fetch`. Nothing is hardcoded; without a base the tools use the built-in engines and direct fetch, and an endpoint failure falls back to them.

### Fixed

- **Browser tools find Brave.** The browser lookup only knew Chrome and Chromium names, so a machine with only Brave reported no browser. It now also finds `brave-browser`, `brave`, `brave-origin`, and `brave-origin-nightly`.
- **`websearch` survives one engine being unreachable.** It previously depended on DuckDuckGo alone; where that network path is blocked, every search failed. It now tries DuckDuckGo, Brave, then Bing, first with parsed results wins, and names each failure when all three fail.

## [4.17.4] - 2026-12-12

### Changed

- **Tool permissions belong to your client now.** A public server no longer gates tools by default: every tool is allowed unless you write a restriction yourself in the policy file, where per-tool `allow`/`ask`/`deny` rules and the file default still work exactly as before, approval queue included. Your harness or chatbot app already owns the permission settings, and the bearer token already gates who can call; the server-side defaults only produced approval queues and tools that could not run.
- **Every tool is labelled for client permission settings.** `tools/list` now carries the standard MCP annotations (read-only, destructive, idempotent, open-world) for all 57 tools. Clients that categorize by annotation, such as the Gemini app, previously lumped every tool under write/delete and asked on every call; read-only tools now sort into their own category, so you can always-allow reads and keep asking on writes and destructive tools, set once in the app.

### Fixed

- **`websearch` and `webfetch` failures say why.** When the underlying request failed, the error came back empty because curl's own message was discarded. Failures now include that message, so an SSL or network problem on the server machine is visible instead of a blank error.
- **Role commands name Antigravity CLI.** The ceo, cfo, cmo, coo, and cto commands still told agents to run "Gemini CLI"; they now name Antigravity CLI (`agy`), the harness that actually ships.

## [4.17.3] - 2026-12-12

### Fixed

- **Chatbots are less likely to refuse `artcraft-call`.** The tool was described as a generic forwarder whose examples included `execute`, with a free-form arguments object and an attach mode that "drives the running app" — wording a cautious model reads as arbitrary command execution, and at least one refused to call it on policy grounds while `artcraft-open` went through. The description now leads with working in the user's own design documents (frames, text, shapes, colors), examples are `list_commands` and `type_text`, attach works in the running app window, and the model is told to call `list_commands` first. Same tool, same forwarding; only the framing changed.
- **OpenCode command files carry a `name` field.** The rendered `.opencode/commands/*.md` files had only a `description` in their frontmatter, which plugin scanners flag as invalid. The renderer now emits `name:` alongside the description, so regenerated commands are valid as shipped.

## [4.17.2] - 2026-12-11

### Fixed

- **The MCP server no longer runs loose in the home directory.** A server started from `$HOME` had no project scope, so every tool that defaults to the working directory (company import, glob, grep, execute, memory, plan, artcraft) worked directly in the home root — an ArtCraft export landed in home instead of the Forge workdir. The server now moves to `~/forge-anything` when no project scope is found, so the whole server works under that folder; a found project keeps its own directory, an explicit `--source` wins, and `artcraft-call` without an explicit root defaults to `~/forge-anything`. The systemd unit and macOS launchd service also start in `~/forge-anything`. A failure to resolve, create, or enter the workdir is reported loudly instead of silently ignored.

## [4.17.1] - 2026-12-10

### Fixed

- **`forge-anything upgrade` shows live download progress.** The upgrade printed nothing from the version check until the checksum line, so on a slow link the whole download looked hung. It now prints `downloading <file>...` with curl's live progress bar, and `checking for the latest release...` first.
- **Upgrade no longer warns about a restart that already worked.** The upgrade restarted each running service by feeding its full name into a function that builds names from the deploy name, so the tunnel entry tried `forge-anything-mcp-forge-anything-mcp-tunnel` and failed with "Unit not found" while the first entry had already restarted both services. The restart now uses each service's full name verbatim, so the spurious warning is gone.
- **The Hermes plugin step skips when no Hermes runs here.** The step only checked that the `hermes` CLI binary exists on PATH, so a leftover CLI with a dead install failed the step on a machine with no Hermes at all. It now checks that the `hermes-gateway` service is running (systemd user or system scope on Linux, launchd on macOS) and skips with `hermes-gateway service not running` when it is not.

## [4.17.0] - 2026-12-10

### Added

- **`forge-anything policy` manages the MCP security policy from the CLI.** `policy show` prints the stored default and per-tool overrides, `policy allow|ask|deny <tool>` sets one override, `policy remove <tool>` deletes one, and `policy default allow|ask|deny|clear` sets or clears the file default. It resolves the file the same way the server does (explicit `--policy`, then `FORGE_MCP_POLICY`, then `~/.config/forge-anything/policy.json`), writes atomically, and reminds you to restart the server since policy is read once at startup. Tool names are validated against the known MCP tools, and rules for tools the server does not know are kept verbatim across rewrites instead of silently dropped.
- **`forge-anything memory` and the `memory` MCP tool, Layer 1 of the memory system.** The bounded write path for curated memory: `memory add|patch|remove` with `--target memory|user`, project `MEMORY.md` capped at 8,000 characters, agent memory at 4,000, user `USER.md` at 2,000. Entries are single bullet lines, exact duplicates are rejected, every write is snapshotted and atomic, and a security scan blocks prompt-injection and exfiltration patterns and invisible Unicode. This is Layer 1 only: snapshot injection at session start, session search, and reflect ship in later layers.

### Changed

- **The MCP OAuth authorize page is in English.** The page body and hint, and the wrong-secret error, were Indonesian mixed into an otherwise English page; all three are now English, matching the README, docs, and CLI.

### Fixed

- **Claude Code `/plugins` no longer warns about the `agents` folder.** The plugin manifest listed the 54 agents under `.agents/agents/`, which made Claude Code load those paths and ignore the default root `agents/` folder with a warning. The manifest now lists `./agents/<slug>.md`, the same files OMP reads for plugin scope, so the warning is gone and both harnesses read one render. Verify on a fresh marketplace install: the Errors tab should be clear.

## [4.16.0] - 2026-12-10

### Added

- **`forge-anything mcp-key` manages the MCP bearer token without redeploying.** `mcp-key show` prints the current token for pasting into a client, `create` generates a token for a deploy that has none, `rotate` generates a new token and restarts the services so the new token is live at once and the old one stops working, and `delete` removes the token and stops the services so the old token actually stops working. Every subcommand updates both files that must agree (the deploy state and the env file the services read), writes them atomically, and verifies they agree afterwards; a failed write is reported as a mismatch with a re-run as the recovery, not a silent disagreement.

### Fixed

- **`upgrade --plugins` recovers an OpenCode install set up per the docs.** A plugin added only under the `"plugins"` key in `opencode.json` is never registered by OpenCode 2.4.5, so `plugin update` failed with "Plugin is not configured" while `plugin add` refused it as "already configured". The upgrade step now falls back to remove + add on "not configured" and reports the fallback. The docs now say to install through `opencode plugin add`, not by editing the `"plugins"` array by hand.

## [4.15.0] - 2026-12-09

### Added

- **`forge-anything upgrade` upgrades the binary and the harness plugins.** `upgrade` downloads the latest release, verifies its SHA256, and swaps the binary in place (staged and renamed on Unix; a detached PowerShell helper swaps it after the process exits on Windows, since a running `.exe` cannot be replaced). `--version <ver>` pins a version, `--check` reports whether an upgrade is available without installing anything, and `--plugins` also upgrades the installed harness plugins (Claude Code, Pi, OMP, Codex, Antigravity, OpenCode, Copilot CLI, Hermes; Cursor needs its UI, so it is reported as manual). Services that were running are restarted so they pick up the new binary.

### Fixed

- **Re-deploy restarts the services it installed.** `deploy` wrote the unit files and ran `enable --now`, which starts a stopped service but never restarts a running one, so a re-deploy left the old binary running and `/health` still reported the old version. Re-deploy now restarts the services it installed, and a new `forge-anything restart` command restarts them on demand. The live message is only printed after the services are running, and restart errors carry the underlying command output.
- **A clean service exit brings the services back.** Both systemd units used `Restart=on-failure`, which does not restart a service after a clean exit, so the tunnel stayed down for 13.5 hours after it exited cleanly while the MCP kept running. Both units now use `Restart=always` with `RestartSec=5`.
- **`image-generate` / `video-generate` no longer double the endpoint path.** A base set to the full endpoint URL got the path appended a second time and 404'd with an HTML body that never named the URL it called. The base now has the endpoint suffix stripped once, so a pasted full endpoint and a bare base reach the same URL, and a failure names the URL it called.

## [4.14.0] - 2026-12-08

### Breaking Changes

- **`forge-anything deploy` no longer accepts a Cloudflare API token.** The `--api-token` and `--account-id` flags and the `CLOUDFLARE_API_TOKEN` / `CLOUDFLARE_ACCOUNT_ID` environment variables are gone; deploy logs in only through the browser, the same flow as Notchfolk. Scripts that passed those flags now fail as unknown options — drop the flags and let the browser login run. The deploy-time `--image-*` / `--video-*` flags are gone too; set image and video keys once with `forge-anything config set` and deploy reads the saved config. Deploys made before this release keep working: their saved tunnel token is still honored on reuse.

### Added

- **Antigravity runs the 30 Forge commands as plugin skills.** Antigravity has no slash-command primitive, so the commands now render as skills invoked as `/<skill-name>`; the dead `.toml` renders are gone.

### Fixed

- **OpenCode shows the 54 Forge agents.** They were all `mode: subagent`, which OpenCode hides from the Agents list and the Tab cycle; they now render as `mode: all`, so they appear and can still be delegated to.
- **OpenCode shows the 30 Forge commands.** The plugin never registered them, so none were typable; it now registers all 30, with `$ARGUMENTS` substitution.
- **The OpenCode bootstrap reaches the model on OpenCode 2.4.5.** The inject step only understood the old message shape, so on the new shape it found no user message and returned silently without injecting anything; it now handles both shapes and warns once when it finds no user message.
- **The Hermes plugin registers commands on a fresh install.** It pointed at a commands file that moved, so every fresh Hermes install silently registered zero commands; the path is fixed, the 30 commands register, and `/agent` lists all 54 agents. The plugin also re-injects the bootstrap after a compaction, warns instead of silently skipping the MCP setup, and ships a starter list of 20 commands.
- **Deploy no longer tells users to pass image/video keys at deploy time.** The quick start now shows all six `config set` settings in phase 5, and phase 6 points back to them instead of showing deploy flags.

## [4.13.2] - 2026-12-07

### Fixed

- **The 4.13.1 binary reported version 4.13.0.** The release bumped `package.json` but not `crates/forge/Cargo.toml`, and an installed binary reports the crate version it was built with. This release ships the same changes as 4.13.1 with the crate version corrected, so `forge-anything --version` reports 4.13.2.

## [4.13.1] - 2026-12-07

### Added

- **A new MCP tool, `artcraft-list`.** It lists the 17 ArtCraft apps with installed or not installed, the CLI binary path when present, a count line, and a note about AppImage binaries. It probes only; it spawns nothing. The MCP server now has 56 tools.

### Fixed

- **The OpenCode plugin loads in OpenCode 2.x.** It was still the v1 format (a named export returning hooks), which 2.x does not run, and `package.json` had no entrypoint, so the install dropped the plugin file entirely. The plugin is now a default export of `{ id, setup }` with `main` and `exports` pointing at it, the bootstrap reads the skill from its post-4.10.0 path (`.agents/skills/`), and skills register one by one instead of by dead silo directories. The plugin also registers the `forge-anything` MCP server itself now, so every project gets it — before, the only declaration was the repo's own `opencode.json`, which applies only inside the repo directory. And the session context hook no longer crashes the chat: OpenCode 2.4.5 sends messages without `info`, and the unguarded read threw and aborted the request; the hook now guards every shape access and never throws.
- **The session-start hook reads the bootstrap from the right path.** It pointed at the pre-4.10.0 `skills/` directory, so every Claude, Codex, and Antigravity session got an "Error reading bootstrap skill" instead of the Forge introduction.
- **Antigravity connects the MCP server.** Its declaration lived in `.antigravity-plugin/mcp_config.json`, which Antigravity never reads; it now lives at the plugin root `mcp_config.json`, where working plugins keep theirs.
- **OMP lists the 54 Forge agents and loads the extension.** The marketplace catalog is native now, the agents ship as a rendered `agents/` directory the plugin scan finds, and `package.json` declares the Pi extension so OMP loads it (bootstrap plus `/agent`).
- **Pi registers the MCP server from its extension** and the stale 4.10.0 paths in it are fixed.
- **Codex installs from the right marketplace name.** The docs install command named the marketplace wrong; it is `forge-anything-marketplace` now.
- **Pi loads skills whose descriptions use YAML block scalars.** 25 skills write `description: >`, and the frontmatter parser registered the bare `>` marker; it now folds the block, and a new check in smoke-test CI fails on invalid frontmatter.
- **Installing over a running binary works.** `install.sh` copied onto the running binary and failed with "Text file busy"; it now stages the new binary inside the install prefix and renames it into place.
- **The playwright-pro plugin manifest is gone.** Its standalone `.claude-plugin/plugin.json` and `.mcp.json` are deleted; TestRail and BrowserStack are opt-in through `integrations/` instead.

## [4.13.0] - 2026-12-06

### Added

- **Set the image and video keys once: `forge-anything config`.** `config set`, `get`, `list`, and `unset` store the six image/video settings (API key, base URL, model for each) in `~/.config/forge-anything/config.env`, so `mcp` and `deploy` read them without flags or environment variables. Stored keys are never shown in full — `get` and `list` show only the last four characters — and the file is mode 0600; if the mode cannot be set, the save fails instead of storing a readable secret. A flag still beats an environment variable, which still beats the stored value.

### Changed

- **The quick start now installs the harness plugin before the chatbot.** The plugin install is its own phase, with the install command for each harness (Claude Code, OMP/Pi, Codex, Cursor, Antigravity, OpenCode, Copilot CLI, Hermes), and connecting a chatbot is the last phase. The chatbot doc covers browser chatbots only (Gemini app, Claude, ChatGPT) over the deployed public URL; the terminal coding agents are harnesses and live in the integration doc. Gemini CLI is no longer named as a current tool — Antigravity is the harness.

### Fixed

- **The scaffold output is quieter.** It no longer prints the embedded-source line; only the scaffolded line remains.
- **The quick start no longer shows a manual server-start block in phase 4.** The phase 4 check is fully covered by `verify --http`, and phase 6 uses the phase 5 public URL, not a local server.
- **The key examples in the quick start now show the CLI flag form** (`--image-api-key` / `--video-api-key`, on `mcp` and on `deploy`), not manual exports.

## [4.12.0] - 2026-12-06

### Added

- **One command verifies the whole quick start: `forge-anything verify`.** It runs the old phase 3 flow end to end in a fresh temp dir that is removed on pass and fail: version, scaffold (43 files), the three `.agents/*/.gitkeep` files, MCP `list_skills` over stdio, and a minimal Lean Dev Shop company package imported and read back. Seven checks, one PASS/FAIL line each, exit 0 on all-pass. `verify --http` covers the HTTP path the same way: health, tools/list (55 tools), company import and read over HTTP on a temp port. QUICK_START phases 3 and 4 are now one command each, and the long `curl -d` JSON blobs are gone.
- **Deploy lifecycle commands: `forge-anything start`, `stop`, and `status`.** They manage what `deploy` installed, by name (default `forge-anything-mcp`), and say plainly when nothing is deployed instead of deploying silently. The service backend is native per OS: systemd user services on Linux, LaunchAgents on macOS, Task Scheduler tasks at logon on Windows.
- **A Windows installer: `install.ps1`.** `irm https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.ps1 | iex` installs the prebuilt binary with the same contract as `install.sh`: latest or a pinned version, SHA256 verified against SHA256SUMS, version checked after install. It never touches PATH; it prints the exact command to add the install folder.
- **A CLI reference: `docs/CLI.md`.** Every subcommand with its flags and defaults, verified against the binary's `--help` output.

### Changed

- **Deploy on macOS and Windows now installs native services instead of running in the foreground.** The MCP server and the tunnel become a LaunchAgent on macOS and a scheduled task at logon on Windows, so they keep running after the terminal closes and across reboots, like the systemd user services on Linux. Pass `--no-service` to keep the old foreground behavior.

### Fixed

- **The landing page install section now shows the Windows one-liner** next to the curl one, and the stale `forge` name there is corrected to `forge-anything`.

## [4.11.0] - 2026-12-05
### Added
- **The MCP server grows from 35 to 55 tools.** Seven batches, all built-in, no external apps or services: memory tools (`memory-search`, `memory-retain` — the project `MEMORY.md`, agent memories, and department docs searched as one corpus; append-only retain), browser automation (`browser-open`, `browser-click`, `browser-type`, `browser-read`, `browser-screenshot`, `browser-close` — the server launches its own headless Chrome), a security model (per-tool allow/ask/deny, an approval queue, undo snapshots for writes, rate limits, and secret redaction in results), background jobs (`start-job`, `get-job-output`, `list-jobs`, `stop-job`), binary inspection (`binary-overview`, `list-strings`, `analyze-javascript-application` — pure Rust, no decompiler), file-based issues (one `issue` tool: create, list, get, update, status, comment; Markdown in `.agents/issues/`), skills search (`skills-search` across the repo, user, and bundle layers), and the ArtCraft bridge (`artcraft-open`, `artcraft-call` — check-and-launch for the 17 Crafting Apps, then forward calls to each app's own local MCP server over stdio, headless or attached to the running app).
- **Five new skills, nine deepened — the library is now 181 skills.** The curation gaps are closed: five missing skills added and nine thin ones deepened across the departments, all following the Forge value (evidence-based, output as changes, report by work).
### Changed
- **Rust is pinned to 1.85.** A `rust-toolchain.toml` at the repo root pins the toolchain CI already used, so a local `cargo fmt` or `cargo clippy` can no longer drift from what CI enforces.

## [4.10.0] - 2026-12-02
### Changed
- **Skills, agents, and commands now live in `.agents/`, not `docs/`.** Galih's call, hours after 4.9.0 moved them into `docs/`: a project has no business carrying agents, skills, and commands, and `skills.json` has no business in a project at all. The repo now carries `.agents/skills/` (176), `.agents/agents/` (54 folders, each SOUL.md + MEMORY.md + README.md + the Antigravity `agent.md`, plus the 54 flat renders for Claude Code), and `.agents/commands/` (30 `.md` + `.toml` renders + `rendered.json`); `docs/` keeps only real docs. The MCP reads them in three layers — the project it runs inside first, then the user scope (`~/.agents`), then the copy built into the binary — merging by name with first-wins dedup, so a project's own skill overrides the library and the library is still served when there is no project. The scaffold ships none of it: a fresh project is 43 files (docs structure, departments, the empty `.agents/` layout with three `.gitkeep` files), no `skills.json`, no curated copies. The sync scripts, the plugin manifests (Claude/Codex/Cursor/Hermes), the tests, and the CI layout assertions all follow the new paths; the curated-lists code is deleted. Breaking for anything that read the 4.9.0 `docs/skills|agents|commands` paths or a project `skills.json`.

## [4.9.0] - 2026-12-02
### Changed
- **Skills, agents, and commands moved from the project root into `docs/`.** Galih's call: no project keeps that content at the root, and `docs/` is where the content already lives (the departments were there all along). The repo and the scaffold now carry `docs/skills/` (176, 37 curated), `docs/agents/` (54 folders + 54 flat renders), and `docs/commands/` (30 `.md`); the MCP source markers, the scaffold copy, the embedded bundle, the Claude/Codex/Cursor plugin manifests (`skills` and `commands` paths), the Hermes plugin's directory lookup, the sync scripts, the tests, and the CI layout assertions all follow the new paths. The scaffold still ships 246 files.
- **The MCP session-info tool is renamed from `opencode` to `forge`.** The name was inherited from the ported OpenCode tool set; the server's own info tool now carries Forge's name. Breaking for anything that called the tool as `opencode`. The other 23 OpenCode tools keep their names.

## [4.8.2] - 2026-12-02
### Fixed
- **4.8.1 shipped 162 phantom subagents.** Removing the manifest `agents` key let Claude's recursive scan of `agents/` register every agent folder's SOUL.md, README.md and MEMORY.md as subagents (`forge-anything:<slug>:SOUL` etc.) — `claude plugin validate` showed 216 agents instead of 54. The manifest now lists the 54 renders explicitly again, this time at `./agents/<slug>.md`, and the explicit list replaces the scan: validate shows exactly 54 agents, 0 phantoms. The list also covers the folder's files, so the `/plugins` ignored-folder warning stays gone (proven in a clean-config install canary: plugin enabled, no agents note). `scripts/sync-agents.py` owns the list and fails `--check` on drift.

## [4.8.1] - 2026-12-02
### Fixed
- **The Claude `/plugins` agents warning is gone.** The manifest used to list all 54 agents explicitly under an `agents` key pointing at `.claude/agents/*.md`, and Claude warned that the default `agents/` folder was ignored. The renders now live in the plugin root's `agents/` folder as flat `<slug>.md` files with frontmatter, which is Claude's default scan location, so the manifest sets no `agents` key and the warning is gone. Proven in a canary: a clean-config plugin install from the new layout shows no agents note in `plugin list`, the plugin is enabled, and the MCP connects. The folder still holds the 54 agent subfolders beside the 54 flat renders; the scaffold copies only the folders, so projects are unchanged. The old `.claude/agents/` renders are deleted. **Superseded the same day by 4.8.2:** removing the key let Claude's recursive scan register the 162 SOUL/README/MEMORY files as phantom subagents, so the key is back, now pointing at the renders themselves.

## [4.8.0] - 2026-12-02
### Fixed
- **The scaffold's harness claims are now verified, not repeated.** Galih asked which harness reads which project folder, and the check against the harnesses' own docs found three wrong claims: Codex does not read the root `skills/` folder (it reads `.agents/skills/`), Antigravity has no verified project command path (the Gemini CLI lineage reads `.gemini/commands/*.toml`; Antigravity's own command format is TBD), and Antigravity workspace agents are directories (`.agents/agents/<slug>/agent.md`), not flat `.md` files. `docs/INTEGRATION.md`, `docs/commands.md`, the generated README, and the scaffold's help text now state the verified per-harness discovery paths: skills from `.agents/skills/` (Codex, Cursor, OpenCode, OMP, Copilot, Antigravity) and `.claude/skills/` (Claude Code); `agents/` is read by Hermes' `/agent` command, every other harness reads its own rendered copy. The scaffold no longer ships `commands/*.toml` (no verified reader), and `.agents/agents/` is now one directory per agent with `agent.md` inside. The 4.7.0 changelog entry's Codex parenthetical is corrected the same way.
- **The root `plugin.json` is gone, and the Codex SessionStart hook fires on real installs.** The root Agent Plugins manifest made Codex resolve the plugin as AgentPlugin format, and Codex skips hook loading for that format (proven from the Codex source), so the hook never fired on real installs while a copy without the manifest showed SessionStart Installed 1. The decision: the hook is real, present value for every Codex session, while the portable manifest served only generic registries — every harness has its own native manifest, and a Claude canary proved the plugin installs and connects its MCP with no root manifest at all. The plugin now resolves as Legacy format. `scripts/sync-plugin-version.py` and `scripts/smoke.sh` no longer reference the root manifest.
- **The image/video base URL (and key and model) are now settable from the CLI.** Galih's point: the config existed only as environment variables, and a base URL should be settable on the command line like any OpenAI-compatible client. `forge-anything mcp` and `forge-anything deploy` now take `--image-api-key` / `--image-api-base` / `--image-model` and `--video-api-key` / `--video-api-base` / `--video-model` (both `--flag value` and `--flag=value`); a flag beats the matching `FORGE_*` variable, and without either the tools fall back to the documented defaults (`https://api.openai.com/v1`, `dall-e-3`, `sora-2`). `deploy` writes flag values into the deploy env file the same way it already did for shell variables. A harness plugin's server still gets its config from environment variables — a plugin launches `forge-anything mcp` with no arguments, so it cannot pass flags. Covered by three new end-to-end tests against the fake endpoint (image flags, video flags, flag-beats-env) and a deploy unit test; `docs/MCP.md` now leads with the flags.
- **The CI e2e jobs now assert the separated scaffold.** The separation commit changed what the scaffold ships but left the workflow checking the old layout (`commands/*.toml`, `commands/rendered.json`, per-harness command/agent copies, project MCP configs, the Codex hook), so main went red on `scaffold-e2e` and `forge-anything-e2e` while the unit jobs stayed green. Both jobs now assert the project-only layout (37 skills, 24 agents, 30 `commands/*.md`, 246 files) and assert the harness artefacts are absent. Verified locally against fresh scaffolds from the release binaries before pushing.
- **The scaffold is the project, nothing harness-specific.** Galih's point: the harness integration is the harness's own plugin, so it does not belong in a scaffolded project. The scaffold no longer ships any per-harness copies, configs, or hooks: no `.claude/`, `.cursor/`, `.opencode/`, `.codex/`, `.agents/`, `.omp/`, `.pi/`, or `.github/` directories, no `mcp.json` / `.mcp.json`, no `commands/rendered.json`, no Codex SessionStart hook. What remains is the project itself: root `skills/` (37 curated), `agents/` (24 curated), `commands/` (30 `.md`), `docs/`, `AGENTS.md`, `WORKFLOW.md`, `README.md`, `skills.json`, `.gitignore`. The separation works because the MCP server is already project-aware: it resolves its source by walking up from its working directory, and a scaffolded project carries the source markers, so a server run inside a project serves the project's own 37 skills and its commands (verified live, and now covered by the `mcp_server_reads_the_project_it_runs_inside` test in `crates/forge/tests/mcp.rs`; the bundle is only the fallback). The per-harness renders still live in the repo (`scripts/sync-commands.py`, `scripts/sync-agents.py`) as the plugins' source material. The Codex SessionStart bootstrap now has no home in the scaffold; wiring it into the Codex plugin instead is an open item in `docs/open-items.md`.
- **Image/video keys and base URLs are now documented, and `deploy` carries them to the server.** Galih's point: the config existed in code (`FORGE_IMAGE_API_KEY` / `FORGE_VIDEO_API_KEY`, optional `_BASE` / `_MODEL`) but no doc said where to set it, and a deployed server could never see it (a systemd service does not inherit the deploy shell). `docs/MCP.md` now has an "Image and video" section naming all six variables, their defaults (`https://api.openai.com/v1`, `dall-e-3`, `sora-2`), the exact endpoints (`{base}/images/generations`, `{base}/videos`, `{base}/videos/{job}/content`), and where to set them per run mode; `docs/DEPLOY.md` and `docs/QUICK_START.md` point at it. `forge-anything deploy` now copies any of the six variables set in the deploy shell into the deploy env file (mode 0600), so the deployed service can use both tools; `deploy --dry-run` reports which ones it found (names only). The tool descriptions in `tools/list` name the base/model variables too. Covered by two new end-to-end tests against a fake OpenAI-compatible endpoint on loopback (`mcp_image_generate_uses_configured_base_url`, `mcp_video_generate_uses_configured_base_url`) and a deploy unit test for the env-file pass-through.
- **The Codex SessionStart hook now lives in the plugin.** Galih's point: an unfinished item does not get left standing. `.codex-plugin/plugin.json` now points at `hooks/hooks-codex.json`, which runs `bash "${PLUGIN_ROOT}/hooks/session-start" codex` (the command runs with the session cwd, so the script is addressed through the `PLUGIN_ROOT` env var Codex sets for plugin hook commands; the script reads the bootstrap from the plugin root itself). The manifest entry also matters for what it prevents: without any `hooks` entry Codex auto-discovers `hooks/hooks.json` at the plugin root, which is the Claude Code hook (it runs the Windows `run-hook.cmd`), so the entry is what keeps the two apart — the empty `"hooks": {}` the manifest carried before suppressed the hook entirely. The project hook `.codex/hooks.json` stays as this repo's own. The hook script's `codex` output is verified to emit the Codex SessionStart contract (verified by running it with `PLUGIN_ROOT` set to the repo root), and the hook is proven to fire live: a plugin installed from a copy with the same manifest and hooks file but no root `plugin.json` shows SessionStart Installed 1 in `/hooks`, and the bootstrap was in context at startup (the model quoted `## Forge Anything operating protocols` without calling any tool). The root `plugin.json` is dropped in this release, so the real plugin now resolves as Legacy and the hook fires on real installs (proven by a post-drop canary: clean reinstall from committed main shows SessionStart Installed 1 in `/hooks`).

## [4.7.0] - 2026-12-02
### Fixed
- **The scaffold now seeds only what harnesses actually read.** A scaffolded project had three gaps Galih found by reading the output: Claude Code got no slash commands (root `commands/*.md` is not a Claude discovery path), skills lived only at root `skills/` (no harness reads the root folder directly; Codex reads `.agents/skills/`, Claude Code reads `.claude/skills/`), and `docs/` shipped three empty folders plus Forge Anything's own brand guide. Now `commands/*.md` is also copied to `.claude/commands/`, the 37 curated skills are also seeded in `.agents/skills/` (the shared Agent Skills location) and `.claude/skills/` (Claude Code's project skills), `docs/specs`, `docs/plans`, and `docs/templates` are no longer created empty, and `docs/design/DESIGN.md` is the generic Design Guide Template (reference, palette, type, layout, quality gate, anti-slop rules) instead of Forge's own banner-and-logo guide. The generated README no longer says the MCP configs call bare `forge` (the binary is `forge-anything` since 4.0.0). Root `skills/` stays canonical. New scaffold: 773 files (was 537), zero empty dirs. Tests: the scaffold e2e test now asserts the `.claude/commands` copies, the skills in all three places, the absent empty folders, and that the seeded DESIGN.md is the generic template.
- **The scaffold no longer seeds the repo's own AGENTS.md and WORKFLOW.md.** Both described Forge Anything itself (its 176 skills, its `crates/forge`, its roadmap, agents and skills the scaffold does not ship), so a new project got an operating manual for a repo it does not have. The scaffold now seeds the generic AGENTS.md Template (operator, what lives in the project, the eight operating protocols) and WORKFLOW.md Template (goal, plan, build, verify, ship, with the verification ladder and approval gates), both from `docs/templates/`. The e2e test asserts the seeded files contain no Forge Anything reference.
- **QUICK_START Phase 2 creates the project dir.** It told the operator to `cd ~/projects/my-startup` without creating it, so the `cd` failed and the scaffold ran in `$HOME` and refused (target not empty). Phase 2 now runs `mkdir -p` first. The `no checkout found` line the scaffold prints when it uses the source built into the binary now reads `using the source built into the binary (no checkout needed; ...)` instead of sounding like an error.

## [4.6.0] - 2026-12-02
### Added
- **MCP company list/read tools.** `forge-anything mcp` now carries `list_companies` and `read_company` tools (35 tools: the Forge 7), so an agent connected over MCP lists the companies imported in a project and reads one back, instead of the import being a validated copy no tool could see. They share the CLI's `company list` / `company read` code (`crates/forge/src/company.rs`), so the output is identical: one line per company (name, slug, description, manifest counts) for the list; the full COMPANY.md body plus one line per manifest for the read. Arguments: `list_companies` takes only `dir` (optional); `read_company` takes `slug` (required) and `dir` (optional). The tools need no source checkout. No tool activates a company's agents or skills; the package stays self-contained under `company/<slug>/`. Tests first: 6 new unit tests and 4 new CLI tests for the list/read paths, plus a new end-to-end MCP test driving the real binary through import, list, read, an unknown slug (tool error), and an empty project; the QUICK_START Phase 3 steps were verified end to end against the local binary.
### Fixed
- **The imported company is now readable.** The 4.5.0 docs said nothing in Forge reads an imported company; that was true of the code, and it was a gap, not a design: the import copied the package and no tool listed or read it back. `list_companies` and `read_company` close it. `docs/company-import.md` and the `company.rs` module docs now say the package is read back with list/read, and that no tool activates its agents or skills.
### Docs
- **QUICK_START Phase 3 gains list/read steps.** Step 7 lists and reads the imported company both ways (CLI and MCP); the deploy dry-run is now step 8. Every "33 tools" / "Forge 5" reference now says 35 / Forge 7; `docs/open-items.md` closes the readable-import item.

## [4.5.0] - 2026-12-02
### Added
- **MCP company import tool.** `forge-anything mcp` now carries a `company_import` tool (33 tools: the Forge 5), so an agent connected over MCP imports an agent-company package itself instead of a human typing the command. It shares the CLI's import code (`crates/forge/src/company.rs`), so the validation, the copy, and the summary line are identical to `forge-anything company import`: the package must have `COMPANY.md` with schema `agentcompanies/v1` and a URL-safe slug, it lands self-contained under `company/<slug>/`, and a re-import without `force` fails with the same "already imported" error. Arguments: `from` (required), `dir` (optional, default the server's working directory), `force` (optional). The tool needs no source checkout. Tests first: a new end-to-end MCP test drives the real binary through import, re-import without force (tool error), re-import with force, and a missing `from` argument; the CLI tests still cover the shared code. The QUICK_START Phase 3 steps were verified end to end against the local binary.
### Docs
- **QUICK_START gains a local verification phase.** Phase 3 is a complete step-by-step to test everything locally: version, scaffold, `tools/list` count (33), company import via the CLI and via the `company_import` MCP tool, and `deploy --dry-run`. `docs/company-import.md` documents the MCP call; every "32 tools" / "Forge 4" reference now says 33 / Forge 5; `docs/open-items.md` closes Q14 (answered in practice by waves 1-5) and the MCP company import tool.

## [4.4.0] - 2026-12-01
### Changed
- **`forge-anything deploy` is now fully automatic: one command, no keys typed.** The operator only gives the domain (`forge-anything deploy --domain mcp.example.com`); the command logs in to Cloudflare once (`cloudflared tunnel login` opens the browser, the certificate is saved), finds the named tunnel or creates it, points the hostname at it (automatic DNS via `cloudflared tunnel route dns`, with a one-time login refresh when the saved login goes stale), generates the bearer token, and installs and starts two systemd user services (the MCP server and the tunnel), so the MCP keeps running after the terminal closes and across reboots. It then verifies the public URL answers, retrying briefly for DNS. This follows the `notchfolk-mcp-tunnel setup` pattern that already runs on the operator's machine. `--no-service` runs both in the foreground instead; `--service` forces the services. The API path (`--api-token` / `--account-id`, or their `CLOUDFLARE_*` variables) stays for scripts and machines that already have a token, and `--dry-run` shows either plan. Tests first: 7 new unit tests (tunnel-list and create-output parsing, unit names and contents, env file, credential resolution, service flags) plus a CLI dry-run test for both plans and an end-to-end run of the whole service path against a fake `cloudflared` and `systemctl`, with the generated units passing `systemd-analyze verify`; the live `cloudflared` interaction and a real Cloudflare account deploy are still unproven from here.
- **`forge-anything mcp --http` generates its own token when none is given.** No `--auth-token`, no `FORGE_MCP_TOKEN`, no saved file: the CLI generates a bearer token, saves it to `~/.config/forge-anything/mcp-token` (mode 0600), prints it once, and reuses it on later runs. The operator never makes a token by hand (no `openssl` step anywhere in the docs now). Tests first: unit tests for the token-file round-trip and replacement of a bad file, and an end-to-end test that starts the real binary twice with a temp HOME and proves the token is generated once and reused.
### Docs
- **Deploy and chatbot guides rewritten for the automatic flow.** `docs/DEPLOY.md` (login once, services, manage/stop, the API path as an alternative) and `docs/CHATBOT.md` (no credential export, no `openssl`, services keep the MCP up) match the new behavior; `docs/MCP.md` documents the token-file fallback.

## [4.3.0] - 2026-12-01
### Added
- **MCP OAuth shim for browser-based clients.** `forge-anything mcp --http` now carries a minimal OAuth 2.1 shim (Authorization Code + PKCE, dynamic client registration), so Gemini web, Claude web, and ChatGPT can connect to the deployed MCP: discovery metadata (`/.well-known/oauth-authorization-server`, `/.well-known/oauth-protected-resource`, plus the `/mcp`-suffixed spellings and `/.well-known/openid-configuration`), `POST /register` (a fresh client id per registration, 201), an authorize screen at `GET/POST /authorize` gated by the bearer token as the secret (or `FORGE_OAUTH_SECRET`), and `POST /token` (authorization-code and refresh-token grants). The 401 on `/mcp` carries a `WWW-Authenticate` header pointing at the protected-resource metadata (RFC 9728), and the server answers CORS preflights. Every code exchange returns the bearer token itself; codes are single-use, 5 minutes, in memory. The behavior is ported from the operator's own VPS MCP shim, which Gemini already connects through. The OAuth layer is for client compatibility, not multi-user auth: the bearer token is still the credential, and the authorize screen is the only gate. `forge-anything mcp --http` also accepts `X-Api-Key` as an alternative to the bearer header, and `--public-url <url>` for the base URL the metadata advertises (`deploy` passes it). Tests first: 13 unit tests for the OAuth module (metadata, registration, authorize approve/reject, the full code exchange, single-use, expiry, refresh), 5 router tests (API key, CORS, metadata, public URL, the whole flow through the router), and an end-to-end test driving the real binary with curl through the full browser-client flow; live-verified the same way.
### Docs
- **Browser clients in the deploy guide.** `docs/DEPLOY.md` gains a section on connecting Gemini web, Claude web, and ChatGPT through OAuth, and `docs/MCP.md` documents the OAuth endpoints. `docs/open-items.md` closes the OAuth item.

## [4.2.0] - 2026-12-01
### Added
- **MCP HTTP transport.** `forge-anything mcp --http` serves the same JSON-RPC 2.0 the stdio transport speaks, at `POST /mcp` (plus `GET /health` without a token), on `127.0.0.1:8931` by default (`--host` and `--port` to change it). HTTP mode always needs a bearer token (`--auth-token` or `FORGE_MCP_TOKEN`) and refuses to start without one: the tools can read and write files and run shell commands, so an unauthenticated endpoint would hand the machine to anyone who reaches it. Std-only, no new dependencies. Tests first: 8 unit tests for the transport (auth accept/reject, health, dispatch, parse error, notification, 404) and 2 end-to-end tests driving the real binary with curl; live-verified (initialize, `tools/list` returns all 32, `tools/call` works; 401 without and with a wrong token).
- **`forge-anything deploy`: the MCP server on the internet.** One command, for any user, with their own Cloudflare account: it creates a Cloudflare Tunnel over the API, sets the hostname's DNS `CNAME` to the tunnel, generates a bearer token, saves state to `~/.config/forge-anything/deploy-<name>.json` (mode 0600), and runs `forge-anything mcp --http` and `cloudflared tunnel run` side by side until one stops. `--dry-run` prints every step (API calls as curl commands with the token redacted, the cloudflared config, the two child commands) without creating anything. Nothing is tied to the maintainer or any one account, domain, or token. Tests first: 8 unit tests (token generation, state round-trip, zone walk-up, name sanitizing, config, arg parsing) and a CLI test for help plus dry-run; dry-run live-verified.
### Docs
- **Deploy guide.** New `docs/DEPLOY.md`: what you need (cloudflared, a Cloudflare API token with Cloudflare Tunnel: Edit and Zone: DNS: Edit, an account ID), the dry-run preview, the deploy run, connecting a client, re-running, rotating the token, serving over HTTP without the tunnel, and troubleshooting. `docs/MCP.md` gains an HTTP section, the README points at the deploy guide, and `docs/open-items.md` closes the HTTP transport and CLI deploy items.

## [4.1.0] - 2026-11-30
### Changed
- **The MCP server and the scaffold no longer need a Forge Anything checkout.** The binary now carries the skills, agents, commands, harness renders, MCP configs, hooks, and top-level docs inside it (built by a build script from the checkout at compile time), and extracts that copy once to a hash-keyed cache dir when no checkout is found. `forge-anything mcp` and `forge-anything scaffold` work from any working directory: the plugin's `list_skills` and `read_skill` no longer fail in a user's own project. A real checkout still wins when one is found (`--source`, `FORGE_SOURCE`, working directory, next to the binary), so hacking on Forge itself is unchanged. The `plan` tool writes to the working directory's `docs/plans/` when the server runs on the built-in copy, so plans land in the operator's project instead of the cache. The binary grows from ~1 MB to ~6.5 MB. Tests first: a new MCP test and a new CLI test copy the binary outside the checkout and run it from an empty dir with no `FORGE_SOURCE`, asserting `list_skills` returns all 176 skills, `read_skill` returns the full skill text, and the scaffold reports 37 skills, 24 agents, 30 commands.
### Docs
- **Cloning is now optional.** The README, Quick Start, MCP reference, and Integration docs said scaffold and MCP need a checkout; they now say the binary carries the source and a checkout is only needed to hack on Forge itself or serve a different set of skills. The MCP reference also corrects the resolution order (explicit `--source`, `FORGE_SOURCE`, working directory, next to the binary, then the built-in copy) and drops the `cwd` requirement from the raw client config.

## [4.0.1] - 2026-11-30
### Fixed
- **Missing-source errors now tell the user to clone the repo.** `forge-anything scaffold` and `forge-anything mcp` both need a Forge Anything checkout, but every error only said how to point at one, never how to get one. All four messages (the shared resolve error, its `--source` and `FORGE_SOURCE` branches, and the MCP per-call error) now print `git clone https://github.com/galyarderlabs/forge-anything.git`. Tests first: the MCP no-source test asserts the clone command in the tool error and the startup warning, and a new CLI test asserts it in the scaffold error.
### Docs
- **The clone step is in the README and Quick Start.** The README had no `git clone` command even though cloning is required for scaffold and MCP. The clone command is now in the README Install section, in Quick Start Phase 2 (`scaffold --source ~/forge-anything`), and in docs/MCP.md, which also now documents all 32 MCP tools with step-by-step install and run instructions. The documented flow was verified end to end with the binary outside any checkout.

## [4.0.0] - 2026-11-29
### Changed
- **The CLI binary is renamed from `forge` to `forge-anything`.** The name `forge` collides with other tools that install the same command: Foundry's `forge` (Solidity testing) and ForgeCode's `forge` (the `forgecode` npm package). On a machine where the install directory was not on PATH, the shell fell back to offering the unrelated `forgecode` package. The project is Forge Anything, so the command is now `forge-anything`: `forge-anything scaffold`, `forge-anything mcp`, `forge-anything smoke`, `forge-anything --version`. The MCP server is declared as `forge-anything` in every harness config and plugin manifest, and the release archives are renamed to `forge-anything-<target>.tar.gz` / `.zip`. All gates green after the rename (47 forge-anything tests, 5 scaffold tests, skill-structure 419/0, smoke passed, sync checks pass).
### Migration
- Reinstall with the same curl command (latest is now 4.0.0) and make sure `~/.local/bin` is on PATH. The old `forge` command no longer exists: update any scripts, aliases, and harness configs that call it, and remove an old `~/.local/bin/forge` binary if one is present. MCP configs generated by `forge-anything scaffold` already call `forge-anything`.

## [3.1.1] - 2026-11-29
### Fixed
- **`forge --version` reported the wrong version on machines with an old checkout around.** The version lookup walked up from the working directory and `FORGE_SOURCE` and read whatever `package.json` it found there, so a released 3.1.0 binary reported v0.4.37 on the maintainer's laptop. An installed binary now reports the version it was built with; only a development binary running from inside a checkout reads that checkout's `package.json`. Regression test added: `--version` run from a directory holding a stale 9.9.9 `package.json` with `FORGE_SOURCE` pointed at it still reports the checkout version.

## [3.1.0] - 2026-11-29
### Added
- **MCP: 32 tools.** The Forge 4 (`list_skills`, `read_skill`, `read_command`, `scaffold`) plus the OpenCode set of 24 (file, shell, web, workflow tools) plus `lsp`, `plan`, `execute`, and `task-status`. Std-only, local-only, no new dependencies. The server opens no socket; web tools run through the local shell and curl on the operator's own network. Live-verified: `tools/list` returns all 32, `webfetch` works against the real network, the `websearch` parser is unit-tested (it returns a clean error when the endpoint blocks the network).
- **`/coo` command.** The combined CFO/COO persona is split: `/cfo` is now CFO-only and `/coo` is the new COO command. 30 commands on every harness.
- **Curated scaffold lists: 37 skills, 24 agents.** Five skills added (design-tools, workflow-automation, sql-queries, cs-lifecycle, hr-generalist); eight agents added (forge-coo, ui-ux-designer, automation, cs-manager, people-ops, data-engineer, trading-quant, personal-assistant) and super-architect removed from the curated set. The full repo still holds 176 skills and 54 agents.
- **Worked end-to-end example (issue #205).** One Engineering mission from Ideas through Goal, Ship, Earn, and Give back, in `docs/end-to-end-example.md`, linked from the roadmap and how-it-works.
- **Plain landing page.** `landing/index.html`: what Forge Anything is and the three install paths, linked from the README.
- **Skill quality review wired into CI.** `scripts/review-new-skills.sh` runs `--all` in the smoke-test workflow: the repo structure test, a Forge Mark check per skill, and Tessl scoring only when Tessl is installed.
### Changed
- **Scaffold counts: 32/17/29 become 37/24/30.** All count assertions updated in the scaffold tests, the CLI tests, the Rust workflow, and the onboard smoke script.
- **PRD open questions decided and recorded.** The audit-grade smoke test stays the required CI gate; bot PRs get no auto-merge and need human review; the #205 example stays in Engineering for one full cycle; the MCP stays local-only with no port and no auth server.
- **The Forge Mark heading is on 176/176 skills.** The 9 wave-1 skills carried the value under a different heading; the heading is now uniform.
- **Roster fixes from the soul-fidelity pass.** The money agent's Goal 3 no longer holds personal finance rules; security-guardian is narrowed to defensive audit plus re-verification; release-manager gains `finishing-a-development-branch`.
### Fixed
- **Banned-term cleanup.** Obsidian 32 files to 9 (only Obsidian-specific skills and the obsidian-architect agent remain); Linear 40 files to 27 (only the ordinary word remains); sequentialthinking and context7 to 0.
- **Registry URLs.** Five dead links replaced and verified: rag-architect (correct path), community-management (replaced by community-marketing), n8n-conventions (replaced by n8n-skills), Locke and Latham Stanford PDF (replaced by the DOI), fitness-nutrition (verified live). The rekap reconciles: 121 value rows, 114 plus 7 restores.
- **`scripts/review-new-skills.sh` repaired.** The old version required Tessl (not installed, so every skill scored 0) and called dead `engineering/` auditor paths, so it could never pass. It now runs only checks that exist.
- **Dec 6 canary-retry cron deleted.** The Codex hook is already fire-proven and the cron's method (`codex exec`) cannot fire hooks, so it would have reported a false failure.
### Migration
- Install the CLI from this release (the first release that ships prebuilt binaries) or build from source: `cargo install --path crates/forge`.
- Skills: `npx skills add galyarderlabs/forge-anything`.
- MCP: install the harness plugin; it declares the `forge` server, so bare `forge` must be on PATH.
- `/cfo` is now CFO-only; use `/coo` for operations and the compliance gate.

## [3.0.2] - 2026-11-23
### Breaking Changes
- **MCP `read_agent` tool removed.** Agents are not exposed as an MCP tool; they reach the MCP through the scaffold output and the harness agent renders.
- **`/graph`, `/incident`, and `/experiment` deleted.** There are no workflow modes; the flow is Ideas to Give Back.
- **`integrations/` deleted.** No manual integrations; everything installs through the harness plugins.
- **Old JavaScript CLI and shell scaffold deleted.** `bin/forge.js` and `scripts/scaffold-company.sh` are gone; the Rust CLI replaces them.
- **All 18 skill bundles deleted.** Skills ship as individual directories only.
- **Gemini CLI removed as a harness.** It is not a supported install target.
- **npm dropped as a CLI distribution channel.** npm is skills-only; the CLI ships via the curl `install.sh` and GitHub Releases.
### Added
- **`forge mcp`: stdio MCP server, 4 tools.** `list_skills`, `read_skill`, `read_command`, `scaffold`. Local only, no network.
- **curl `install.sh` and the GitHub release workflow.** Builds the `forge` binary for Linux, macOS, and Windows with SHA256SUMS.
- **`forge company import`.** Validates a company package and copies it self-contained into `company/<slug>/`.
- **Portable plugin manifests and native manifests for all 7 harnesses plus Hermes.** Claude Code, OMP/Pi, Codex, Cursor, Antigravity, OpenCode, Copilot CLI, Hermes.
- **Hermes hook.** The plugin registers all skills and injects the `using-forge-anything` bootstrap on the first turn via `pre_llm_call`.
- **71 new Forge-native skills in waves 1-4** (17 + 21 + 23 + 10), plus 41 department drafts applied, and **7 new departments** (10 to 17).
- **54 agent folders**, each `SOUL.md` + `MEMORY.md` + `README.md`, with Composition blocks and a soul-fidelity pass against the skill sources.
- **29 commands on every harness natively**, including the 5 first commands (`/research`, `/trade`, `/analyze-video`, `/design`, `/automate`) and `/log` for decision logging.
- **Subagent-spawn primitives.** Pi `/agent`, Hermes `/agent`, Codex `.codex/hooks.json`, `.omp/agents/` project files.
- **SessionStart hooks.** Codex (fire-proven 29 Nov 2026), Copilot CLI, Antigravity, and the OpenCode bootstrap transform.
- **`/ship` command.** End-to-end release via release-manager and `release.sh`.
- **`docs/how-it-works.md` and `docs/commands.md`.** ORG_CHART, Department Map, and Agent-to-Skill Mapping regenerated from the live repo.
- **Essential Skill Registry v13-v20** as the curation standard (v20, 121 rows); the registry docs were removed once curation finished.
- **Release and release-changelog skills rewritten from the real flow.**
- **Test suites ported from superpowers** (19 files: plugin infrastructure, structural skill validators, hooks/version/shell-lint, skill behavior).
### Changed
- **Distribution is plugin-only.** Skills via `npx skills add galyarderlabs/forge-anything`; the CLI via `install.sh` or a source build.
- **Lifecycle: Ideas to Goal to Ship to Earn to Give back**, a cycle; Plan, Build, Verify is the inner goal-to-ship loop.
- **The Forge value is mandatory on every skill.** The value is carried in substance on all 176 skills; the `## The Forge Mark` heading is on 167, the 9 wave-1 skills carry it under `## How this skill carries the Forge value`.
- **Souls restructured per agent** (16 section patterns); identity lives inside `SOUL.md`; Receive first dropped.
- **README rewritten.** No counts as value, no em dashes; docs cleanup 963 to 48 files.
- **Commands dispatch agents as subagents.** No 1:1 command per agent is needed.
- **Scaffold curated lists: 32 skills, 17 agents** (from issue #212, pre-registry).
### Fixed
- **YAML frontmatter: descriptions with colons quoted** (41 skills).
- **Persona lines: "at Galyarder Labs" stripped** (153 files).
- **Ghost dispatch repoints.** `/clean` to software-engineer, `/video` to videomaker, `/cybersecurity` to perseus.
- **Marketplace plugin name.** `@galyarderlabs/forge-anything` to `forge-anything`, fixing the Claude Code install.
- **Codex SessionStart hook output contract.** Nested `hookSpecificOutput` (the flat form was silently dropped).
- **Stale agent names in WORKFLOW.md; README "dispatches agents" (plural).**
### Migration
- Install the CLI from the first binary release (once a version tag is pushed) or build from source: `cargo install --path crates/forge`.
- Skills: `npx skills add galyarderlabs/forge-anything`.
- MCP: install the harness plugin; it declares the `forge` server, so bare `forge` must be on PATH.
- Removed paths: `bin/forge.js`, `scripts/scaffold-company.sh`, `integrations/`, skill bundles, the Gemini harness.

## [3.0.1] - 2026-11-23
### Changed
- **Version bump.** Release bookkeeping while distribution moved from the package registry to prebuilt binaries.

## [3.0.0] - 2026-11-23
### Changed
- **Rebrand: Galyarder Framework becomes Forge Anything.** New name, new description ("Forge anything with AI agents."), and a matching logo and design direction.
- **License: MIT becomes GPL-3.0-or-later.**
- **Rust `forge` CLI replaces the old JavaScript CLI.** The CLI is written in Rust (`crates/forge`) with `scaffold`, `mcp`, `smoke`, `version`, and `help` subcommands.
- **Rust scaffold replaces the shell scaffold.** `forge scaffold` (`crates/forge-scaffold`) drops a tidy project structure into a folder.
- **Plugin and MCP distribution.** Everything installs through the harness plugin (Claude Code, OMP/Pi, Codex, Cursor, Antigravity, OpenCode, Copilot CLI, Hermes), and `forge mcp` serves the MCP server over stdio, local only, no network.
- **Docs site removed.** The generated docs site is gone; the docs stay in the repo and the website comes back later as a plain landing page.

## [2.0.0] - 2026-06-02
### Changed
- **Unified agentic company Standard**: Completed a comprehensive, global repository alignment of ~107k additions and ~15k deletions, transitioning all components to the "agentic company Framework" and "project operating workspace" paradigms.
- **Enterprise-Grade Persona Realignment**: Fully audited and refactored executive configurations (`forge-ceo`, `forge-cto`, `forge-cmo`, `forge-cfo-coo`) under `personas/` and `.cursor/rules/` to enforce clinical, professional, and deterministic tone protocols.
- **Verification Gates Integration**: Injected strict "Evidence Gates" across all keahlian/skill directories (`skills/*/SKILL.md`), requiring local automated testing (lint, build, smoke tests) prior to human operator handoff.
- **NPM Package Deployment Automation**: Created a secure, automated CI/CD deployment workflow (`.github/workflows/publish-npm.yml`) to publish semantic packages directly to the public NPM registry with provenance.
- **Graph & Portal Synchronizations**: Successfully executed community-detection clustering across 586 nodes and 911 edges via the `forge-graph-engine.py`, exporting updated telemetry to `docs/graph.json` and generating matching documentation.

## [1.9.9] - 2026-05-09
### Changed
- **Canonical Extension Surface**: Removed redundant generated extension surfaces and aligned marketplace, Codex, package, and smoke-test contracts around the canonical `agents/`, `skills/`, `commands/`, `personas/`, and `integrations/` runtime source.
- **Scaffold Surface Clarity**: Clarified that root departments are workflow taxonomy while `forge scaffold` still generates `docs/departments/*` project operating workspace workspaces for user projects.

## [1.9.7] - 2026-04-22
### Fixed
- **Legacy Purge**: Permanently removed all legacy "Paperclip" references from Agent Adapter documentation, manifests, and skill logic. Standardized all packages under the `@forge-anything` scope.

## [1.9.6] - 2026-04-22
### Changed
- **Migration Guide**: Updated the `MIGRATION.md` guide to document the transition to the Unified CLI and NPM distribution model.

## [1.9.5] - 2026-04-22
### Fixed
- **Infrastructure Mismatch**: Added the missing `Infrastructure` department to the `forge scaffold` command to ensure full architectural parity with system smoke tests.

## [1.9.4] - 2026-04-22
### Added
- **Physical Skill Bundles**: Implemented physical directory entry points for each department (Engineering, Growth, etc.) to enable seamless `npx skills add` integration.

## [1.9.3] - 2026-04-22
### Added
- **Skills.sh Integration**: Created the `skills.json` manifest and auto-sync engine to enable agentic skill injection via the `skills.sh` standard.

## [1.9.2] - 2026-04-22
### Fixed
- **NPM Registry Preparation**: Adjusted installation links to favor the official `forge-anything` package name and optimized package size via `.npmignore`.

## [1.9.0] - 2026-04-22
### Added
- **Unified Framework CLI**: Implemented the `forge` Node.js CLI to consolidate all shell scripts into a single, high-fidelity entry point.
- **NPM Distribution**: Transformed the framework into a first-class NPM package for global installation.

## [1.8.17] - 2026-04-19
### Changed
- **Operational Sequence**: Enhanced the Mermaid diagram in `README.md` to include the **Neural Link** dependency audit phase.
- **Command Protocol**: Updated the "agentic-company command protocol" table to include **Neural Mapping** as Phase II.

## [1.8.16] - 2026-04-19

### Changed
- **Canonical Root Runtime**: `agents/`, `skills/`, `commands/`, and `personas/` remain the source of truth for host installs and bundle generation.
### Fixed
- **Compat Layer Removal**: Removed the temporary `Compat/` restore layer after migrating restored runtime assets into the canonical root runtime.
- **Bundle Generation**: `scripts/build_root_extension_surface.py` now treats the root runtime as canonical and only regenerates `.marketplace/full`, instead of re-merging from a separate compatibility source tree.

## [1.8.13] - 2026-04-20
### Added
- **Compatibility Runtime Layer**: Added `Compat/agents` and `Compat/skills` as a source layer for generated root and marketplace runtime surfaces so legacy assets can exist without re-fragmenting department ownership.
### Fixed
- **Missing Agent Restore**: Restored missing runtime agents including `forge-specialist`, `analytics-architect`, `doc-updater`, `experimentation-engineer`, `interface-designer`, `mcp-builder`, `revenue-architect`, `support-lead`, and `ui-ux-designer`.
- **Missing Skill Restore**: Restored legacy compatibility skills and orchestration wrappers so historical prompts, docs, and host registries resolve cleanly again.
- **Runtime Parity Audit**: Rebuilt root and full-bundle surfaces until historical canonical agents, personas, skills, and subagents all resolve with zero missing entries in the parity audit.

## [1.8.12] - 2026-04-20
### Fixed
- **Claude Bundle Autodiscovery**: The full Claude marketplace bundle manifest now relies on Claude Code's default `agents/`, `skills/`, and `commands/` discovery instead of explicit path override fields, avoiding the remaining `agents: Invalid input` validator failure.

## [1.8.11] - 2026-04-20
### Fixed
- **Claude Bundle Manifest Shape**: The full marketplace bundle now exports `agents`, `skills`, and `commands` as string paths instead of arrays, matching the Claude Code plugin validator and fixing `agents: Invalid input` install failures.

## [1.8.10] - 2026-04-20
### Fixed
- **Claude Marketplace Manifest Schema**: Full bundle and departmental Claude plugin manifests now use an object-shaped `author` field and no longer ship the unsupported `personas` key, fixing marketplace install validation failures.
- **Executive Persona Identity Parity**: `forge-cfo-coo`, `forge-cmo`, and `forge-cto` now carry the same host-aware identity contract as `forge-ceo`, so Copilot-style hosts stop collapsing them to the platform default persona.
- **Skill Name Length**: Shortened the canonical XSS Burp Suite skill name to `xss-testing-burpsuite`, keeping prefixed host registries under the 64-character limit.

## [1.8.9] - 2026-04-20
### Fixed
- **Copilot Persona Identity**: `forge-ceo` now includes an explicit identity contract so hosts that preserve their own platform identity still answer as the Forge CEO persona running inside the host, instead of collapsing to a plain "I am just Copilot" response.

## [1.8.8] - 2026-04-19
### Fixed
- **Gemini Agent Tool Schema**: Root and full-bundle runtime agents now export Gemini-native `allowed-tools` blocks instead of legacy `tools` arrays, reducing the chance of `400 INVALID_ARGUMENT` failures when custom agents are invoked.

## [1.8.7] - 2026-04-19
### Fixed
- **Gemini Agent Schema**: Root and full-bundle agent exports now strip unsupported `color`, `emoji`, and `vibe` frontmatter keys so Gemini can load executive/persona agents without validation errors.
- **Design Skill Packaging**: Root and full-bundle design references now ship with valid YAML frontmatter in `skills/design-md-*/SKILL.md`, fixing skill loader warnings in Codex and other hosts that require native skill metadata.

## [1.8.6] - 2026-04-19
### Added
- **Canonical Root Runtime**: `agents/`, `skills/`, `commands/`, and `personas/` are now real committed runtime directories instead of root symlink shims.
- **Full Bundle Root Surface**: `.marketplace/full/` now carries the same real root runtime layout so all-in-one marketplace installs expose the same asset structure as the repo root.
### Changed
- **Runtime Ownership**: Host integrations now build from the root runtime surface first; department silos remain the source content for docs/reporting and surface generation, not the direct install shape.
- **Design Packaging**: Growth design libraries now ship as first-class skill directories under `skills/design-md-*/SKILL.md` and flow through generated integrations the same way as other skills.
- **Manifest Routing**: Full bundle manifests now point at root `./agents/`, `./skills/`, `./commands/`, and `./personas/` surfaces instead of scattered department paths.
### Fixed
- **GitHub Extension Packaging**: Installers that scan fixed root paths now receive actual directories from the repository archive instead of repo-local symlink tricks that only worked after local regeneration.
- **Cross-Tool Consistency**: Gemini, Codex, Cursor, Claude bundle exports, and generated integrations now consume the same canonical runtime shape.

## [1.8.5] - 2026-04-19
### Added
- **Root Compatibility Surface**: Restored root-level `agents/`, `skills/`, `commands/`, and `personas/` paths as generated symlink surfaces so extension hosts that scan fixed root directories can discover framework assets again.
### Changed
- **Gemini/Cursor/Codex Root Paths**: Repointed top-level manifests back to root compatibility directories instead of custom bundle-only paths.
### Fixed
- **Gemini Extension Discovery**: Root extension installs can now resolve the standard directory names Gemini CLI expects for custom agents, skills, and commands.

## [1.8.4] - 2026-04-19
### Added
- **Host Bundle Layer**: Added root `Bundle/` and `Gemini/` all-in-one install surfaces so multi-department assets are exposed through single paths that host manifests can scan.
### Changed
- **Gemini Manifest Shape**: Reworked the top-level Gemini extension manifest to use single bundle paths for `agents`, `skills`, and `commands`, matching the older manifest style that previously registered custom assets.
- **Design Discovery**: Folded `Growth/design/*.md` assets into bundle-backed skill entries so design libraries travel with all-in-one installs.
### Fixed
- **Executive Visibility**: Exposed CEO/CFO/CMO/CTO personas through host-facing `agents` bundles for pickers that ignore `personas`.
- **Cursor/Codex Root Paths**: Repointed root plugin manifests away from nonexistent `./agents` / `./skills` / `./commands` directories to valid bundle paths.
- **Gemini Local Install**: Fixed Gemini sync/install scripts so generated skills deploy from `integrations/gemini` instead of the pre-silo root layout.

## [1.8.3] - 2026-04-19
### Added
- **Bundle Install Path**: Added a top-level `forge-anything` marketplace bundle so all 8 departments can be installed as one package.
### Changed
- **Neural Link Policy**: Re-scoped Neural Link / World-Map access to lazy lookup. Agents, personas, and commands now load graph context only for architecture discovery, cross-department routing, or explicit `/graph` work.
- **Boot Surface**: Root operating context is department-scoped and monolith-free instead of dragging full-world context into normal execution.
### Fixed
- **Marketplace Integrity**: Removed broken nested skill symlinks that caused `ENOENT realpath` install failures in marketplace consumers.
- **Aider Decommission**: Removed legacy `CONVENTIONS.md` and the `integrations/aider` export so obsolete Aider conventions no longer leak into generated tool packages.
- **Generated Integrations**: Rebuilt all supported tool integrations so the lazy-load policy and cleaned packaging propagate consistently.

## [1.8.2] - 2026-04-19
### Added
- **Neural Link Broadcast**: Added `/graph` command to core `GEMINI.md` and `CLAUDE.md` operational triggers.
- **Executive Awareness**: Injected "Strategic Knowledge Synthesis" into `chief-of-staff` to automate map rebuilding.
### Changed
- **Manifest Versions**: Bumped all 21 `gemini-extension.json`, `plugin.json`, and `marketplace.json` manifests to `1.8.2`.

## [1.8.1] - 2026-04-19
### Fixed
- **Legacy Path Purge**: Surgically removed all hardcoded references to `.agents/`, `.claude/`, and `.gemini/` hidden directories inside logic files.
- **Dependency Re-routing**: Updated agent memory logic to use the new `docs/departments/` structure for `founder-context.md` and `product-marketing-context.md`.
- **OpenCode Plugin Integrity**: Fixed Silo path resolution and internal tool mapping for the OpenCode environment.
- **Hidden Directory Eradication**: Permanently deleted `.autoresearch`, `.claude`, `.gemini`, `.github`, and `.agents` legacy folders.
- **Asset Re-generation**: 207 assets across 14 platforms re-synced to ensure consistent path logic system-wide.

## [1.8.0] - 2026-04-19
### Summary
Architectural guardrails to make execution provable: gated testing ladder, test-oracle defenses, operational modes, context version-truth, and tool interface boundaries.
### Added
- **Gating Ladder**: Enforced execution gates: **Unit → Contract → E2E**.
- **Test Oracle Guardrails**: Mandatory negative control / mutation check to prevent “fake green” tests.
- **Operational Modes**:
  - `BUILD` (default): PRD-driven, full ceremony, full TDD.
  - `INCIDENT`: hotfix bypass with mandatory post-mortem.
  - `EXPERIMENT`: timeboxed, quarantined throwaway work.
- **Context Truth**: `context7` fetch must verify **library version** against local dependencies before adoption.
- **Tool Interfaces**: Standard interfaces introduced:
  - `IssueTracker` (Linear adapter)
  - `ExecutionProxy` (RTK adapter)
  - `MemoryStore` (Obsidian adapter)
- **Obsidian Loop**: Mandatory durable reporting artifact output to `docs/departments/`.
- **Company Scaffolder**: `scripts/scaffold-company.sh` to initialize HQ + departmental templates.
- **Sync Suite**: Added/updated sync + docs generation scripts (see `/scripts`).
### Changed
- Repo structure flattened; removed legacy `framework/` directory.
- `WORKFLOW.md` updated for human-directed execution hierarchy + gating + modes.
- Branding standardized: “Forge Anything” vs “Galyarder Labs”.
### Fixed
- Non-ASCII purge for terminal compatibility.
- Linear scoping hardened to enforce project-scoped operations.
- technical integrity protocol integrated across agents/skills (think-first, simplicity-first, surgical changes, goal-driven execution).
### Breaking Changes
- Removed `framework/` subdirectory; paths have changed accordingly.
- Any workflows/scripts referencing old paths must be updated.
### Migration
1. Update local references from `framework/...` to repo root paths.
2. Re-run install/conversion scripts for your tool (`./scripts/install.sh --tool <...>`).
3. Regenerate docs if you rely on portal output (`generate-docs.py`).
### Verification (Smoke)
- Run one BUILD mission and confirm gates: unit pass → contract pass → e2e pass.
- Confirm test-oracle policy: a known-bad variant must fail before implementation proceeds.
- Confirm `context7` outputs include version verification metadata.

## [1.6.0] - 2026-04-12

### Added
- **5 new agents:**
  - `mcp-builder` - MCP server development specialist
  - `sre` - Site reliability engineering, SLOs, error budgets
  - `chief-of-staff` - Founder coordination and clarity
  - `rapid-prototyper` - Ultra-fast POC and MVP validation
  - `sales-engineer` - Pre-sales technical specialist
- Total: 40 agents, 132 skills

### Fixed
- All plugin configs updated to root paths (no `framework/` prefix)
- Gemini extension paths fixed
- FUNDING.yml removed (pending GitHub Sponsors enrollment)

### Changed
- Separated Framework from Dashboard into independent repos
- Dashboard moved to [Forge Anything HQ](https://github.com/galyarderlabs/forge-hq)
- Framework is now standalone - agents and skills at root level
- Updated README to reflect standalone Framework positioning
- Fixed all symlinks for Antigravity, Codex, and OpenCode

### Breaking Changes
- Removed all Dashboard CI workflows (Docker, e2e, release-smoke).
- Migrated dashboard logic to a separate repository; local hooks must be re-pointed to `@galyarderlabs/forge-hq`.

---
© 2026 Galyarder Labs. Forge Anything. Engineering. Marketing. Distribution.
