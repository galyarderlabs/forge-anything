# Computer-use voice narration — task

Status: task doc only, not built. Direction from the operator, 21 Dec 2026.

## Problem

Computer use through Forge (`computer-call` / cua-driver) works, but it is
silent. The operator sees only the final result; the process in between is
empty. The exemplar is Freefall
(github.com/walidboulanouar/freefall): talk, it clicks, voice and screen
streamed in realtime, acting while the user is still talking.

Forge does not need Freefall's bundled agent or its API-key setup. The loop
already lives in whichever agent calls Forge over MCP, on macOS, Windows,
and Linux alike. What is missing is the voice layer during the process.

## Direction

- During a computer-use run, each meaningful step triggers a short spoken
  narration in realtime ("searching for the song", "found it, playing"),
  so the run never feels empty.
- Voice goes through an OpenAI-compatible base URL the operator sets,
  e.g. their 9Router gateway. No new key, no provider lock-in: any speech
  model reachable through the router works.
- Same pattern as Notchfolk: cloud speech through an OpenAI-compatible
  router (`Settings → Assistant → Speech recognition → Cloud
  (OpenAI-compatible router)`), base URL pointed at the operator's router.
  Reuse that shape; do not invent a second config format.
- Forge still holds no model key of its own. The brain and its key stay
  with the calling agent; Forge is hands, eyes, and now voice on the
  machine.

## Scope when built

1. Config: base URL + model + optional key for the voice endpoint, set via
   the existing `forge-anything config set` path, documented in CLI.md.
2. Narration hook: computer-call steps emit a narration event; a small
   fast model (through the same router) turns step + outcome into one
   short spoken line. No narration spam: step changes and outcomes only.
3. Playback on the machine running Forge, cross-platform, with a mute /
   off switch that actually stops audio.
4. Failure mode: voice endpoint down or unset means silent computer use,
   never a failed computer-call.

## Proof bar

- Device test on the operator's laptop: a real computer-use run (search and
  play a song in a desktop app) with realtime narration through their
  9Router base URL, heard by the operator.
- Build/test in CI and the agent VM; the laptop only downloads the release
  and runs the device test. No local builds on the operator's machine.

## Out of scope

- Bundling an agent loop or a model key into Forge (Freefall's shape).
- Wake-word / always-listening voice input. This task is narration out,
  not voice commands in.
