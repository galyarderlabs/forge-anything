# Computer-use voice narration — task

Status: built. Direction from the operator, 21 Dec 2026.

## What narration is

Narration is not computer use itself. Computer use is the acting:
`computer-call` looking at the desktop, clicking, typing, scrolling.
Narration is a voice layer on top of that acting — while a run is in
progress, each meaningful step is spoken out loud in realtime on the
machine running Forge, so you hear what is happening as it happens
instead of staring at a silent screen until the final result.

It sounds like this, one short line per step change or outcome, never
a running commentary on every micro-action:

- "Opening the music app."
- "Searching for the song."
- "Found it, pressing play."
- "That button did not respond, trying another way."

Who writes the line, in order of preference:

1. The calling agent, when it passes a `narration` argument with the
   step — it already knows what it is about to do and why.
2. The optional narrator model (`voice-narrator-model`, step 4 below):
   a small, fast chat model on the same gateway that turns the step
   and its outcome into one short spoken sentence.
3. A plain built-in template ("Clicking Play.", "Typing the search.")
   when neither of the above is available.

A narration line describes the action in plain words only. It never
speaks element tokens, ids, keys, hashes, or other internal
identifiers — those are machine plumbing, not something a person
needs read aloud, and secrets must never leave through the speakers.

Narration is optional and off until you turn it on. Mute it any time
with `forge-anything config set voice-narration off`; computer use
itself is unaffected either way. And if the speech endpoint is down,
unreachable, or rejects the request, the run simply continues
silently — a narration failure never fails a computer-call.

## Setup

Narration needs a speech (text-to-speech) endpoint. Forge does not bundle
one and holds no model key of its own; instead it calls an
**OpenAI-compatible base URL** you point it at — any gateway or router
that speaks the OpenAI API shape (`/v1/audio/speech` for speech,
`/v1/chat/completions` for the optional narrator) works, for example
your own router. That is the whole point of the OpenAI-compatible shape:
swap the gateway or the speech model by changing two config values, no
provider lock-in, no new key unless your gateway wants one.

Step by step, one copy-paste line each:

1. Point Forge at your gateway's OpenAI-compatible base URL:

   ```bash
   forge-anything config set voice-api-base "http://127.0.0.1:20128/v1"
   ```

2. Name the text-to-speech model on that gateway — this is the model
   that turns the narration line into audio:

   ```bash
   forge-anything config set voice-model "your-speech-model-here"
   ```

3. Only if your gateway requires a key, set it (skip this line when it
   does not):

   ```bash
   forge-anything config set voice-api-key "your-router-key-here"
   ```

   If the key is restricted to an allowed-models list on the gateway,
   the speech model from step 2 must be on that list. A key allowed only
   chat models rejects the speech request (typically HTTP 403), and by
   design Forge then continues computer use silently instead of failing
   the call — so the symptom is "no voice, no error". Add the exact
   `voice-model` id to the key's allowed models on your gateway and
   save; no Forge restart is needed.

4. Optional: a small, fast chat model on the same gateway that writes
   the spoken line from each step. Without it, the calling agent's
   `narration` argument or a plain template speaks instead:

   ```bash
   forge-anything config set voice-narrator-model "your-small-chat-model-here"
   ```

5. Optional, only for gateways that pick the voice with a separate
   voice name in the speech request: set that name. There is no
   default; when `voice-voice` is unset, Forge sends no `voice`
   field at all (just model + input). Skip this step entirely when
   the voice id is already embedded in the model name from step 2,
   which is how many routers name speech models:

   ```bash
   forge-anything config set voice-voice "your-voice-name-here"
   ```

6. Turn narration on:

   ```bash
   forge-anything config set voice-narration on
   ```

7. Test it — one synchronous speech request through the saved
   config, played on this machine, result in plain words (HTTP
   code, bytes, model; a 403 names the allowed-models fix):

   ```bash
   forge-anything voice test
   ```

   Custom line: `forge-anything voice test "halo, tes narasi"`.
   Narration during computer use is silent by design, so this
   command is the diagnostic when you hear nothing.

Mute any time with `forge-anything config set voice-narration off`.
Settings apply without a server restart. If the endpoint is down,
unreachable, or rejects the request, computer use keeps running
silently — narration failure never fails a computer-call.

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

## Scope as built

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
