//! Computer-use voice narration: each meaningful `computer-call` step
//! speaks one short line on the machine running Forge, so a run never
//! feels empty (docs/computer-use-voice.md).
//!
//! Voice goes through an OpenAI-compatible base URL the operator sets
//! (`voice-api-base`, e.g. their 9Router gateway), the same shape as
//! the image/video/web settings and Notchfolk's cloud speech. Forge
//! holds no model key of its own: the key, when the router wants one,
//! is the operator's, stored like every other setting.
//!
//! The line itself comes from, in order: the calling agent's explicit
//! `narration` argument on the computer-call, a small narrator model
//! through the same router (`voice-narrator-model`, chat completions),
//! or a plain template from the step name. Speech is
//! `POST {base}/audio/speech` (wav), played with the platform player.
//!
//! Failure mode is silence: endpoint unset, muted
//! (`voice-narration off`), down, or no player means the computer-call
//! proceeds exactly as before. Narration runs on its own thread,
//! serialized so lines never overlap, and never blocks or fails the
//! call that triggered it.

use crate::config;
use crate::json::{Json, obj};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Narration queue: one worker thread speaks lines in order, so
/// playback never overlaps and callers never block on network or
/// audio. Bounded: a burst drops lines instead of building a backlog
/// of stale narration. Identical lines inside the dedupe window are
/// dropped too (a burst of clicks must not become a chant).
static SPEAK_QUEUE: Mutex<Option<std::sync::mpsc::SyncSender<(VoiceConfig, String)>>> =
    Mutex::new(None);
static LAST_LINE: Mutex<Option<(String, Instant)>> = Mutex::new(None);
const DEDUPE_WINDOW: Duration = Duration::from_secs(8);
const MAX_LINE_CHARS: usize = 240;
const MAX_AUDIO_BYTES: u64 = 8_000_000;
static TEMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Resolved voice settings, read fresh per step so `config set`
/// applies without a server restart (the sudo-password pattern).
#[derive(Clone)]
pub struct VoiceConfig {
    pub base: String,
    pub model: String,
    pub key: String,
    pub voice: Option<String>,
    pub narrator_model: Option<String>,
}

/// The voice settings when narration is usable: base and TTS model
/// set, and not muted. `voice-narration off` (also `false`/`0`/`no`)
/// is the mute switch; anything else, including unset, means on.
pub fn voice_config() -> Option<VoiceConfig> {
    let saved = config::load();
    let get = |env: &str| config::resolve(&None, env, &saved);
    if let Some(switch) = get("FORGE_VOICE_NARRATION") {
        if matches!(
            switch.trim().to_ascii_lowercase().as_str(),
            "off" | "false" | "0" | "no" | "mute" | "muted"
        ) {
            return None;
        }
    }
    Some(VoiceConfig {
        base: get("FORGE_VOICE_API_BASE")?,
        model: get("FORGE_VOICE_MODEL")?,
        key: get("FORGE_VOICE_API_KEY").unwrap_or_default(),
        // No default voice: many gateways embed the voice in the
        // model name and take only model+input; sending a made-up
        // "alloy" would break them. Only sent when set.
        voice: get("FORGE_VOICE_VOICE").filter(|v| !v.trim().is_empty()),
        narrator_model: get("FORGE_VOICE_NARRATOR_MODEL"),
    })
}

/// Read-only driver tools are observation, not steps worth a voice.
/// Everything else (click, type, launch, unknown future tools) is a
/// meaningful step.
fn is_meaningful(tool: &str) -> bool {
    !matches!(
        tool,
        "get_window_state"
            | "list_apps"
            | "list_windows"
            | "list_tools"
            | "screenshot"
            | "get_screen_size"
            | "check_permissions"
            | "health_report"
    )
}

/// A plain spoken line from the step itself, used when the agent
/// passed no `narration` and no narrator model is configured. The
/// typed text is never read aloud (it may be a password); app names
/// and keys are fine.
pub fn template_line(tool: &str, arguments: &Json) -> String {
    let arg = |key: &str| arguments.get(key).and_then(Json::as_str).unwrap_or("");
    match tool {
        "launch_app" => {
            let app = arg("app").if_empty(arg("name")).if_empty(arg("bundle_id"));
            if app.is_empty() {
                "Opening the app.".to_string()
            } else {
                format!("Opening {app}.")
            }
        }
        "click" | "double_click" | "right_click" => {
            let label = arg("label").if_empty(arg("name")).if_empty(arg("title"));
            let label = sanitize_line(label);
            if label.is_empty() {
                "Clicking.".to_string()
            } else {
                format!("Clicking {label}.")
            }
        }
        "type_text" | "type" => "Typing.".to_string(),
        "press_key" | "hotkey" | "key" => {
            let key = arg("key").if_empty(arg("keys"));
            if key.is_empty() {
                "Pressing a key.".to_string()
            } else {
                format!("Pressing {key}.")
            }
        }
        "scroll" => "Scrolling.".to_string(),
        "drag" => "Dragging.".to_string(),
        "move_cursor" | "mouse_move" => "Moving the cursor.".to_string(),
        other => format!("{}.", other.replace('_', " ")),
    }
}

trait IfEmpty<'a> {
    fn if_empty(self, fallback: &'a str) -> &'a str;
}
impl<'a> IfEmpty<'a> for &'a str {
    fn if_empty(self, fallback: &'a str) -> &'a str {
        if self.is_empty() { fallback } else { self }
    }
}

/// Strip anything that must never be spoken: token/id/key/hash-like
/// words (long alphanumeric or hex runs, key=value pairs naming
/// them) and raw coordinates. Plain words survive.
pub fn sanitize_line(line: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for word in line.split_whitespace() {
        let bare =
            word.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-' && c != '=');
        let lower = bare.to_ascii_lowercase();
        let named_secret = [
            "token",
            "element_token",
            "snapshot_id",
            "api_key",
            "apikey",
            "password",
            "secret",
            "hash",
            "session_id",
        ]
        .iter()
        .any(|k| lower.starts_with(&format!("{k}=")) || lower == *k);
        let long_run = bare.len() >= 12
            && bare
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
            && bare.chars().any(|c| c.is_ascii_digit())
            && (bare.contains('_')
                || bare.contains('-')
                || bare.chars().all(|c| c.is_ascii_hexdigit()));
        let coord = {
            let t = bare.trim_matches(|c| c == '(' || c == ')' || c == ',');
            t.split(',').count() >= 1
                && bare.contains(',')
                && bare.chars().filter(|c| c.is_ascii_digit()).count() >= 2
                && bare
                    .chars()
                    .all(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '(' | ')' | '-'))
        };
        if named_secret || long_run || coord {
            continue;
        }
        out.push(word);
    }
    out.join(" ").trim().trim_end_matches(',').to_string()
}

/// Narrate one computer-call step, fire-and-forget. `explicit` is the
/// agent's own `narration` argument when it passed one. Returns
/// immediately; every failure inside is silence, by design.
pub fn narrate_step(tool: &str, arguments: &Json, explicit: Option<&str>) {
    if explicit.is_none() && !is_meaningful(tool) {
        return;
    }
    let Some(cfg) = voice_config() else {
        return;
    };
    let tool = tool.to_string();
    let arguments = arguments.clone();
    let explicit = explicit.map(str::to_string);
    std::thread::spawn(move || {
        let line = explicit
            .map(|l| sanitize_line(&l))
            .filter(|l| !l.is_empty())
            .or_else(|| narrator_line(&cfg, &tool, &arguments))
            .unwrap_or_else(|| template_line(&tool, &arguments));
        speak(&cfg, &line);
    });
}

/// Narrate an outcome worth hearing (a failed step). Same silence
/// rules; the error text itself is never read aloud, it can carry
/// paths and tokens.
pub fn narrate_failure(tool: &str) {
    if !is_meaningful(tool) {
        return;
    }
    let Some(cfg) = voice_config() else {
        return;
    };
    std::thread::spawn(move || speak(&cfg, "That step failed."));
}

/// Ask the narrator model for one short line. Any failure (no model
/// configured, endpoint down, odd reply) returns None and the caller
/// falls back to the template.
fn narrator_line(cfg: &VoiceConfig, tool: &str, arguments: &Json) -> Option<String> {
    let model = cfg.narrator_model.as_ref()?;
    // Step name and non-sensitive shape only: never typed text.
    let mut shape = String::new();
    if let Json::Obj(pairs) = arguments {
        for (key, value) in pairs {
            // Allowlist plain descriptors only: never tokens, ids,
            // keys, hashes, coordinates, or typed text.
            if !matches!(
                key.as_str(),
                "app" | "name" | "label" | "title" | "key" | "keys"
            ) {
                continue;
            }
            if let Some(s) = value.as_str() {
                shape.push_str(&format!(" {key}={s}"));
            }
        }
    }
    let prompt = format!(
        "You narrate a computer-use run out loud. One short spoken sentence, present tense, no quotes, max 12 words. Never mention tokens, ids, keys, hashes, or coordinates; describe the action in plain words, for this step: {tool}{shape}"
    );
    let body = obj(vec![
        ("model", Json::Str(model.clone())),
        (
            "messages",
            Json::Arr(vec![obj(vec![
                ("role", Json::Str("user".to_string())),
                ("content", Json::Str(prompt)),
            ])]),
        ),
        ("max_tokens", Json::Num(40.0)),
    ])
    .to_string_compact();
    let (resp, code) = post_json(&cfg.base, "chat/completions", &cfg.key, &body, 10)?;
    if code != 200 {
        return None;
    }
    let parsed = crate::json::parse(&resp).ok()?;
    let choices = match parsed.get("choices")? {
        Json::Arr(items) => items,
        _ => return None,
    };
    let line = choices
        .first()?
        .get("message")?
        .get("content")?
        .as_str()?
        .trim()
        .trim_matches('"')
        .to_string();
    let line = sanitize_line(&line);
    if line.is_empty() { None } else { Some(line) }
}

/// Queue one line for the narration worker. Returns immediately;
/// a full queue drops the line (stale narration helps nobody).
fn speak(cfg: &VoiceConfig, line: &str) {
    let line: String = line.trim().chars().take(MAX_LINE_CHARS).collect();
    if line.is_empty() {
        return;
    }
    if let Ok(mut last) = LAST_LINE.lock() {
        if let Some((prev, at)) = &*last {
            if *prev == line && at.elapsed() < DEDUPE_WINDOW {
                return;
            }
        }
        *last = Some((line.clone(), Instant::now()));
    }
    let sender = {
        let Ok(mut guard) = SPEAK_QUEUE.lock() else {
            return;
        };
        if guard.is_none() {
            let (tx, rx) = std::sync::mpsc::sync_channel::<(VoiceConfig, String)>(4);
            std::thread::spawn(move || {
                while let Ok((cfg, line)) = rx.recv() {
                    // A panic in one line must not kill narration
                    // for the life of the server.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        synthesize_and_play(&cfg, &line);
                    }));
                }
            });
            *guard = Some(tx);
        }
        guard.as_ref().expect("queue just set").clone()
    };
    let _ = sender.try_send((cfg.clone(), line));
}

/// Synthesize and play one line on the worker thread. All errors
/// are swallowed (silence is the failure mode).
/// Speech request body. `voice` is included only when the operator
/// set `voice-voice`; gateways that embed the voice id in the model
/// name take exactly model+input and must not receive a voice field.
fn speech_body(cfg: &VoiceConfig, line: &str) -> String {
    let mut fields = vec![
        ("model", Json::Str(cfg.model.clone())),
        ("input", Json::Str(line.to_string())),
    ];
    if let Some(voice) = &cfg.voice {
        fields.push(("voice", Json::Str(voice.clone())));
    }
    fields.push(("response_format", Json::Str("wav".to_string())));
    obj(fields).to_string_compact()
}

fn synthesize_and_play(cfg: &VoiceConfig, line: &str) {
    let body = speech_body(cfg, line);
    let Some(audio) = post_bytes(&cfg.base, "audio/speech", &cfg.key, &body, 30) else {
        return;
    };
    if audio.is_empty() || audio.len() as u64 > MAX_AUDIO_BYTES {
        return;
    }
    let path = std::env::temp_dir().join(format!(
        "forge-voice-{}-{}.wav",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    if std::fs::write(&path, &audio).is_err() {
        return;
    }
    play(&path);
    let _ = std::fs::remove_file(&path);
}

/// Play a wav file with the platform player, waiting for it to
/// finish so lines queue instead of overlapping. Mute is the config
/// switch checked before synthesis; a missing player is silence.
fn play(path: &Path) -> bool {
    let p = path.to_string_lossy().into_owned();
    let candidates: Vec<Vec<String>> = if cfg!(target_os = "macos") {
        vec![vec!["afplay".into(), p.clone()]]
    } else if cfg!(target_os = "windows") {
        vec![vec![
            "powershell".into(),
            "-NoProfile".into(),
            "-Command".into(),
            format!(
                "(New-Object Media.SoundPlayer '{}').PlaySync()",
                p.replace('\'', "''")
            ),
        ]]
    } else {
        vec![
            vec!["paplay".into(), p.clone()],
            vec!["pw-play".into(), p.clone()],
            vec!["aplay".into(), "-q".into(), p.clone()],
            vec![
                "ffplay".into(),
                "-nodisp".into(),
                "-autoexit".into(),
                "-loglevel".into(),
                "quiet".into(),
                p.clone(),
            ],
            vec![
                "mpv".into(),
                "--no-video".into(),
                "--really-quiet".into(),
                p.clone(),
            ],
        ]
    };
    for argv in candidates {
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // The server may run as a service without the session env;
        // point Linux players at the user's runtime dir when unset.
        #[cfg(target_os = "linux")]
        if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
            cmd.env("XDG_RUNTIME_DIR", format!("/run/user/{}", current_uid()));
        }
        match cmd.status() {
            Ok(status) if status.success() => return true,
            Ok(_) => continue,
            Err(_) => continue,
        }
    }
    false
}

/// `forge-anything voice test [text...]`: one synchronous speech
/// request through the saved voice config, played on this machine,
/// with the result in plain words. Narration during computer use
/// is silent by design, so this is the diagnostic: it proves the
/// base URL, model, key permission, and player in one command.
pub fn run_cli(args: &[String]) -> Result<std::process::ExitCode, (u8, String)> {
    match args.first().map(String::as_str) {
        Some("test") => {
            let text = if args.len() > 1 {
                args[1..].join(" ")
            } else {
                "Forge voice test. Narration is working.".to_string()
            };
            match test_speech(&text) {
                Ok(report) => {
                    println!("{report}");
                    Ok(std::process::ExitCode::from(0))
                }
                Err(e) => Err((1, e)),
            }
        }
        _ => Err((1, "usage: forge-anything voice test [text...]".to_string())),
    }
}

fn test_speech(text: &str) -> Result<String, String> {
    let saved = config::load();
    let get = |env: &str| config::resolve(&None, env, &saved);
    let base = get("FORGE_VOICE_API_BASE").ok_or(
        "voice test: voice-api-base is not set. Run: forge-anything config set voice-api-base \"http://127.0.0.1:20128/v1\"",
    )?;
    let model = get("FORGE_VOICE_MODEL").ok_or(
        "voice test: voice-model is not set. Run: forge-anything config set voice-model \"your-speech-model-here\"",
    )?;
    let muted = get("FORGE_VOICE_NARRATION").is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "off" | "false" | "0" | "no" | "mute" | "muted"
        )
    });
    let cfg = VoiceConfig {
        base: base.clone(),
        model: model.clone(),
        key: get("FORGE_VOICE_API_KEY").unwrap_or_default(),
        voice: get("FORGE_VOICE_VOICE").filter(|v| !v.trim().is_empty()),
        narrator_model: None,
    };
    let body = speech_body(&cfg, text);
    let (audio, code) = post_raw(&cfg.base, "audio/speech", &cfg.key, &body, 30)
        .ok_or("voice test: could not reach the voice endpoint (check voice-api-base)")?;
    if code != 200 {
        let detail: String = String::from_utf8_lossy(&audio).chars().take(200).collect();
        let hint = if code == 403 {
            " A 403 usually means the key is not allowed this speech model on the gateway; add the exact voice-model id to the key's allowed models."
        } else {
            ""
        };
        return Err(format!(
            "voice test: endpoint answered HTTP {code}: {detail}{hint}"
        ));
    }
    if audio.is_empty() || audio.len() as u64 > MAX_AUDIO_BYTES {
        return Err("voice test: endpoint returned no usable audio".to_string());
    }
    // create_new in a retry loop: never follow a pre-planted
    // symlink/FIFO at a guessable temp path.
    let mut path = std::path::PathBuf::new();
    let mut written = false;
    for _ in 0..16 {
        path = std::env::temp_dir().join(format!(
            "forge-voice-test-{}-{}.wav",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                use std::io::Write as _;
                f.write_all(&audio)
                    .map_err(|e| format!("voice test: cannot write audio: {e}"))?;
                written = true;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("voice test: cannot write audio: {e}")),
        }
    }
    if !written {
        return Err("voice test: cannot create a temp audio file".to_string());
    }
    let played = play(&path);
    let _ = std::fs::remove_file(&path);
    if !played {
        return Err(format!(
            "voice test: speech OK (HTTP 200, {} bytes, model {model}) but no audio player worked on this machine",
            audio.len()
        ));
    }
    Ok(format!(
        "voice test: OK, HTTP 200, {} bytes, model {model}, played on this machine{}",
        audio.len(),
        if muted {
            ". Note: voice-narration is off, so computer use stays silent until: forge-anything config set voice-narration on"
        } else {
            ""
        }
    ))
}

#[cfg(target_os = "linux")]
fn current_uid() -> String {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .map(str::to_string)
        })
        .unwrap_or_else(|| "1000".to_string())
}

/// POST JSON through curl (the server's only network), returning
/// (body, HTTP code). The body goes through a temp file so neither
/// the line nor the key touches argv or a shell.
fn post_json(
    base: &str,
    path: &str,
    key: &str,
    body: &str,
    max_time: u64,
) -> Option<(String, i32)> {
    let (bytes, code) = post_raw(base, path, key, body, max_time)?;
    Some((String::from_utf8_lossy(&bytes).into_owned(), code))
}

fn post_bytes(base: &str, path: &str, key: &str, body: &str, max_time: u64) -> Option<Vec<u8>> {
    let (bytes, code) = post_raw(base, path, key, body, max_time)?;
    if code == 200 { Some(bytes) } else { None }
}

fn post_raw(
    base: &str,
    path: &str,
    key: &str,
    body: &str,
    max_time: u64,
) -> Option<(Vec<u8>, i32)> {
    let tmp = std::env::temp_dir().join(format!(
        "forge-voice-body-{}-{}-{}.json",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        path.replace('/', "-")
    ));
    {
        let mut f = std::fs::File::create(&tmp).ok()?;
        f.write_all(body.as_bytes()).ok()?;
    }
    let url = format!("{}/{}", base.trim_end_matches('/'), path);
    let mut cmd = Command::new("curl");
    cmd.arg("-sS")
        .arg("--max-time")
        .arg(max_time.to_string())
        .arg("--max-filesize")
        .arg(MAX_AUDIO_BYTES.to_string())
        .arg("-w")
        .arg("\n%{http_code}");
    // The key goes through a curl config on stdin, never argv
    // (argv is world-readable in the process list).
    let curl_config = if key.is_empty() {
        String::new()
    } else {
        format!(
            "header = \"Authorization: Bearer {}\"\n",
            key.replace('\\', "\\\\").replace('"', "\\\"")
        )
    };
    if !curl_config.is_empty() {
        cmd.arg("-K").arg("-");
    }
    let child = cmd
        .arg("-H")
        .arg("Content-Type: application/json")
        .arg("-d")
        .arg(format!("@{}", tmp.display()))
        .arg(&url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok();
    let out = child.and_then(|mut child| {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(curl_config.as_bytes());
        }
        child.wait_with_output().ok()
    });
    let _ = std::fs::remove_file(&tmp);
    let out = out?;
    let stdout = out.stdout;
    let split = stdout.iter().rposition(|b| *b == b'\n')?;
    let code: i32 = std::str::from_utf8(&stdout[split + 1..])
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some((stdout[..split].to_vec(), code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_steps_are_not_narrated() {
        assert!(!is_meaningful("get_window_state"));
        assert!(!is_meaningful("list_apps"));
        assert!(is_meaningful("click"));
        assert!(is_meaningful("launch_app"));
        assert!(is_meaningful("some_future_tool"));
    }

    #[test]
    fn template_never_reads_typed_text() {
        let args = obj(vec![("text", Json::Str("hunter2".to_string()))]);
        let line = template_line("type_text", &args);
        assert_eq!(line, "Typing.");
        assert!(!line.contains("hunter2"));
    }

    fn test_cfg(voice: Option<&str>) -> VoiceConfig {
        VoiceConfig {
            base: "http://127.0.0.1:20128/v1".to_string(),
            model: "el/eleven_v4/voice-id-here".to_string(),
            key: String::new(),
            voice: voice.map(str::to_string),
            narrator_model: None,
        }
    }

    #[test]
    fn speech_body_omits_voice_when_unset() {
        let body = speech_body(&test_cfg(None), "Clicking.");
        assert!(!body.contains("\"voice\""), "body: {body}");
        assert!(body.contains("\"model\":\"el/eleven_v4/voice-id-here\""));
        assert!(body.contains("\"input\":\"Clicking.\""));
    }

    #[test]
    fn speech_body_includes_voice_when_set() {
        let body = speech_body(&test_cfg(Some("alloy")), "Clicking.");
        assert!(body.contains("\"voice\":\"alloy\""), "body: {body}");
    }

    #[test]
    fn sanitize_strips_tokens_ids_coords() {
        assert_eq!(
            sanitize_line("Clicking Play element_token=abc123def456789"),
            "Clicking Play"
        );
        assert_eq!(sanitize_line("Clicking at 300,450 now"), "Clicking at now");
        assert!(!sanitize_line("token deadbeef12345678").contains("deadbeef"));
    }
    #[test]
    fn template_click_names_label_not_token() {
        let args = obj(vec![
            ("label", Json::Str("Play".into())),
            ("element_token", Json::Str("abc123def456789".into())),
        ]);
        assert_eq!(template_line("click", &args), "Clicking Play.");
    }
    #[test]
    fn template_names_the_app() {
        let args = obj(vec![("app", Json::Str("BitChord".to_string()))]);
        assert_eq!(template_line("launch_app", &args), "Opening BitChord.");
    }
}
