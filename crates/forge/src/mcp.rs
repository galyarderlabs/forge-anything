//! `forge-anything mcp`: the Forge Anything MCP server.
//!
//! One MCP server carrying the Forge Anything workflow, so any MCP client
//! (including a free-tier chatbot) can read the skills, agents, and
//! commands, and scaffold a new project. By default it speaks JSON-RPC 2.0
//! over stdio and listens on nothing. With `--http` it serves the same
//! JSON-RPC over HTTP on `127.0.0.1:<port>` (or `--host`), and HTTP mode
//! always requires a bearer token (`--auth-token` or `FORGE_MCP_TOKEN`):
//! the tools can read and write files and run shell commands, so an
//! unauthenticated HTTP endpoint would hand the machine to anyone who
//! reaches it. Skills, agents, and commands are read from `.agents/`
//! in three layers, repo scope first, then the user scope
//! (`~/.agents`), then the copy built into the binary: a project's own
//! `.agents/` content wins over the global library.
//!
//! Transport is newline-delimited JSON-RPC 2.0 over stdin/stdout, per the
//! MCP stdio transport. Handled methods: `initialize`,
//! `notifications/initialized` (and any other `notifications/*`, which get
//! no reply), `ping`, `tools/list`, `tools/call`. Anything else is a
//! JSON-RPC `-32601` (method not found). Diagnostics go to stderr only —
//! stdout is the protocol and must stay clean JSON.
//!
//! Tools (56): the Forge tools (`list_skills`, `read_skill`, `read_command`,
//! `scaffold`, `company_import`) plus the full coding-agent set: file tools (`read`, `write`,
//! `edit`, `patch`, `glob`, `grep`, `file-diff`), `shell` (sync or async,
//! with `session-interrupt` and `task-status`), background jobs (`start-job`,
//! `get-job-output`, `list-jobs`, `stop-job`), web tools (`webfetch`, `websearch`,
//! `image-generate`, `video-generate` — the last two need an API key),
//! browser tools (`browser-open`, `browser-click`, `browser-type`,
//! `browser-read`, `browser-screenshot`, `browser-close` — these drive a
//! system Chrome/Chromium over CDP through chromiumoxide and need a Chrome
//! binary at runtime),
//! and the workflow tools (`skill`, `subagent`, `todo`, `question`,
//! `session-search`, `forge`, `mcp-events`, `mcp-resource`, `artifact`,
//! `automation`, `machine`, `lsp`, `plan`, `execute`, `memory-search`,
//! `memory`, `memory-snapshot`, `memory-reflect`, `binary-overview`, `list-strings`,
//! `analyze-javascript-application`, `issue`, `skills-search`), plus `security`,
//! the operator control plane for the security layer (approvals, undo,
//! policy), and the ArtCraft bridge (`artcraft-open`, `artcraft-call`,
//! `artcraft-list` — list which of the 17 apps are installed; open and
//! call need the app installed, and forward calls to its own MCP server).
//!
//! The server is local only by default: it never listens on a port. The
//! web tools fetch through the local `curl` binary, and the image/video
//! tools need an API key, from a CLI flag, the environment, or the saved
//! config (`forge-anything config set`). The image/video tools each take
//! their key (`--image-api-key` / `FORGE_IMAGE_API_KEY`, `--video-api-key`
//! / `FORGE_VIDEO_API_KEY`), an optional base URL (`--image-api-base` /
//! `FORGE_IMAGE_API_BASE`, `--video-api-base` / `FORGE_VIDEO_API_BASE`,
//! default `https://api.openai.com/v1`), and an optional model
//! (`--image-model` / `FORGE_IMAGE_MODEL`, default `dall-e-3`,
//! `--video-model` / `FORGE_VIDEO_MODEL`, default `sora-2`); a flag
//! beats the matching environment variable, the variable beats the
//! saved config, and without a key they return a clear error naming
//! what is missing. See `docs/MCP.md` for where to set them.
//! internet for any user through their own Cloudflare account; see
//! `docs/DEPLOY.md`.
//!
//! The `.agents/` content is resolved in layers
//! (`forge-scaffold::source::resolve_layers`): the repo scope is the
//! nearest directory walking up from the cwd, then from the executable
//! directory, that carries a `.agents/skills`, `.agents/agents`, or
//! `.agents/commands` directory; the user scope is `~/.agents`; the
//! last layer is the copy built into the binary (extracted once to a
//! cache dir), so the server serves the full library from any working
//! directory. A name in an earlier layer wins over the same name in a
//! later one. The scaffold tool still needs one Forge source checkout,
//! resolved the strict way (`forge-scaffold::source::resolve`: explicit
//! `--source`, `FORGE_SOURCE`, walk up from the cwd, walk up from the
//! executable directory; a source has
//! `.agents/skills/using-forge-anything/SKILL.md` and
//! `.agents/agents/forge-ceo/SOUL.md`). Only when the embedded copy
//! cannot be extracted does the server still answer
//! `initialize`/`ping`/`tools/list` with every tool that needs the
//! layers returning a clear error instead of crashing or inventing
//! content.

use crate::json::{self, Json};
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::page::{Page, ScreenshotParams};
use forge_scaffold::{scaffold as rs_scaffold, source as rs_source};
use futures::StreamExt;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

const SERVER_NAME: &str = "forge-anything";
const PROTOCOL_VERSION: &str = "2025-06-18";

/// Run the MCP server. Stdio by default; `--http` serves the same
/// JSON-RPC over HTTP on `--host` (default 127.0.0.1) and `--port`
/// (default 8931). HTTP mode always needs a bearer token: `--auth-token`,
/// the `FORGE_MCP_TOKEN` environment variable, or the saved file
/// `~/.config/forge-anything/mcp-token` — when there is none at all the
/// CLI generates one and saves it, so the operator never makes a token
/// by hand. `--public-url <url>`
/// is the base URL the OAuth metadata advertises (what `deploy`
/// passes); without it the base is derived from each request's Host
/// header. `--source <dir>` pins the source checkout; `--help` prints
/// usage.
/// The directory the server runs from when no project scope was
/// found: the Forge workdir. `Ok(None)` when a repo scope exists (the
/// server keeps the project directory); `Err` when the home dir
/// cannot be resolved (the caller reports it and the server keeps its
/// launch directory).
fn workdir_fallback(repo: &Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    Ok(workdir_fallback_for(repo, &crate::service::workdir()?))
}

/// The move decision for an explicit workdir: `Some(workdir)` when no
/// repo scope was found, `None` when a repo exists. Split out so
/// tests can pass a scratch dir instead of reading the real `$HOME`.
fn workdir_fallback_for(repo: &Option<PathBuf>, workdir: &Path) -> Option<PathBuf> {
    if repo.is_some() {
        return None;
    }
    Some(workdir.to_path_buf())
}

pub fn run(args: &[String]) -> ExitCode {
    let mut source_arg: Option<PathBuf> = None;
    let mut http = false;
    let mut host = "127.0.0.1".to_string();
    let mut port: u16 = crate::http::DEFAULT_PORT;
    let mut token_arg: Option<String> = None;
    let mut public_url: Option<String> = None;
    let mut policy_arg: Option<PathBuf> = None;
    let mut public_flag = false;
    let mut media = MediaConfig::default();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{MCP_HELP}");
                return ExitCode::from(0);
            }
            "--http" => http = true,
            "--public" => public_flag = true,
            "--policy" => {
                i += 1;
                match args.get(i) {
                    Some(v) => policy_arg = Some(PathBuf::from(v)),
                    None => {
                        eprintln!("forge-anything mcp: --policy needs a value (see --help)");
                        return ExitCode::from(1);
                    }
                }
            }
            "--source" => {
                i += 1;
                match args.get(i) {
                    Some(v) => source_arg = Some(PathBuf::from(v)),
                    None => {
                        eprintln!("forge-anything mcp: --source needs a value (see --help)");
                        return ExitCode::from(1);
                    }
                }
            }
            "--port" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<u16>().ok()) {
                    Some(p) => port = p,
                    None => {
                        eprintln!("forge-anything mcp: --port needs a port number (see --help)");
                        return ExitCode::from(1);
                    }
                }
            }
            "--host" => {
                i += 1;
                match args.get(i) {
                    Some(v) => host = v.clone(),
                    None => {
                        eprintln!("forge-anything mcp: --host needs a value (see --help)");
                        return ExitCode::from(1);
                    }
                }
            }
            "--auth-token" => {
                i += 1;
                match args.get(i) {
                    Some(v) => token_arg = Some(v.clone()),
                    None => {
                        eprintln!("forge-anything mcp: --auth-token needs a value (see --help)");
                        return ExitCode::from(1);
                    }
                }
            }
            "--public-url" => {
                i += 1;
                match args.get(i) {
                    Some(v) => public_url = Some(v.clone()),
                    None => {
                        eprintln!("forge-anything mcp: --public-url needs a value (see --help)");
                        return ExitCode::from(1);
                    }
                }
            }
            "--image-api-key" | "--image-api-base" | "--image-model" | "--video-api-key"
            | "--video-api-base" | "--video-model" | "--web-api-key" | "--web-api-base"
            | "--web-search-model" | "--web-fetch-model" => {
                // The image/video media flags: a flag beats the matching
                // environment variable, which beats the saved config
                // (`forge-anything config set`); without any of them,
                // the tools fall back to the documented defaults (and
                // report not configured when the key is missing
                // entirely).
                let flag = arg.as_str();
                i += 1;
                match args.get(i) {
                    Some(v) => match flag {
                        "--image-api-key" => media.image_key = Some(v.clone()),
                        "--image-api-base" => media.image_base = Some(v.clone()),
                        "--image-model" => media.image_model = Some(v.clone()),
                        "--video-api-key" => media.video_key = Some(v.clone()),
                        "--video-api-base" => media.video_base = Some(v.clone()),
                        "--video-model" => media.video_model = Some(v.clone()),
                        "--web-api-key" => media.web_key = Some(v.clone()),
                        "--web-api-base" => media.web_base = Some(v.clone()),
                        "--web-search-model" => media.web_search_model = Some(v.clone()),
                        _ => media.web_fetch_model = Some(v.clone()),
                    },
                    None => {
                        eprintln!("forge-anything mcp: {flag} needs a value (see --help)");
                        return ExitCode::from(1);
                    }
                }
            }
            _ if arg.starts_with("--source=") => {
                source_arg = Some(PathBuf::from(arg.trim_start_matches("--source=")));
            }
            _ if arg.starts_with("--policy=") => {
                policy_arg = Some(PathBuf::from(arg.trim_start_matches("--policy=")));
            }
            _ if arg.starts_with("--port=") => {
                match arg.trim_start_matches("--port=").parse::<u16>() {
                    Ok(p) => port = p,
                    Err(_) => {
                        eprintln!("forge-anything mcp: --port needs a port number (see --help)");
                        return ExitCode::from(1);
                    }
                }
            }
            _ if arg.starts_with("--host=") => {
                host = arg.trim_start_matches("--host=").to_string();
            }
            _ if arg.starts_with("--auth-token=") => {
                token_arg = Some(arg.trim_start_matches("--auth-token=").to_string());
            }
            _ if arg.starts_with("--public-url=") => {
                public_url = Some(arg.trim_start_matches("--public-url=").to_string());
            }
            _ if arg.starts_with("--image-api-key=") => {
                media.image_key = Some(arg.trim_start_matches("--image-api-key=").to_string());
            }
            _ if arg.starts_with("--image-api-base=") => {
                media.image_base = Some(arg.trim_start_matches("--image-api-base=").to_string());
            }
            _ if arg.starts_with("--image-model=") => {
                media.image_model = Some(arg.trim_start_matches("--image-model=").to_string());
            }
            _ if arg.starts_with("--video-api-key=") => {
                media.video_key = Some(arg.trim_start_matches("--video-api-key=").to_string());
            }
            _ if arg.starts_with("--video-api-base=") => {
                media.video_base = Some(arg.trim_start_matches("--video-api-base=").to_string());
            }
            _ if arg.starts_with("--video-model=") => {
                media.video_model = Some(arg.trim_start_matches("--video-model=").to_string());
            }
            _ if arg.starts_with("--web-api-key=") => {
                media.web_key = Some(arg.trim_start_matches("--web-api-key=").to_string());
            }
            _ if arg.starts_with("--web-api-base=") => {
                media.web_base = Some(arg.trim_start_matches("--web-api-base=").to_string());
            }
            _ if arg.starts_with("--web-search-model=") => {
                media.web_search_model =
                    Some(arg.trim_start_matches("--web-search-model=").to_string());
            }
            _ if arg.starts_with("--web-fetch-model=") => {
                media.web_fetch_model =
                    Some(arg.trim_start_matches("--web-fetch-model=").to_string());
            }
            _ => {
                eprintln!("forge-anything mcp: unknown option '{arg}' (see --help)");
                return ExitCode::from(1);
            }
        }
        i += 1;
    }

    // The saved settings (`forge-anything config set`) are the last
    // layer: a flag beats the matching variable, the variable beats
    // the saved config. A missing config file just means no saved
    // settings; the server starts fine without it.
    media.config = crate::config::load();

    // Resolve the .agents/ read layers once. The server never fails to
    // start for a missing source: the layers fall back to the user scope
    // and the copy built into the binary, and tools report a missing
    // item as an error instead.
    let layers = rs_source::resolve_layers(source_arg.as_deref());
    rs_source::ensure_workdir(&layers.forge_home, layers.bundle.as_deref());

    // No project scope found — the home directory is never a repo
    // scope, so a server started from $HOME would otherwise run every
    // working-directory tool (company import, glob, grep, execute,
    // memory, plan, artcraft) loose in the home root. Run from the
    // Forge workdir instead, so the whole server works under
    // ~/forge-anything. A found repo keeps its own directory, and an
    // explicit --source wins by the same rule. A failure to resolve,
    // create, or enter the workdir is reported loudly and the server
    // stays in its launch directory rather than failing to start.
    match workdir_fallback(&layers.repo) {
        Ok(Some(dir)) => match std::fs::create_dir_all(&dir) {
            Ok(()) => {
                if let Err(e) = std::env::set_current_dir(&dir) {
                    eprintln!(
                        "forge-anything mcp: cannot move to the workdir {}: {e}; staying in the launch directory",
                        dir.display()
                    );
                }
            }
            Err(e) => {
                eprintln!(
                    "forge-anything mcp: cannot create the workdir {}: {e}; staying in the launch directory",
                    dir.display()
                );
            }
        },
        Ok(None) => {}
        Err(e) => {
            eprintln!(
                "forge-anything mcp: cannot resolve the workdir: {e}; staying in the launch directory"
            );
        }
    }

    // Public mode is reported by the security tool but decides no
    // defaults: policy is opt-in through the policy file, and every
    // tool is allowed without one. It is `--public`, or a public URL
    // being advertised (what `deploy` passes), or HTTP bound to a
    // non-loopback address.
    let public = public_flag || public_url.is_some() || (http && !is_loopback_host(&host));
    let (policy, policy_warnings) =
        match crate::security::Policy::load(policy_arg.as_deref(), public) {
            Ok(loaded) => loaded,
            Err(e) => {
                eprintln!("forge-anything mcp: {e}");
                return ExitCode::from(1);
            }
        };
    for warning in &policy_warnings {
        eprintln!("forge-anything mcp: {warning}");
    }

    // HTTP mode always needs a bearer token: the tools can read and
    // write files and run shell commands, so an unauthenticated
    // endpoint would hand the machine to anyone who reaches it.
    // The token comes from --auth-token, FORGE_MCP_TOKEN, or the
    // saved file; when there is none at all the CLI generates one
    // and saves it, so the operator never makes a token by hand.
    // The token is resolved before the server is built so the
    // security layer can redact its exact value from tool output.
    let mut token: Option<String> = None;
    if http {
        token = Some(
            match token_arg
                .or_else(|| std::env::var("FORGE_MCP_TOKEN").ok())
                .filter(|t| !t.trim().is_empty())
            {
                Some(t) => t,
                None => match crate::token::mcp_token_path()
                    .and_then(|p| crate::token::load_or_generate_token(&p))
                {
                    Ok((t, generated)) => {
                        if generated {
                            if let Ok(p) = crate::token::mcp_token_path() {
                                eprintln!(
                                    "forge-anything mcp: generated a bearer token, saved in {}:",
                                    p.display()
                                );
                                eprintln!("{t}");
                            }
                        } else if let Ok(p) = crate::token::mcp_token_path() {
                            eprintln!(
                                "forge-anything mcp: using the saved bearer token in {}",
                                p.display()
                            );
                        }
                        t
                    }
                    Err(e) => {
                        eprintln!("forge-anything mcp: cannot get a bearer token: {e}");
                        return ExitCode::from(1);
                    }
                },
            },
        );
    }
    let security =
        crate::security::Security::new(policy, crate::token::config_dir().ok(), token.clone());
    spawn_scheduler(&layers.forge_home, &security.policy);
    let server = Server::with_security(layers, media, security);
    if http {
        let token = token.expect("HTTP mode resolves a token above");
        return crate::http::serve_http(
            std::sync::Arc::new(server),
            &host,
            port,
            &token,
            public_url.as_deref(),
        );
    }
    server.serve();
    ExitCode::from(0)
}

/// A loopback listen address: HTTP bound here is local mode, not public.
fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "::1" | "[::1]" | "localhost")
}

impl Server {
    /// Test-only constructor: the production path (`run`) loads the
    /// policy and builds through `with_security`.
    #[cfg(test)]
    pub(crate) fn new(layers: rs_source::Layers, media: MediaConfig) -> Self {
        Self::with_security(layers, media, crate::security::Security::default_local())
    }

    pub(crate) fn with_security(
        layers: rs_source::Layers,
        media: MediaConfig,
        security: crate::security::Security,
    ) -> Self {
        Server {
            layers,
            media,
            security,
            state: Arc::new(Mutex::new(State::default())),
        }
    }
}

pub(crate) struct Server {
    layers: rs_source::Layers,
    media: MediaConfig,
    security: crate::security::Security,
    state: Arc<Mutex<State>>,
}

/// The image/video media configuration: the CLI flags for
/// `image-generate` and `video-generate`, one per setting. A flag beats
/// the matching environment variable; the variable beats the saved
/// config (`forge-anything config set`); without any of them, the
/// tools fall back to the documented defaults (and report not
/// configured when the key is missing entirely).
#[derive(Debug, Default, Clone)]
pub(crate) struct MediaConfig {
    pub image_key: Option<String>,
    pub image_base: Option<String>,
    pub image_model: Option<String>,
    pub video_key: Option<String>,
    pub video_base: Option<String>,
    pub video_model: Option<String>,
    pub web_key: Option<String>,
    pub web_base: Option<String>,
    pub web_search_model: Option<String>,
    pub web_fetch_model: Option<String>,
    /// The saved settings from `~/.config/forge-anything/config.env`,
    /// keyed by environment variable name; empty when no config file
    /// exists. Loaded once in `run()`, never re-read per call.
    pub config: std::collections::HashMap<String, String>,
}

impl MediaConfig {
    fn key(
        &self,
        flag: &Option<String>,
        flag_name: &str,
        env_name: &str,
        tool: &str,
    ) -> Result<String, String> {
        match crate::config::resolve(flag, env_name, &self.config) {
            Some(k) => Ok(k),
            None => Err(format!(
                "{tool} needs an API key: --{flag_name}, {env_name} in the environment, or forge-anything config set {flag_name} <key>"
            )),
        }
    }

    fn value(&self, flag: &Option<String>, env_name: &str, default: &str) -> String {
        crate::config::resolve(flag, env_name, &self.config).unwrap_or_else(|| default.to_string())
    }

    pub(crate) fn image_key(&self) -> Result<String, String> {
        self.key(
            &self.image_key,
            "image-api-key",
            "FORGE_IMAGE_API_KEY",
            "image-generate",
        )
    }

    pub(crate) fn image_base(&self) -> String {
        strip_endpoint(
            &self.value(
                &self.image_base,
                "FORGE_IMAGE_API_BASE",
                "https://api.openai.com/v1",
            ),
            "images/generations",
        )
    }

    pub(crate) fn image_model(&self) -> String {
        self.value(&self.image_model, "FORGE_IMAGE_MODEL", "dall-e-3")
    }

    pub(crate) fn video_key(&self) -> Result<String, String> {
        self.key(
            &self.video_key,
            "video-api-key",
            "FORGE_VIDEO_API_KEY",
            "video-generate",
        )
    }

    pub(crate) fn video_base(&self) -> String {
        strip_endpoint(
            &self.value(
                &self.video_base,
                "FORGE_VIDEO_API_BASE",
                "https://api.openai.com/v1",
            ),
            "videos",
        )
    }

    pub(crate) fn video_model(&self) -> String {
        self.value(&self.video_model, "FORGE_VIDEO_MODEL", "sora-2")
    }

    /// The optional OpenAI-compatible web endpoint base for
    /// `websearch`/`webfetch` (`{base}/search`, `{base}/web/fetch`).
    /// Unset means the built-in paths: engine fallback scraping for
    /// search, a direct fetch for webfetch.
    pub(crate) fn web_base(&self) -> Option<String> {
        crate::config::resolve(&self.web_base, "FORGE_WEB_API_BASE", &self.config)
            .map(|b| b.trim_end_matches('/').to_string())
    }

    /// The bearer key for the web endpoint, when one is set. Optional:
    /// a local gateway may need no key at all.
    pub(crate) fn web_key(&self) -> Option<String> {
        crate::config::resolve(&self.web_key, "FORGE_WEB_API_KEY", &self.config)
    }

    /// The model/provider name the web endpoint's search route
    /// expects in the request body, when one is set. Gateways route
    /// by model (one provider for search, another for fetch), so the
    /// two are configured separately; unset sends no model field.
    pub(crate) fn web_search_model(&self) -> Option<String> {
        crate::config::resolve(
            &self.web_search_model,
            "FORGE_WEB_SEARCH_MODEL",
            &self.config,
        )
    }

    pub(crate) fn web_fetch_model(&self) -> Option<String> {
        crate::config::resolve(&self.web_fetch_model, "FORGE_WEB_FETCH_MODEL", &self.config)
    }
}

/// Mutable server state: the todo list, running shell tasks, background
/// jobs, the event log, the browser session, and the ArtCraft app
/// sessions. Held behind one mutex; no thread ever holds it while
/// waiting on a child process or on browser work — the browser tools
/// clone the session out, drop the lock, then run, and the ArtCraft
/// tools hold one per-app session mutex instead.
struct State {
    todos: Vec<TodoItem>,
    next_todo: u64,
    tasks: HashMap<u64, TaskState>,
    next_task: u64,
    jobs: HashMap<u64, JobState>,
    next_job: u64,
    events: Vec<String>,
    session_id: String,
    snapshots: HashMap<Option<String>, String>,
    started: Instant,
    browser: Option<BrowserSession>,
    artcraft: HashMap<(String, bool, String), Arc<Mutex<ArtcraftSession>>>,
    computer: Option<Arc<Mutex<ArtcraftSession>>>,
    computer_label: Option<String>,
    /// Portal session object paths that existed before the
    /// current driver spawned. end_session verifies the
    /// sessions created during the run are gone, without
    /// blaming the run for another app's session (a Brave
    /// portal session was misread as a Forge leftover live).
    computer_portal_before: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        State {
            todos: Vec::new(),
            next_todo: 1,
            tasks: HashMap::new(),
            next_task: 1,
            jobs: HashMap::new(),
            next_job: 1,
            events: Vec::new(),
            session_id: format!(
                "s{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            ),
            snapshots: HashMap::new(),
            started: Instant::now(),
            browser: None,
            artcraft: HashMap::new(),
            computer: None,
            computer_label: None,
            computer_portal_before: Vec::new(),
        }
    }
}

/// One browser session per MCP server process, one page. Two
/// engines: the Chromium family (Chrome/Chromium/Brave) driven over
/// CDP through chromiumoxide, and the Firefox family driven over
/// WebDriver BiDi. The headless setting it launched with rides along
/// (a new `browser-open` reuses the page only when it matches).
enum BrowserSession {
    Chrome {
        browser: Browser,
        page: Option<Page>,
        headless: bool,
    },
    Firefox(Box<FirefoxSession>),
}

impl BrowserSession {
    fn headless(&self) -> bool {
        match self {
            BrowserSession::Chrome { headless, .. } => *headless,
            BrowserSession::Firefox(ff) => ff.headless,
        }
    }

    fn has_page(&self) -> bool {
        match self {
            BrowserSession::Chrome { page, .. } => page.is_some(),
            BrowserSession::Firefox(ff) => ff.context.is_some(),
        }
    }
}

/// A Firefox-family session: the launched process (isolated profile),
/// the BiDi websocket, and the one browsing context. The socket sits
/// behind a tokio mutex so tool calls can clone the handle out of the
/// server state lock, like the Chrome page clone.
struct FirefoxSession {
    child: Child,
    ws: Arc<tokio::sync::Mutex<FirefoxWs>>,
    context: Option<String>,
    headless: bool,
    next_id: Arc<std::sync::atomic::AtomicU64>,
}

type FirefoxWs = async_tungstenite::WebSocketStream<async_tungstenite::tokio::ConnectStream>;

/// The one shared tokio runtime the browser tools run on, built once
/// per process. The MCP server itself is synchronous, so every browser
/// tool drives its async chromiumoxide work through this runtime with
/// `block_on`; the runtime is never created per call.
static BROWSER_RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

fn browser_runtime() -> &'static tokio::runtime::Runtime {
    BROWSER_RT.get_or_init(|| {
        // Two workers are plenty for one browser session; the
        // default (one per core) lets a misbehaving CDP handler
        // task spread across every core of the machine.
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("browser tokio runtime starts")
    })
}

/// What a tool call returns: text, or (only `browser-screenshot` and
/// `artcraft-call`) a PNG as base64 image content plus the text.
enum ToolOutcome {
    Text(String),
    Image {
        text: String,
        base64_png: String,
    },
    /// Binary media with no dedicated MCP content block (video):
    /// returned as an embedded resource, base64 blob + mime type,
    /// so a remote client receives the file itself.
    Resource {
        text: String,
        uri: String,
        mime_type: String,
        base64: String,
    },
}

struct TodoItem {
    id: u64,
    text: String,
    done: bool,
}

enum TaskState {
    Running(Child),
    Done {
        code: Option<i32>,
        stdout: String,
        stderr: String,
    },
}

/// A background job: the same Running/Done shape as an async shell task,
/// plus the label, the command, the log file the child's output goes to,
/// and when it started. The log file (not the pipes) is what makes the
/// output readable while the job runs.
enum JobState {
    Running {
        child: Child,
        log: PathBuf,
        label: String,
        command: String,
        started: Instant,
    },
    Done {
        code: Option<i32>,
        log: PathBuf,
        label: String,
        command: String,
        started: Instant,
        ended: Instant,
    },
}

impl JobState {
    fn status(&self) -> String {
        match self {
            JobState::Running { .. } => "running".to_string(),
            JobState::Done { code, .. } => match code {
                Some(c) => format!("done (exit {c})"),
                None => "done (signal)".to_string(),
            },
        }
    }

    fn log(&self) -> &Path {
        match self {
            JobState::Running { log, .. } | JobState::Done { log, .. } => log,
        }
    }

    fn label(&self) -> &str {
        match self {
            JobState::Running { label, .. } | JobState::Done { label, .. } => label,
        }
    }

    fn command(&self) -> &str {
        match self {
            JobState::Running { command, .. } | JobState::Done { command, .. } => command,
        }
    }

    fn elapsed_secs(&self) -> u64 {
        match self {
            JobState::Running { started, .. } => started.elapsed().as_secs(),
            // A finished job reports how long it ran, not how long ago
            // it started: wall-clock time since start would keep growing
            // after the job is done.
            JobState::Done { started, ended, .. } => ended.duration_since(*started).as_secs(),
        }
    }
}

/// Truncate a string for one-line display (80 chars, with `...`).
fn trunc80(s: &str) -> String {
    if s.chars().count() > 80 {
        format!("{}...", s.chars().take(77).collect::<String>())
    } else {
        s.to_string()
    }
}

/// Read only the last `tail` lines of a file, scanning backwards in
/// 8 KiB chunks instead of loading the whole file: a job log is
/// unbounded in v1, so a long job's log could otherwise be megabytes.
/// The cut lands just after a newline (or at the start of the file),
/// so lines come back whole.
fn read_last_lines(path: &Path, tail: usize) -> Result<String, String> {
    if tail == 0 {
        return Ok(String::new());
    }
    let err = |e: std::io::Error| format!("cannot read job log '{}': {e}", path.display());
    let mut file = fs::File::open(path).map_err(err)?;
    let len = file.metadata().map_err(err)?.len();
    // Keep scanning while the buffer holds no more than `tail`
    // newlines: one extra newline, so a trailing newline does not eat
    // a line. The buffer is a contiguous suffix of the file.
    let mut buf: Vec<u8> = Vec::new();
    let mut pos = len;
    while pos > 0 && buf.iter().filter(|b| **b == b'\n').count() <= tail {
        let chunk = pos.min(8192);
        pos -= chunk;
        file.seek(std::io::SeekFrom::Start(pos)).map_err(err)?;
        let mut part = vec![0u8; chunk as usize];
        file.read_exact(&mut part).map_err(err)?;
        part.extend_from_slice(&buf);
        buf = part;
    }
    let text = String::from_utf8_lossy(&buf);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(tail);
    Ok(lines[start..].join("\n"))
}

/// Maximum jobs kept in the registry. Past this, starting a job evicts
/// the oldest finished one (its log file stays on disk); running jobs
/// are never evicted.
const MAX_JOBS: usize = 100;

/// The directory background-job log files live in: `logs/jobs/`
/// under the Forge workdir, per the workdir layout rule. Job logs
/// are log files, so they land in `logs/`, never the temp dir, the
/// workdir root, or the user's home.
fn jobs_dir(forge_home: &Path) -> PathBuf {
    rs_source::workdir_subdir(forge_home, "logs").join("jobs")
}

/// Deterministic readiness conditions for `start-job`: every given
/// condition must hold, then `settle_ms` passes, before the call
/// returns ready. Bounded by `timeout_secs`; a process that exits
/// first fails fast instead of burning the whole timeout.
struct WaitSpec {
    regex: Option<regex::Regex>,
    port: Option<u16>,
    settle_ms: u64,
    timeout_secs: u64,
}

impl WaitSpec {
    fn active(&self) -> bool {
        self.regex.is_some() || self.port.is_some() || self.settle_ms > 0
    }
}

fn parse_wait_spec(args: &Json) -> Result<WaitSpec, String> {
    let regex = match arg_str(args, "wait_for_regex") {
        Some(pattern) => Some(
            regex::Regex::new(&pattern)
                .map_err(|e| format!("wait_for_regex is not a valid regular expression: {e}"))?,
        ),
        None => None,
    };
    let port = match arg_i64(args, "wait_for_port") {
        Some(p) if (1..=65535).contains(&p) => Some(p as u16),
        Some(p) => return Err(format!("wait_for_port {p} is not a TCP port (1-65535)")),
        None => None,
    };
    Ok(WaitSpec {
        regex,
        port,
        settle_ms: arg_i64(args, "settle_ms").unwrap_or(0).clamp(0, 60_000) as u64,
        timeout_secs: arg_i64(args, "wait_timeout").unwrap_or(30).clamp(1, 300) as u64,
    })
}

/// One poll of the wait conditions.
enum WaitPoll {
    /// All conditions hold.
    Ready,
    /// Not yet; keep waiting.
    Pending,
    /// The process exited before the conditions held (exit code).
    Exited(Option<i32>),
}

enum WaitOutcome {
    Ready,
    Exited(Option<i32>),
    TimedOut,
}

/// The wait loop, with the poll injected so it is unit-testable
/// without a real process. Polls every 50 ms until ready, exited, or
/// the deadline passes; on ready, `settle_ms` passes and one last
/// poll confirms the process did not die during the settle.
fn wait_until<F: FnMut() -> WaitPoll>(spec: &WaitSpec, mut poll: F) -> WaitOutcome {
    let deadline = Instant::now() + Duration::from_secs(spec.timeout_secs);
    loop {
        match poll() {
            WaitPoll::Ready => {
                if spec.settle_ms > 0 {
                    std::thread::sleep(Duration::from_millis(spec.settle_ms));
                    if let WaitPoll::Exited(code) = poll() {
                        return WaitOutcome::Exited(code);
                    }
                }
                return WaitOutcome::Ready;
            }
            WaitPoll::Exited(code) => return WaitOutcome::Exited(code),
            WaitPoll::Pending => {
                if Instant::now() >= deadline {
                    return WaitOutcome::TimedOut;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// Is something accepting TCP connections on 127.0.0.1:`port`?
fn port_open(port: u16) -> bool {
    use std::net::{SocketAddr, TcpStream};
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok()
}

/// Outline entries (headings, declarations) outside `lines[start..end]`,
/// capped so a huge file cannot flood the response.
fn outline_outside(lines: &[&str], start: usize, end: usize) -> String {
    const MAX_ENTRIES: usize = 50;
    let mut entries: Vec<String> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if (start..end).contains(&i) {
            continue;
        }
        let trimmed = line.trim();
        let is_heading = trimmed.starts_with('#')
            && trimmed.chars().nth(1).is_some_and(|c| c == '#' || c == ' ');
        let is_decl = [
            "fn ",
            "pub fn ",
            "async fn ",
            "pub async fn ",
            "struct ",
            "pub struct ",
            "enum ",
            "pub enum ",
            "trait ",
            "pub trait ",
            "impl ",
            "class ",
            "def ",
            "function ",
            "const ",
            "pub const ",
            "interface ",
            "type ",
        ]
        .iter()
        .any(|kw| trimmed.starts_with(kw));
        if is_heading || is_decl {
            let text: String = trimmed.chars().take(100).collect();
            entries.push(format!("{}: {text}", i + 1));
            if entries.len() >= MAX_ENTRIES {
                entries.push("... (outline capped)".to_string());
                break;
            }
        }
    }
    entries.join("\n")
}

/// Shape one output stream: when it is large, keep the error and
/// stack lines plus the tail instead of a blind head cut, which is
/// where the actual failure usually hides. Small output is returned
/// unchanged (None).
fn shape_output(text: &str) -> Option<String> {
    const MAX_CHARS: usize = 12_000;
    const MAX_LINES: usize = 200;
    let lines: Vec<&str> = text.lines().collect();
    if text.len() <= MAX_CHARS && lines.len() <= MAX_LINES {
        return None;
    }
    let is_error = |line: &str| {
        let lower = line.to_ascii_lowercase();
        ["error", "panic", "fail", "exception", "traceback", "fatal"]
            .iter()
            .any(|kw| lower.contains(kw))
            || line.trim_start().starts_with("at ")
            || line.contains("--> ")
            || line.trim_start().starts_with("File \"")
    };
    let mut kept: Vec<String> = Vec::new();
    let error_lines: Vec<&&str> = lines.iter().filter(|l| is_error(l)).take(40).collect();
    if !error_lines.is_empty() {
        kept.push(format!(
            "--- error and stack lines ({} shown) ---",
            error_lines.len()
        ));
        kept.extend(error_lines.iter().map(|l| l.chars().take(300).collect()));
    }
    let tail_start = lines.len().saturating_sub(40);
    kept.push(format!(
        "--- last {} of {} lines ---",
        lines.len() - tail_start,
        lines.len()
    ));
    kept.extend(
        lines[tail_start..]
            .iter()
            .map(|l| l.chars().take(300).collect::<String>()),
    );
    Some(kept.join("\n"))
}

impl Server {
    fn serve(&self) {
        let stdin = std::io::stdin();
        let mut reader = BufReader::new(stdin.lock());
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break, // EOF: the client went away.
                Ok(_) => {}
                Err(e) => {
                    eprintln!("forge-anything mcp: error reading stdin: {e}");
                    break;
                }
            }
            let text = line.trim();
            if text.is_empty() {
                continue;
            }
            if let Some(response) = self.handle(text) {
                let _ = writeln!(out, "{}", response.to_string_compact());
                let _ = out.flush();
            }
        }
    }

    /// Handle one JSON-RPC message. Returns the response, or `None` for
    /// notifications (which never get a reply). Shared by the stdio loop
    /// and the HTTP transport.
    pub(crate) fn handle(&self, text: &str) -> Option<Json> {
        let request = match json::parse(text) {
            Ok(v) => v,
            Err(e) => {
                return Some(error_response(
                    &Json::Null,
                    -32700,
                    &format!("parse error: {e}"),
                ));
            }
        };
        let method = match request.get("method").and_then(Json::as_str) {
            Some(m) => m.to_string(),
            None => {
                return Some(error_response(
                    &id_of(&request),
                    -32600,
                    "invalid request: missing method",
                ));
            }
        };
        let id = id_of(&request);
        let has_id = request.get("id").is_some_and(|v| *v != Json::Null);

        // Notifications never get a reply, even unknown ones.
        if method.starts_with("notifications/") || !has_id {
            if method.starts_with("notifications/") {
                return None;
            }
            // A method call without an id is a notification by definition.
            return None;
        }

        match method.as_str() {
            "initialize" => Some(result_response(
                &id,
                json::obj(vec![
                    ("protocolVersion", Json::Str(PROTOCOL_VERSION.to_string())),
                    (
                        "capabilities",
                        json::obj(vec![("tools", json::obj(vec![]))]),
                    ),
                    (
                        "serverInfo",
                        json::obj(vec![
                            ("name", Json::Str(SERVER_NAME.to_string())),
                            ("version", Json::Str(crate::version::version())),
                        ]),
                    ),
                ]),
            )),
            "ping" => Some(result_response(&id, json::obj(vec![]))),
            "tools/list" => Some(result_response(
                &id,
                json::obj(vec![("tools", tools_list())]),
            )),
            "tools/call" => Some(self.handle_tools_call(&id, request.get("params"))),
            _ => Some(error_response(
                &id,
                -32601,
                &format!("method not found: {method}"),
            )),
        }
    }

    fn handle_tools_call(&self, id: &Json, params: Option<&Json>) -> Json {
        let Some(params) = params else {
            return error_response(id, -32602, "tools/call needs params");
        };
        let Some(name) = params.get("name").and_then(Json::as_str) else {
            return error_response(id, -32602, "tools/call needs params.name (string)");
        };
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or(Json::Obj(vec![]));
        if !matches!(args, Json::Obj(_)) {
            return error_response(id, -32602, "tools/call arguments must be an object");
        }
        let outcome = self.call_tool_outcome(name, &args);
        self.log_event(name, outcome.is_ok());
        // Persist the call (issue #247): name, full arguments,
        // result text, session id. Best effort: a store failure
        // never fails the tool call.
        {
            let result_text = match &outcome {
                Ok(ToolOutcome::Text(text)) => text.clone(),
                Ok(ToolOutcome::Image { text, .. }) => text.clone(),
                Ok(ToolOutcome::Resource { text, .. }) => text.clone(),
                Err(message) => message.clone(),
            };
            let session_id = self
                .state
                .lock()
                .map(|state| state.session_id.clone())
                .unwrap_or_default();
            let _ = crate::session_store::record(
                &session_id,
                name,
                &args.to_string_compact(),
                &self.security.redact(&result_text),
            );
        }
        result_response(id, self.tool_result(outcome))
    }

    /// Append one line to the event log (kept to the last 500 entries).
    fn log_event(&self, name: &str, ok: bool) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state
            .events
            .push(format!("{}: {}", name, if ok { "ok" } else { "error" }));
        if state.events.len() > 500 {
            let excess = state.events.len() - 500;
            state.events.drain(..excess);
        }
    }

    /// Dispatch one tool call by name, through the security layer.
    /// `execute` calls this too, one level deep (a nested `execute` is
    /// rejected), so nested calls are gated one by one. The `security`
    /// tool is the control plane: it always runs, and it is exempt
    /// from the rate limit, so the operator can always reach approvals
    /// and undo. An unknown tool skips the gate and errors in the
    /// dispatch, as before.
    fn call_tool(&self, name: &str, args: &Json) -> Result<String, String> {
        if name == "security" {
            return self.tool_security(args);
        }
        self.gate(name, args)?;
        self.dispatch_tool(name, args)
    }

    /// The security gate, shared by `call_tool` and `call_tool_outcome`
    /// (so `browser-screenshot`, which needs the image outcome, is gated
    /// the same way as every other tool). Returns Ok to proceed with the
    /// call. `deny` refuses at once; `ask` queues the call — counting
    /// rate quota once, at queue time — and refuses with the approval
    /// id; `allow` rate-checks and proceeds. The approve replay calls
    /// `dispatch_tool` directly, so it is not gated (and not counted)
    /// again: the call already counted when it was queued.
    fn gate(&self, name: &str, args: &Json) -> Result<(), String> {
        if !is_known_tool(name) {
            return Ok(());
        }
        match self.security.policy.verdict(name) {
            crate::security::Verdict::Deny => Err(format!(
                "{name} is denied by policy ({})",
                self.security.policy.verdict_source(name)
            )),
            crate::security::Verdict::Ask => {
                // A queued call counts once, at queue time: without this
                // check a flood of ask-gated mutations would bypass the
                // per-tool rate limit entirely.
                self.security.rate.check(name)?;
                let id = self.security.approvals.queue(name, args)?;
                Err(format!(
                    "approval required: {name} is ask-gated by policy ({}); queued as approval #{id} — approve it with the security tool (op approve, id {id})",
                    self.security.policy.verdict_source(name)
                ))
            }
            crate::security::Verdict::Allow => self.security.rate.check(name),
        }
    }

    /// The ungated dispatch: one match arm per tool. The approve
    /// replay calls this directly (after re-checking the policy is not
    /// `deny`), so an approved call runs exactly once, with snapshots
    /// and redaction still applied — but a nested call inside an
    /// approved `execute` still goes through `call_tool`, so an
    /// approved batch cannot smuggle a denied tool.
    fn dispatch_tool(&self, name: &str, args: &Json) -> Result<String, String> {
        match name {
            "list_skills" => self.list_skills(),
            "read_skill" => self.read_skill(arg_str(args, "name")),
            "read_command" => self.read_command(arg_str(args, "name")),
            "scaffold" => self.tool_scaffold(args),
            "company_import" => self.tool_company_import(args),
            "list_companies" => self.tool_list_companies(args),
            "read_company" => self.tool_read_company(args),
            "read" => self.tool_read(args),
            "write" => self.tool_write(args),
            "edit" => self.tool_edit(args),
            "patch" => self.tool_patch(args),
            "glob" => self.tool_glob(args),
            "grep" => self.tool_grep(args),
            "file-diff" => self.tool_file_diff(args),
            "shell" => self.tool_shell(args),
            "session-interrupt" => self.tool_session_interrupt(args),
            "task-status" => self.tool_task_status(args),
            "start-job" => self.tool_start_job(args),
            "get-job-output" => self.tool_get_job_output(args),
            "list-jobs" => self.tool_list_jobs(args),
            "stop-job" => self.tool_stop_job(args),
            "webfetch" => self.tool_webfetch(args),
            "websearch" => self.tool_websearch(args),
            "image-generate" => self.tool_image_generate(args),
            "video-generate" => self.tool_video_generate(args),
            "browser-open" => self.tool_browser_open(args),
            "browser-click" => self.tool_browser_click(args),
            "browser-type" => self.tool_browser_type(args),
            "browser-read" => self.tool_browser_read(args),
            // `browser-screenshot` through `call_tool` returns the text
            // only (the saved file path); the image content needs the
            // `ToolOutcome` path, which `call_tool_outcome` uses. So
            // `execute` nesting a screenshot still works, as text.
            "browser-screenshot" => self.browser_screenshot_text(args),
            "browser-close" => self.tool_browser_close(args),
            "artcraft-open" => self.tool_artcraft_open(args),
            // `artcraft-call` through `call_tool` returns the text
            // only; an upstream image result needs the `ToolOutcome`
            // path, which `call_tool_outcome` uses. So `execute`
            // nesting a call still works, as text.
            "artcraft-call" => self.tool_artcraft_call(args),
            // `artcraft-list` returns text only, so it needs no
            // `call_tool_outcome` arm: `call_tool` covers it.
            "artcraft-list" => self.tool_artcraft_list(args),
            "computer-call" => self.tool_computer_call(args),
            "computer-list" => self.tool_computer_list(args),
            "video-render" => self.tool_video_render(args),
            "blender" => self.tool_blender(args),
            "mobbin" => self.tool_mobbin(args),
            "colab" => self.tool_colab(args),
            "notchfolk-call" => self.tool_notchfolk_call(args),
            "skill" => self.tool_skill(args),
            "subagent" => self.tool_subagent(args),
            "todo" => self.tool_todo(args),
            "question" => self.tool_question(args),
            "session-search" => self.tool_session_search(args),
            "memory-search" => self.tool_memory_search(args),
            "memory" => self.tool_memory(args),
            "memory-snapshot" => self.tool_memory_snapshot(args),
            "memory-reflect" => self.tool_memory_reflect(args),
            "binary-overview" => self.tool_binary_overview(args),
            "list-strings" => self.tool_list_strings(args),
            "analyze-javascript-application" => self.tool_analyze_javascript_application(args),
            "issue" => self.tool_issue(args),
            "notify" => self.tool_notify(args),
            "clipboard" => self.tool_clipboard(args),
            "desktop-screenshot" => self.desktop_screenshot_text(args),
            "packages" => self.tool_packages(args),
            "skill-create" => self.tool_skill_create(args),
            "skill-patch" => self.tool_skill_patch(args),
            "schedule" => self.tool_schedule(args),
            "skills-search" => self.tool_skills_search(args),
            "forge" => self.tool_forge(args),
            "mcp-events" => self.tool_mcp_events(args),
            "mcp-resource" => self.tool_mcp_resource(args),
            "artifact" => self.tool_artifact(args),
            "automation" => self.tool_automation(args),
            "machine" => self.tool_machine(args),
            "lsp" => self.tool_lsp(args),
            "plan" => self.tool_plan(args),
            "execute" => self.tool_execute(args),
            _ => Err(format!("unknown tool: {name}")),
        }
    }

    /// Dispatch one tool call by name, with the full outcome: most
    /// tools return text, but `browser-screenshot`, `image-generate`,
    /// and `artcraft-call` also return image content, and
    /// `video-generate` returns the video as an embedded resource,
    /// so a client on
    /// another machine receives the image itself, not only a path on
    /// the server's disk. `execute` uses `call_tool` directly and
    /// gets the text part of every tool.
    fn call_tool_outcome(&self, name: &str, args: &Json) -> Result<ToolOutcome, String> {
        if name == "browser-screenshot" {
            // Gated like every other tool (deny / ask / allow + rate
            // limit); only the outcome shape differs (image content).
            self.gate(name, args)?;
            return self.tool_browser_screenshot(args);
        }
        if name == "artcraft-call" {
            self.gate(name, args)?;
            return self.tool_artcraft_call_outcome(args);
        }
        if name == "computer-call" {
            self.gate(name, args)?;
            return self.tool_computer_call_outcome(args);
        }
        if name == "image-generate" {
            self.gate(name, args)?;
            return self.tool_image_generate_outcome(args);
        }
        if name == "video-generate" {
            self.gate(name, args)?;
            return self.tool_video_generate_outcome(args);
        }
        if name == "desktop-screenshot" {
            self.gate(name, args)?;
            return self.tool_desktop_screenshot(args);
        }
        self.call_tool(name, args).map(ToolOutcome::Text)
    }

    /// Wrap a tool outcome as a `tools/call` result: `content` with an
    /// `isError` flag on failure. (A tool-level failure is a result, not a
    /// JSON-RPC error, so the client can show the message.) An image
    /// outcome carries the PNG as `image` content first, then the text
    /// (the saved file path) as the fallback, the same shape as
    /// `image-generate`'s saved-path text. Both arms are redacted:
    /// secrets must not leak into agent context, logs, or chat
    /// transcripts through a tool result — success or error.
    fn tool_result(&self, outcome: Result<ToolOutcome, String>) -> Json {
        match outcome {
            Ok(ToolOutcome::Text(text)) => json::obj(vec![
                (
                    "content",
                    Json::Arr(vec![json::obj(vec![
                        ("type", Json::Str("text".to_string())),
                        ("text", Json::Str(self.security.redact(&text))),
                    ])]),
                ),
                ("isError", Json::Bool(false)),
            ]),
            Ok(ToolOutcome::Image { text, base64_png }) => json::obj(vec![
                (
                    "content",
                    Json::Arr(vec![
                        json::obj(vec![
                            ("type", Json::Str("image".to_string())),
                            ("data", Json::Str(base64_png)),
                            ("mimeType", Json::Str("image/png".to_string())),
                        ]),
                        json::obj(vec![
                            ("type", Json::Str("text".to_string())),
                            ("text", Json::Str(self.security.redact(&text))),
                        ]),
                    ]),
                ),
                ("isError", Json::Bool(false)),
            ]),
            Ok(ToolOutcome::Resource {
                text,
                uri,
                mime_type,
                base64,
            }) => json::obj(vec![
                (
                    "content",
                    Json::Arr(vec![
                        json::obj(vec![
                            ("type", Json::Str("resource".to_string())),
                            (
                                "resource",
                                json::obj(vec![
                                    ("uri", Json::Str(uri)),
                                    ("mimeType", Json::Str(mime_type)),
                                    ("blob", Json::Str(base64)),
                                ]),
                            ),
                        ]),
                        json::obj(vec![
                            ("type", Json::Str("text".to_string())),
                            ("text", Json::Str(self.security.redact(&text))),
                        ]),
                    ]),
                ),
                ("isError", Json::Bool(false)),
            ]),
            Err(message) => json::obj(vec![
                (
                    "content",
                    Json::Arr(vec![json::obj(vec![
                        ("type", Json::Str("text".to_string())),
                        ("text", Json::Str(self.security.redact(&message))),
                    ])]),
                ),
                ("isError", Json::Bool(true)),
            ]),
        }
    }

    /// The `.agents/<kind>` directories the server reads from, in
    /// priority order, for a not-found error. Empty when no layer
    /// carries that kind at all.
    fn layer_dirs_desc(&self, kind: &str) -> String {
        let dirs = self.layers.kind_dirs(kind);
        if dirs.is_empty() {
            format!(
                "no .agents/{kind}/ layer found (repo scope, ~/.agents, or the copy built into the binary)"
            )
        } else {
            dirs.iter()
                .map(|d| d.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    fn list_skills(&self) -> Result<String, String> {
        let mut skills = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for dir in self.layers.kind_dirs("skills") {
            let entries = read_dir_sorted(&dir)?;
            for entry in entries {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let skill_md = path.join("SKILL.md");
                if !skill_md.is_file() {
                    continue;
                }
                let text = fs::read_to_string(&skill_md)
                    .map_err(|e| format!("cannot read '{}': {e}", skill_md.display()))?;
                let (fm_name, fm_desc) = parse_frontmatter(&text);
                let name =
                    fm_name.unwrap_or_else(|| entry.file_name().to_string_lossy().into_owned());
                let description = fm_desc.unwrap_or_default();
                // A name in an earlier layer wins: the repo scope
                // overrides the user scope, which overrides the bundle.
                if seen.contains(&name) {
                    continue;
                }
                seen.push(name.clone());
                skills.push(json::obj(vec![
                    ("name", Json::Str(name)),
                    ("description", Json::Str(description)),
                ]));
            }
        }
        Ok(Json::Arr(skills).to_string_compact())
    }

    fn read_skill(&self, name: Option<String>) -> Result<String, String> {
        let name = name.ok_or("read_skill needs a 'name' argument (string)")?;
        let clean = clean_name(&name, "skill")?;
        let rel = Path::new(&clean).join("SKILL.md");
        let Some(skill_md) = self.layers.find_kind_file("skills", &rel) else {
            return Err(format!(
                "skill '{clean}' not found in any of: {}. Use list_skills to see the available skills.",
                self.layer_dirs_desc("skills")
            ));
        };
        let content = fs::read_to_string(&skill_md)
            .map_err(|e| format!("cannot read '{}': {e}", skill_md.display()))?;
        // The references live next to the SKILL.md that won, in the
        // same layer.
        let refs_dir = skill_md
            .parent()
            .map(|p| p.join("references"))
            .unwrap_or_default();
        let mut out = content;
        if refs_dir.is_dir() {
            let files = read_dir_sorted(&refs_dir)?;
            let names: Vec<String> = files
                .iter()
                .filter(|e| e.path().is_file())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            if !names.is_empty() {
                out.push_str("\n\n## References\n");
                for name in names {
                    out.push_str(&format!("- references/{name}\n"));
                }
            }
        }
        Ok(out)
    }

    /// `skills-search`: find skills by a literal query (substring, not
    /// regex) over the skill name, the frontmatter description, and the
    /// SKILL.md body. One result per skill, at its best tier (name,
    /// then description, then body), ordered by tier, then layer (repo
    /// scope, user scope, bundle), then name. The same name in an
    /// earlier layer wins, exactly as `list_skills` dedups, so a skill
    /// is returned once. Returns a compact JSON array of
    /// `{name, description, matched_in, excerpt}`; no match is an empty
    /// array, not an error. Read-only.
    fn tool_skills_search(&self, args: &Json) -> Result<String, String> {
        let query =
            arg_str(args, "query").ok_or("skills-search needs a 'query' argument (string)")?;
        let query = query.trim();
        if query.is_empty() {
            return Err("skills-search needs a non-empty 'query' argument".to_string());
        }
        let case_insensitive = arg_bool(args, "case_insensitive").unwrap_or(true);
        let max_results = arg_i64(args, "max_results").unwrap_or(20).clamp(1, 100) as usize;
        let needle = if case_insensitive {
            query.to_lowercase()
        } else {
            query.to_string()
        };
        // (tier, layer, name, description, matched_in, excerpt).
        let mut hits: Vec<(u8, usize, String, String, &'static str, String)> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for (layer, dir) in self.layers.kind_dirs("skills").iter().enumerate() {
            let entries = read_dir_sorted(dir)?;
            for entry in entries {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let skill_md = path.join("SKILL.md");
                if !skill_md.is_file() {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&skill_md) else {
                    continue;
                };
                let (fm_name, fm_desc) = parse_frontmatter(&text);
                let name =
                    fm_name.unwrap_or_else(|| entry.file_name().to_string_lossy().into_owned());
                let description = fm_desc.unwrap_or_default();
                // A name in an earlier layer wins: the repo scope
                // overrides the user scope, which overrides the bundle.
                if seen.contains(&name) {
                    continue;
                }
                seen.push(name.clone());
                let hay = |s: &str| {
                    if case_insensitive {
                        s.to_lowercase()
                    } else {
                        s.to_string()
                    }
                };
                let (tier, matched_in, excerpt) = if hay(&name).contains(&needle) {
                    (0u8, "name", name.clone())
                } else if hay(&description).contains(&needle) {
                    (1u8, "description", description.clone())
                } else {
                    let mut excerpt = String::new();
                    for line in skill_body(&text).lines() {
                        if hay(line).contains(&needle) {
                            excerpt = line.trim().chars().take(200).collect();
                            break;
                        }
                    }
                    if excerpt.is_empty() {
                        continue;
                    }
                    (2u8, "body", excerpt)
                };
                hits.push((tier, layer, name, description, matched_in, excerpt));
            }
        }
        hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        hits.truncate(max_results);
        let rows: Vec<Json> = hits
            .into_iter()
            .map(|(_, _, name, description, matched_in, excerpt)| {
                json::obj(vec![
                    ("name", Json::Str(name)),
                    ("description", Json::Str(description)),
                    ("matched_in", Json::Str(matched_in.to_string())),
                    ("excerpt", Json::Str(excerpt)),
                ])
            })
            .collect();
        Ok(Json::Arr(rows).to_string_compact())
    }

    fn read_command(&self, name: Option<String>) -> Result<String, String> {
        let name = name.ok_or("read_command needs a 'name' argument (string)")?;
        let clean = clean_name(&name, "command")?;
        let rel = PathBuf::from(format!("{clean}.md"));
        let Some(path) = self.layers.find_kind_file("commands", &rel) else {
            return Err(format!(
                "command '{clean}' not found in any of: {}.",
                self.layer_dirs_desc("commands")
            ));
        };
        read_named_file(&path, "command", &clean)
    }

    fn tool_scaffold(&self, args: &Json) -> Result<String, String> {
        let target = arg_str(args, "target")
            .ok_or("scaffold needs a 'target' argument (string: the directory to scaffold into)")?;
        let name = arg_str(args, "name").unwrap_or_default();
        let force = args.get("force").and_then(Json::as_bool).unwrap_or(false);
        // The scaffold needs one Forge source checkout (templates,
        // departments), resolved the strict way; the read layers are
        // not enough, because a project with only its own .agents/
        // content is not a Forge source.
        let src = rs_source::resolve(None).map_err(|e| format!("scaffold: {e}"))?;
        let target_path = absolutize(&target);
        let summary = rs_scaffold::scaffold(&src, &target_path, &name, force)?;
        let display_name = if name.is_empty() {
            target_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "project".to_string())
        } else {
            name
        };
        Ok(format!(
            "scaffolded {display_name} into '{}': {} design specs, {} files total",
            target_path.display(),
            summary.design_specs,
            summary.files,
        ))
    }

    /// `company_import`: import an agent-company package into a project.
    /// The same validation and copy as `forge-anything company import`,
    /// driven by an agent connected over MCP instead of a human at a
    /// terminal. Relative paths resolve against the server's working
    /// directory; no `dir` means the working directory.
    fn tool_company_import(&self, args: &Json) -> Result<String, String> {
        let from = arg_str(args, "from").ok_or(
            "company_import needs a 'from' argument (string: the company package directory to import)",
        )?;
        let dir = arg_str(args, "dir").unwrap_or_default();
        let force = arg_bool(args, "force").unwrap_or(false);
        let from_path = absolutize(&from);
        let target = if dir.is_empty() {
            std::env::current_dir()
                .map_err(|e| format!("company_import: cannot read current directory: {e}"))?
        } else {
            absolutize(&dir)
        };
        crate::company::import_company(&from_path, &target, force).map_err(|(_, message)| message)
    }

    /// `list_companies`: list the agent-company packages imported in a
    /// project. Relative paths resolve against the server's working
    /// directory; no `dir` means the working directory.
    fn tool_list_companies(&self, args: &Json) -> Result<String, String> {
        let dir = arg_str(args, "dir").unwrap_or_default();
        let target = if dir.is_empty() {
            std::env::current_dir()
                .map_err(|e| format!("list_companies: cannot read current directory: {e}"))?
        } else {
            absolutize(&dir)
        };
        crate::company::list_companies(&target).map_err(|(_, message)| message)
    }

    /// `read_company`: read one imported agent-company package: its full
    /// COMPANY.md body, then one line per manifest in the package.
    /// Relative paths resolve against the server's working directory; no
    /// `dir` means the working directory.
    fn tool_read_company(&self, args: &Json) -> Result<String, String> {
        let slug = arg_str(args, "slug").ok_or(
            "read_company needs a 'slug' argument (string: the slug of the imported company)",
        )?;
        let dir = arg_str(args, "dir").unwrap_or_default();
        let target = if dir.is_empty() {
            std::env::current_dir()
                .map_err(|e| format!("read_company: cannot read current directory: {e}"))?
        } else {
            absolutize(&dir)
        };
        crate::company::read_company(&target, &slug).map_err(|(_, message)| message)
    }

    // -- File tools ---------------------------------------------------------

    /// `read`: a file's text, optionally a line range (1-based `offset`,
    /// up to `limit` lines; `limit` 0 means to the end). Relative paths
    /// resolve against the server's working directory.
    fn tool_read(&self, args: &Json) -> Result<String, String> {
        let path = arg_str(args, "path").ok_or("read needs a 'path' argument (string)")?;
        let full = absolutize(&path);
        let text = fs::read_to_string(&full)
            .map_err(|e| format!("cannot read '{}': {e}", full.display()))?;
        let offset = arg_i64(args, "offset").unwrap_or(1).max(1) as usize;
        let limit = arg_i64(args, "limit").unwrap_or(0);
        let lines: Vec<&str> = text.lines().collect();
        let start = (offset - 1).min(lines.len());
        let end = if limit <= 0 {
            lines.len()
        } else {
            (start + limit as usize).min(lines.len())
        };
        let mut out = lines[start..end].join("\n");
        // Structure-aware shaping: a partial read of a large file
        // carries an outline of what sits outside the returned range,
        // so the caller keeps a map of the whole file.
        if lines.len() > 200 && (start > 0 || end < lines.len()) {
            let outline = outline_outside(&lines, start, end);
            if !outline.is_empty() {
                out.push_str(&format!(
                    "\n--- outline outside lines {}-{} of {} ---\n{}",
                    start + 1,
                    end,
                    lines.len(),
                    outline
                ));
            }
        }
        Ok(out)
    }

    /// Snapshot a file's current bytes before a mutation, so `security`
    /// op `undo` can restore them. A snapshot that cannot be taken
    /// blocks the mutation: fail closed, so a file is never rewritten
    /// without a way back. Without a state dir snapshots are disabled
    /// and this is a no-op.
    fn snapshot_before(&self, tool: &str, path: &Path) -> Result<(), String> {
        let _ = self.security.snapshots.snapshot(tool, path)?;
        Ok(())
    }

    /// Post-write diagnostics, gated like execution: a checker runs
    /// project code (cargo build scripts, a project tsc shim), so it
    /// only runs when the policy allows `shell`. An ask/deny shell
    /// policy skips diagnostics with a note instead of smuggling
    /// execution past the gate the operator set.
    fn diagnostics_for(&self, files: &[PathBuf], args: &Json) -> String {
        if !arg_bool(args, "diagnostics").unwrap_or(true) {
            return String::new();
        }
        match self.security.policy.verdict("shell") {
            crate::security::Verdict::Allow => diagnostics_summary(files, true),
            verdict => {
                if files.iter().any(|f| detect_diagnostics(f).is_some()) {
                    let gate = match verdict {
                        crate::security::Verdict::Ask => "ask",
                        _ => "deny",
                    };
                    format!(
                        "\ndiagnostics skipped: shell is {gate}-gated by policy, and a checker would execute project code"
                    )
                } else {
                    String::new()
                }
            }
        }
    }

    /// Where `skill-create` writes: the project scope's
    /// `.agents/skills` when a repo scope exists, else the Forge
    /// workdir's `.agents/skills` (created on demand). Never the
    /// bundle: that copy is read-only by design.
    fn skill_write_dir(&self) -> PathBuf {
        match &self.layers.repo {
            Some(repo) => repo.join(".agents").join("skills"),
            None => self.layers.forge_home.join(".agents").join("skills"),
        }
    }

    /// `skill-create`: write a new SKILL.md with validated
    /// frontmatter. Refuses overwrite in every layer, so a created
    /// skill never silently shadows a bundled or user one.
    fn tool_skill_create(&self, args: &Json) -> Result<String, String> {
        let name = arg_str(args, "name").ok_or("skill-create needs a 'name' argument (string)")?;
        let description = arg_str(args, "description")
            .ok_or("skill-create needs a 'description' argument (string)")?;
        let body = arg_str(args, "body").ok_or("skill-create needs a 'body' argument (string)")?;
        validate_skill_slug(&name)?;
        if description.trim().is_empty() || description.contains('\n') {
            return Err("skill-create description must be one non-empty line".to_string());
        }
        if body.trim().is_empty() {
            return Err("skill-create body must not be empty".to_string());
        }
        let rel = Path::new(&name).join("SKILL.md");
        if self.layers.find_kind_file("skills", &rel).is_some() {
            return Err(format!(
                "skill '{name}' already exists; use skill-patch to change it"
            ));
        }
        let dir = self.skill_write_dir().join(&name);
        let file = dir.join("SKILL.md");
        if file.exists() {
            return Err(format!(
                "skill '{name}' already exists at '{}'; use skill-patch to change it",
                file.display()
            ));
        }
        let content = format!(
            "---\nname: {name}\ndescription: \"{}\"\n---\n{}\n",
            description.replace('\\', "\\\\").replace('"', "\\\""),
            body.trim()
        );
        let (fm_name, fm_desc) = parse_frontmatter(&content);
        if fm_name.as_deref() != Some(name.as_str()) || fm_desc.is_none() {
            return Err("skill-create frontmatter did not validate".to_string());
        }
        fs::create_dir_all(&dir).map_err(|e| format!("cannot create '{}': {e}", dir.display()))?;
        fs::write(&file, &content)
            .map_err(|e| format!("cannot write '{}': {e}", file.display()))?;
        Ok(format!("created skill '{name}' at '{}'", file.display()))
    }

    /// `skill-patch`: exact-text replacement in the winning layer's
    /// SKILL.md, same safety as `edit`, with the frontmatter
    /// re-validated before anything is written.
    fn tool_skill_patch(&self, args: &Json) -> Result<String, String> {
        let name = arg_str(args, "name").ok_or("skill-patch needs a 'name' argument (string)")?;
        let old = arg_str(args, "old").ok_or("skill-patch needs an 'old' argument (string)")?;
        let new = arg_str(args, "new").ok_or("skill-patch needs a 'new' argument (string)")?;
        validate_skill_slug(&name)?;
        let rel = Path::new(&name).join("SKILL.md");
        let Some(found) = self.layers.find_kind_file("skills", &rel) else {
            return Err(format!(
                "skill '{name}' not found in any of: {}. Use list_skills to see the available skills.",
                self.layer_dirs_desc("skills")
            ));
        };
        // The bundle layer is an extracted cache: never write there.
        // Shadow the skill into the write layer and patch the copy.
        let in_bundle = self
            .layers
            .bundle
            .as_ref()
            .is_some_and(|bundle| found.starts_with(bundle));
        let file = if in_bundle {
            let dir = self.skill_write_dir().join(&name);
            fs::create_dir_all(&dir)
                .map_err(|e| format!("cannot create '{}': {e}", dir.display()))?;
            let copy = dir.join("SKILL.md");
            fs::copy(&found, &copy)
                .map_err(|e| format!("cannot copy '{}': {e}", found.display()))?;
            copy
        } else {
            found
        };
        let text = fs::read_to_string(&file)
            .map_err(|e| format!("cannot read '{}': {e}", file.display()))?;
        let matches = text.matches(&old).count();
        if matches != 1 {
            return Err(format!(
                "'{}' contains the old text {matches} times; it must match exactly once",
                file.display()
            ));
        }
        let out = text.replacen(&old, &new, 1);
        let (fm_name, fm_desc) = parse_frontmatter(&out);
        if fm_name.as_deref() != Some(name.as_str()) || fm_desc.is_none() {
            return Err(
                "skill-patch refused: the result must keep its frontmatter name equal to the skill slug and keep a description"
                    .to_string(),
            );
        }
        self.snapshot_before("skill-patch", &file)?;
        fs::write(&file, &out).map_err(|e| format!("cannot write '{}': {e}", file.display()))?;
        Ok(format!("patched skill '{name}' at '{}'", file.display()))
    }

    /// `schedule`: create, list, or remove local scheduled jobs.
    /// Storage is `schedules.json` in the Forge workdir; the
    /// background thread (`spawn_scheduler`) runs due jobs while
    /// this server process runs and appends to `logs/schedules.log`
    /// in the workdir (the layout rule: log files live in `logs/`).
    fn tool_schedule(&self, args: &Json) -> Result<String, String> {
        let op = arg_str(args, "op").ok_or("schedule needs an 'op' argument (string)")?;
        let store = self.layers.forge_home.join("schedules.json");
        match op.as_str() {
            "list" => {
                let jobs = load_schedules(&store)?;
                if jobs.is_empty() {
                    return Ok("no scheduled jobs".to_string());
                }
                Ok(jobs
                    .iter()
                    .map(|j| {
                        let when = match (&j.cron, j.interval_minutes) {
                            (Some(c), _) => format!("cron {c} (UTC)"),
                            (None, Some(m)) => format!("every {m} minutes"),
                            _ => "unscheduled".to_string(),
                        };
                        let what = match (&j.command, &j.checklist) {
                            (Some(c), _) => format!("command: {c}"),
                            (None, Some(c)) => format!("checklist: {c}"),
                            _ => "nothing".to_string(),
                        };
                        format!("{}: {when}; {what}", j.name)
                    })
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            "create" => {
                let name =
                    arg_str(args, "name").ok_or("schedule create needs a 'name' argument")?;
                if name.trim().is_empty() || name.contains('\n') {
                    return Err("schedule name must be one non-empty line".to_string());
                }
                let cron = arg_str(args, "cron");
                let interval = arg_i64(args, "interval_minutes");
                match (&cron, interval) {
                    (Some(c), None) => {
                        parse_cron(c)?;
                    }
                    (None, Some(m)) if (1..=525_600).contains(&m) => {}
                    (None, Some(_)) => {
                        return Err(
                            "interval_minutes must be between 1 and 525600 (one year)".to_string()
                        );
                    }
                    _ => {
                        return Err(
                            "schedule create needs exactly one of cron or interval_minutes"
                                .to_string(),
                        );
                    }
                };
                let command = arg_str(args, "command");
                let checklist = arg_str(args, "checklist");
                match (&command, &checklist) {
                    (Some(c), None) if !c.trim().is_empty() => {}
                    (None, Some(c)) if !c.trim().is_empty() => {}
                    _ => {
                        return Err(
                            "schedule create needs exactly one of command or checklist".to_string()
                        );
                    }
                };
                let mut jobs = load_schedules(&store)?;
                if jobs.iter().any(|j| j.name == name) {
                    return Err(format!(
                        "scheduled job '{name}' already exists; remove it first"
                    ));
                }
                jobs.push(ScheduledJob {
                    name: name.clone(),
                    cron,
                    interval_minutes: interval,
                    command,
                    checklist,
                    last_run_epoch: None,
                });
                save_schedules(&store, &jobs)?;
                Ok(format!(
                    "scheduled job '{name}' created; it runs while this server process runs, results in '{}'",
                    self.layers
                        .forge_home
                        .join("logs")
                        .join("schedules.log")
                        .display()
                ))
            }
            "remove" => {
                let name =
                    arg_str(args, "name").ok_or("schedule remove needs a 'name' argument")?;
                let mut jobs = load_schedules(&store)?;
                let before = jobs.len();
                jobs.retain(|j| j.name != name);
                if jobs.len() == before {
                    return Err(format!("no scheduled job '{name}'"));
                }
                save_schedules(&store, &jobs)?;
                Ok(format!("scheduled job '{name}' removed"))
            }
            other => Err(format!(
                "schedule op must be create, list, or remove, not '{other}'"
            )),
        }
    }

    /// `write`: create or replace a file with the given text. Parent
    /// directories are created when missing.
    fn tool_write(&self, args: &Json) -> Result<String, String> {
        let path = arg_str(args, "path").ok_or("write needs a 'path' argument (string)")?;
        let content =
            arg_str(args, "content").ok_or("write needs a 'content' argument (string)")?;
        let full = absolutize(&path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
        }
        self.snapshot_before("write", &full)?;
        fs::write(&full, &content)
            .map_err(|e| format!("cannot write '{}': {e}", full.display()))?;
        let diag = self.diagnostics_for(std::slice::from_ref(&full), args);
        Ok(format!(
            "wrote {} bytes to '{}'{diag}",
            content.len(),
            full.display()
        ))
    }

    /// `edit`: replace one exact string in a file. The old text must
    /// match exactly once; zero or several matches are an error.
    fn tool_edit(&self, args: &Json) -> Result<String, String> {
        let path = arg_str(args, "path").ok_or("edit needs a 'path' argument (string)")?;
        let old = arg_str(args, "old").ok_or("edit needs an 'old' argument (string)")?;
        let new = arg_str(args, "new").ok_or("edit needs a 'new' argument (string)")?;
        let full = absolutize(&path);
        let text = fs::read_to_string(&full)
            .map_err(|e| format!("cannot read '{}': {e}", full.display()))?;
        let matches = text.matches(&old).count();
        if matches == 0 {
            return Err(format!(
                "'{}' does not contain the old text",
                full.display()
            ));
        }
        if matches > 1 {
            return Err(format!(
                "'{}' contains the old text {} times; it must match exactly once",
                full.display(),
                matches
            ));
        }
        let out = text.replacen(&old, &new, 1);
        self.snapshot_before("edit", &full)?;
        fs::write(&full, &out).map_err(|e| format!("cannot write '{}': {e}", full.display()))?;
        let diag = self.diagnostics_for(std::slice::from_ref(&full), args);
        Ok(format!("edited '{}'{diag}", full.display()))
    }

    /// `patch`: apply several exact-string edits at once. Every edit is
    /// validated first; if any fails, nothing is written. Edits to the
    /// same file apply in order on the accumulated text.
    fn tool_patch(&self, args: &Json) -> Result<String, String> {
        let edits = arg_arr(args, "edits")
            .ok_or("patch needs an 'edits' argument (array of {path, old, new})")?;
        let mut pending: Vec<(PathBuf, String)> = Vec::new();
        for edit in edits {
            let path = edit
                .get("path")
                .and_then(Json::as_str)
                .ok_or("each patch edit needs a 'path' (string)")?;
            let old = edit
                .get("old")
                .and_then(Json::as_str)
                .ok_or("each patch edit needs an 'old' (string)")?;
            let new = edit
                .get("new")
                .and_then(Json::as_str)
                .ok_or("each patch edit needs a 'new' (string)")?;
            let full = absolutize(path);
            let idx = pending.iter().position(|(p, _)| *p == full);
            let current = match idx {
                Some(i) => pending[i].1.clone(),
                None => fs::read_to_string(&full)
                    .map_err(|e| format!("cannot read '{}': {e}", full.display()))?,
            };
            if current.matches(old).count() != 1 {
                return Err(format!(
                    "'{}': the old text must match exactly once",
                    full.display()
                ));
            }
            let out = current.replacen(old, new, 1);
            match idx {
                Some(i) => pending[i].1 = out,
                None => pending.push((full, out)),
            }
        }
        for (full, _out) in &pending {
            self.snapshot_before("patch", full)?;
        }
        for (full, out) in &pending {
            fs::write(full, out).map_err(|e| format!("cannot write '{}': {e}", full.display()))?;
        }
        let files: Vec<PathBuf> = pending.iter().map(|(full, _)| full.clone()).collect();
        let diag = self.diagnostics_for(&files, args);
        Ok(format!("patched {} file(s){diag}", pending.len()))
    }

    /// `glob`: find paths matching a glob pattern (`*`, `?`, `**`),
    /// relative to `dir` (default: the working directory).
    fn tool_glob(&self, args: &Json) -> Result<String, String> {
        let pattern = arg_str(args, "pattern").ok_or("glob needs a 'pattern' argument (string)")?;
        let dir = arg_str(args, "dir")
            .map(|d| absolutize(&d))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let mut hits = Vec::new();
        collect_glob(&dir, &dir, &pattern, &mut hits);
        hits.sort();
        Ok(hits.join("\n"))
    }

    /// `grep`: search files for a literal string (substring). With
    /// `regex: true` the pattern is a regular expression instead.
    /// `dir` defaults to the working directory; `glob` limits the files
    /// (default `**/*`); `case_insensitive` defaults to false. At most
    /// 200 matches, as `file:line: text`.
    fn tool_grep(&self, args: &Json) -> Result<String, String> {
        let needle = arg_str(args, "pattern").ok_or("grep needs a 'pattern' argument (string)")?;
        let dir = arg_str(args, "dir")
            .map(|d| absolutize(&d))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let glob = arg_str(args, "glob").unwrap_or_else(|| "**/*".to_string());
        let case_insensitive = arg_bool(args, "case_insensitive").unwrap_or(false);
        let regex = if arg_bool(args, "regex").unwrap_or(false) {
            let pattern = if case_insensitive {
                format!("(?i){needle}")
            } else {
                needle.clone()
            };
            Some(
                regex::Regex::new(&pattern)
                    .map_err(|e| format!("grep pattern is not a valid regular expression: {e}"))?,
            )
        } else {
            None
        };
        let needle_cmp = if case_insensitive {
            needle.to_lowercase()
        } else {
            needle.clone()
        };
        let mut files = Vec::new();
        collect_glob(&dir, &dir, &glob, &mut files);
        let mut out = Vec::new();
        for rel in files {
            if out.len() >= 200 {
                break;
            }
            let full = dir.join(&rel);
            let Ok(text) = fs::read_to_string(&full) else {
                continue;
            };
            for (i, line) in text.lines().enumerate() {
                let matched = match &regex {
                    Some(re) => re.is_match(line),
                    None => {
                        let hay = if case_insensitive {
                            line.to_lowercase()
                        } else {
                            line.to_string()
                        };
                        hay.contains(&needle_cmp)
                    }
                };
                if matched {
                    out.push(format!("{}:{}: {}", rel, i + 1, line));
                    if out.len() >= 200 {
                        break;
                    }
                }
            }
        }
        Ok(out.join("\n"))
    }

    /// `file-diff`: a line diff between two files (unified-style, with
    /// `-`/`+` lines). Files over 1000 lines each are refused (the diff
    /// is quadratic in the line count).
    fn tool_file_diff(&self, args: &Json) -> Result<String, String> {
        let a = arg_str(args, "a").ok_or("file-diff needs an 'a' argument (string: first path)")?;
        let b = arg_str(args, "b").ok_or("file-diff needs a 'b' argument (string: second path)")?;
        let text_a =
            fs::read_to_string(absolutize(&a)).map_err(|e| format!("cannot read '{a}': {e}"))?;
        let text_b =
            fs::read_to_string(absolutize(&b)).map_err(|e| format!("cannot read '{b}': {e}"))?;
        let lines_a: Vec<&str> = text_a.lines().collect();
        let lines_b: Vec<&str> = text_b.lines().collect();
        if lines_a.len() > 1000 || lines_b.len() > 1000 {
            return Err("file-diff refuses files over 1000 lines".to_string());
        }
        Ok(diff_lines(&lines_a, &lines_b))
    }

    // -- Shell --------------------------------------------------------------

    /// `shell`: run a command through the local shell (`sh -c`).
    /// Sync by default: waits up to `timeout` seconds (default 30, max
    /// 300) and returns stdout, stderr, and the exit code. With
    /// `async: true` it returns a task id at once; the task runs in the
    /// background and `session-interrupt` can stop it.
    fn tool_shell(&self, args: &Json) -> Result<String, String> {
        let command =
            arg_str(args, "command").ok_or("shell needs a 'command' argument (string)")?;
        let timeout_arg = arg_i64(args, "timeout");
        if arg_bool(args, "async").unwrap_or(false) {
            return self.tool_shell_async(&command);
        }
        // A literal sudo at a command position is fed the stored
        // sudo password through a SUDO_ASKPASS helper, when one is
        // set. Askpass survives a fingerprint-first PAM stack
        // (pam_fprintd consumes the line `sudo -S` buffers, then
        // times out; the helper is invoked again when pam_unix
        // prompts). The password is scrubbed from the output
        // before shaping, so it reaches neither the result nor
        // the saved log.
        let sudo_password = crate::config::sudo_password();
        let askpass = match &sudo_password {
            Some(_) => sudo_askpass(),
            None => None,
        };
        // No helper (non-Unix, or temp creation failed): fall back
        // to `sudo -S` with the password line repeated on stdin,
        // so a PAM module that consumes a line still leaves one.
        let (command, fed_sudo) = match (&sudo_password, &askpass) {
            (Some(_), Some(_)) => rewrite_sudo(&command),
            (Some(_), None) => rewrite_sudo_as(&command, "sudo -S -p ''"),
            _ => (command, false),
        };
        let stdin_fallback = fed_sudo && askpass.is_none();
        // A fingerprint prompt can sit for its full PAM timeout
        // (30s by default) before the password prompt arrives, so
        // a fed sudo gets a longer default than other commands.
        let timeout = timeout_arg
            .unwrap_or(if fed_sudo { 120 } else { 30 })
            .clamp(1, 300) as u64;
        let mut shell = crate::platform::shell_command(&command);
        shell
            .stdin(if stdin_fallback {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if fed_sudo {
            if let Some(helper) = &askpass {
                shell.env("SUDO_ASKPASS", &helper.script);
            }
        }
        let mut child = shell
            .spawn()
            .map_err(|e| format!("cannot run shell: {e}"))?;
        if stdin_fallback {
            if let (Some(password), Some(mut stdin)) = (&sudo_password, child.stdin.take()) {
                use std::io::Write;
                let _ = stdin.write_all(format!("{password}\n").repeat(4).as_bytes());
            }
        }
        // Drain both pipes while waiting: reading only after exit
        // deadlocks output past the pipe buffer until the timeout.
        let out_reader = spawn_pipe_reader(child.stdout.take());
        let err_reader = spawn_pipe_reader(child.stderr.take());
        let start = Instant::now();
        let status = loop {
            match child
                .try_wait()
                .map_err(|e| format!("shell wait failed: {e}"))?
            {
                Some(status) => break status,
                None => {
                    if start.elapsed().as_secs() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(format!("shell timed out after {timeout}s: {command}"));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        };
        let stdout = out_reader.join().unwrap_or_default();
        let stderr = err_reader.join().unwrap_or_default();
        let (stdout, stderr) = match &sudo_password {
            Some(password) if !password.is_empty() => (
                stdout.replace(password.as_str(), "****"),
                stderr.replace(password.as_str(), "****"),
            ),
            _ => (stdout, stderr),
        };
        Ok(format_shell_result(
            &rs_source::workdir_subdir(&self.layers.forge_home, "logs"),
            status.code(),
            &stdout,
            &stderr,
        ))
    }

    /// Start an async shell task: spawn the child, record it, and hand
    /// the wait to a background thread. No sudo rewrite here: the
    /// stored password is only fed in the synchronous shell path,
    /// where output scrubbing is guaranteed before shaping.
    fn tool_shell_async(&self, command: &str) -> Result<String, String> {
        let mut child = crate::platform::shell_command(command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start shell: {e}"))?;
        // Drain from the start, or output past the pipe buffer
        // deadlocks the task in Running forever.
        let out_reader = spawn_pipe_reader(child.stdout.take());
        let err_reader = spawn_pipe_reader(child.stderr.take());
        let id = {
            let mut locked = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            let id = locked.next_task;
            locked.next_task += 1;
            locked.tasks.insert(id, TaskState::Running(child));
            id
        };
        let state = Arc::clone(&self.state);
        std::thread::spawn(move || {
            // Poll until the child exits or the task is taken (interrupted).
            let status = loop {
                let step: Option<Result<std::process::ExitStatus, String>> = {
                    let mut locked = match state.lock() {
                        Ok(l) => l,
                        Err(_) => return,
                    };
                    match locked.tasks.get_mut(&id) {
                        Some(TaskState::Running(child)) => match child.try_wait() {
                            Ok(Some(status)) => Some(Ok(status)),
                            Ok(None) => None,
                            Err(e) => Some(Err(e.to_string())),
                        },
                        _ => return,
                    }
                };
                match step {
                    Some(Ok(status)) => break Ok(status),
                    Some(Err(msg)) => break Err(msg),
                    None => std::thread::sleep(std::time::Duration::from_millis(50)),
                }
            };
            // The pipes were drained from spawn; collect and record.
            let (code, stdout, stderr) = match status {
                Ok(status) => (
                    status.code(),
                    out_reader.join().unwrap_or_default(),
                    err_reader.join().unwrap_or_default(),
                ),
                Err(msg) => (None, String::new(), msg),
            };
            if let Ok(mut locked) = state.lock() {
                if let Some(slot) = locked.tasks.get_mut(&id) {
                    *slot = TaskState::Done {
                        code,
                        stdout,
                        stderr,
                    };
                }
            }
        });
        Ok(format!("shell task {id} started (async): {command}"))
    }

    /// `session-interrupt`: stop a running async shell task by id.
    fn tool_session_interrupt(&self, args: &Json) -> Result<String, String> {
        let id = arg_i64(args, "task_id")
            .ok_or("session-interrupt needs a 'task_id' argument (integer)")?;
        let key = id as u64;
        let mut locked = self
            .state
            .lock()
            .map_err(|_| "server state is poisoned".to_string())?;
        match locked.tasks.get_mut(&key) {
            Some(TaskState::Running(child)) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            Some(TaskState::Done { code, .. }) => {
                return Ok(format!(
                    "shell task {id} already finished (exit {})",
                    code.map(|c| c.to_string())
                        .unwrap_or_else(|| "signal".to_string())
                ));
            }
            None => return Err(format!("no shell task {id}")),
        }
        locked.tasks.remove(&key);
        Ok(format!("shell task {id} interrupted"))
    }

    /// `task-status`: the state of an async shell task (running, or
    /// done with its exit code, stdout, and stderr).
    fn tool_task_status(&self, args: &Json) -> Result<String, String> {
        let id =
            arg_i64(args, "task_id").ok_or("task-status needs a 'task_id' argument (integer)")?;
        let key = id as u64;
        let locked = self
            .state
            .lock()
            .map_err(|_| "server state is poisoned".to_string())?;
        match locked.tasks.get(&key) {
            Some(TaskState::Running(_)) => Ok(format!("shell task {id} is running")),
            Some(TaskState::Done {
                code,
                stdout,
                stderr,
            }) => Ok(format_shell_result(
                &rs_source::workdir_subdir(&self.layers.forge_home, "logs"),
                *code,
                stdout,
                stderr,
            )),
            None => Err(format!("no shell task {id}")),
        }
    }

    // -- Background jobs ----------------------------------------------------
    //
    // Long shell commands with a log tail: `start-job` runs one in the
    // background and returns a job id at once; the child's stdout and
    // stderr go to a log file under `logs/jobs/` in the workdir, so
    // `get-job-output`
    // reads live output while the job runs and the output stays
    // readable after it finishes or is stopped. Unlike `shell` async
    // tasks (whose output only appears when done, and which
    // `session-interrupt` removes), jobs keep their log. Jobs live in
    // memory only and do not survive a server restart.

    /// `start-job`: start a long-running shell command in the
    /// background, non-blocking. Runs `<shell> -c <command>` (default
    /// shell `sh`, like `shell`), in `cwd` when given, with stdout and
    /// stderr redirected to a log file. Returns the job id and the log
    /// path at once.
    fn tool_start_job(&self, args: &Json) -> Result<String, String> {
        let command =
            arg_str(args, "command").ok_or("start-job needs a 'command' argument (string)")?;
        let shell = arg_str(args, "shell").unwrap_or_else(|| "sh".to_string());
        let label = arg_str(args, "label").unwrap_or_else(|| command.clone());
        let cwd = arg_str(args, "cwd");
        if let Some(dir) = &cwd {
            if !Path::new(dir).is_dir() {
                return Err(format!("start-job cwd '{dir}' is not a directory"));
            }
        }
        let wait = parse_wait_spec(args)?;
        let dir = jobs_dir(&self.layers.forge_home);
        fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create job log dir '{}': {e}", dir.display()))?;
        // Take the next id and make room first, so a start past the
        // cap evicts the oldest finished job instead of failing when
        // one can go. All running means no room: that errors.
        let id = {
            let mut locked = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            if locked.jobs.len() >= MAX_JOBS {
                let oldest_done = locked
                    .jobs
                    .iter()
                    .filter(|(_, job)| matches!(job, JobState::Done { .. }))
                    .map(|(id, _)| *id)
                    .min();
                match oldest_done {
                    Some(old) => {
                        locked.jobs.remove(&old);
                    }
                    None => {
                        return Err(format!(
                            "too many running jobs ({MAX_JOBS}); stop one with stop-job first"
                        ));
                    }
                }
            }
            let id = locked.next_job;
            locked.next_job += 1;
            id
        };
        // The server pid is in the log name so two servers running at
        // once never share (or truncate) each other's logs.
        let log_path = dir.join(format!("job-{id}-{}.log", std::process::id()));
        let log_file = fs::File::create(&log_path)
            .map_err(|e| format!("cannot create job log '{}': {e}", log_path.display()))?;
        let log_clone = log_file
            .try_clone()
            .map_err(|e| format!("cannot open job log '{}': {e}", log_path.display()))?;
        let mut cmd = Command::new(&shell);
        cmd.arg("-c")
            .arg(&command)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log_file))
            .stderr(Stdio::from(log_clone));
        if let Some(dir) = &cwd {
            cmd.current_dir(dir);
        }
        // A failed spawn leaves no registry entry, so remove the log
        // file it already created instead of orphaning an empty file.
        let child = cmd.spawn().map_err(|e| {
            let _ = fs::remove_file(&log_path);
            format!("cannot start job: {e}")
        })?;
        {
            let mut locked = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            locked.jobs.insert(
                id,
                JobState::Running {
                    child,
                    log: log_path.clone(),
                    label: label.clone(),
                    command: command.clone(),
                    started: Instant::now(),
                },
            );
        }
        // Hand the wait to a background thread, like the async shell
        // watcher: poll until the child exits, then record the exit
        // code. The log file already holds the output, so nothing is
        // drained here.
        let state = Arc::clone(&self.state);
        std::thread::spawn(move || {
            let code = loop {
                let step: Option<Option<i32>> = {
                    // A poisoned lock means another thread panicked
                    // while holding it; recover it rather than leaving
                    // this job stuck Running forever, and say so on
                    // stderr (the server's diagnostics channel).
                    let mut locked = match state.lock() {
                        Ok(l) => l,
                        Err(poisoned) => {
                            eprintln!("background job {id}: server state is poisoned");
                            poisoned.into_inner()
                        }
                    };
                    match locked.jobs.get_mut(&id) {
                        Some(JobState::Running { child, .. }) => match child.try_wait() {
                            Ok(Some(status)) => Some(status.code()),
                            Ok(None) => None,
                            Err(e) => {
                                eprintln!("background job {id}: try_wait failed: {e}");
                                Some(None)
                            }
                        },
                        _ => return,
                    }
                };
                match step {
                    Some(code) => break code,
                    None => std::thread::sleep(std::time::Duration::from_millis(50)),
                }
            };
            let mut locked = match state.lock() {
                Ok(l) => l,
                Err(poisoned) => {
                    eprintln!("background job {id}: server state is poisoned");
                    poisoned.into_inner()
                }
            };
            if let Some(slot) = locked.jobs.get_mut(&id) {
                if let JobState::Running {
                    log,
                    label,
                    command,
                    started,
                    ..
                } = &*slot
                {
                    *slot = JobState::Done {
                        code,
                        log: log.clone(),
                        label: label.clone(),
                        command: command.clone(),
                        started: *started,
                        ended: Instant::now(),
                    };
                }
            }
        });
        let mut out = format!("job {id} started: {label}\nlog: {}", log_path.display());
        if wait.active() {
            // The unified runner path: block until the readiness
            // conditions hold (all of them), the process exits, or
            // the bounded timeout passes. The job keeps running in
            // every case; the note says which outcome happened.
            let state = Arc::clone(&self.state);
            let log_for_wait = log_path.clone();
            let outcome = wait_until(&wait, || {
                let exited = {
                    let locked = match state.lock() {
                        Ok(l) => l,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    match locked.jobs.get(&id) {
                        Some(JobState::Done { code, .. }) => Some(*code),
                        Some(JobState::Running { .. }) => None,
                        None => Some(None),
                    }
                };
                let regex_ok = wait.regex.as_ref().is_none_or(|re| {
                    read_last_lines(&log_for_wait, 500).is_ok_and(|tail| re.is_match(&tail))
                });
                let port_ok = wait.port.is_none_or(port_open);
                if regex_ok && port_ok {
                    return WaitPoll::Ready;
                }
                match exited {
                    Some(code) => WaitPoll::Exited(code),
                    None => WaitPoll::Pending,
                }
            });
            out.push_str(&match outcome {
                WaitOutcome::Ready => "\nwait: ready".to_string(),
                WaitOutcome::Exited(code) => format!(
                    "\nwait: failed, process exited ({}) before the conditions held",
                    code.map(|c| c.to_string())
                        .unwrap_or_else(|| "signal".to_string())
                ),
                WaitOutcome::TimedOut => format!(
                    "\nwait: timed out after {}s, job still running",
                    wait.timeout_secs
                ),
            });
        }
        Ok(out)
    }

    /// `get-job-output`: the status and recent output of a background
    /// job (read-only). Reads the job's log file and returns the last
    /// `tail` lines (default 50, max 500), while the job runs and after
    /// it finishes.
    fn tool_get_job_output(&self, args: &Json) -> Result<String, String> {
        let id =
            arg_i64(args, "job_id").ok_or("get-job-output needs a 'job_id' argument (integer)")?;
        let tail = arg_i64(args, "tail").unwrap_or(50).clamp(0, 500) as usize;
        let (status, label, command, log) = {
            let locked = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            match locked.jobs.get(&(id as u64)) {
                Some(job) => (
                    job.status(),
                    job.label().to_string(),
                    job.command().to_string(),
                    job.log().to_path_buf(),
                ),
                None => return Err(format!("no job {id}")),
            }
        };
        let tail_text = read_last_lines(&log, tail)?;
        Ok(format!(
            "job {id} ({status}): {label}\ncommand: {command}\nlog: {}\n--- last {tail} lines ---\n{tail_text}",
            log.display()
        ))
    }

    /// `list-jobs`: the background jobs (recent and running), one line
    /// per job: id, status, label, command, elapsed seconds, log path.
    /// Read-only; `no jobs` when empty.
    fn tool_list_jobs(&self, _args: &Json) -> Result<String, String> {
        let locked = self
            .state
            .lock()
            .map_err(|_| "server state is poisoned".to_string())?;
        if locked.jobs.is_empty() {
            return Ok("no jobs".to_string());
        }
        let mut ids: Vec<u64> = locked.jobs.keys().copied().collect();
        ids.sort_unstable();
        let lines: Vec<String> = ids
            .iter()
            .filter_map(|id| {
                locked.jobs.get(id).map(|job| {
                    format!(
                        "{id} [{}] {} — {} ({}s, log: {})",
                        job.status(),
                        trunc80(job.label()),
                        trunc80(job.command()),
                        job.elapsed_secs(),
                        job.log().display()
                    )
                })
            })
            .collect();
        Ok(lines.join("\n"))
    }

    /// `stop-job`: stop a running background job by id. Kills the shell
    /// process (`Child::kill`, the same portable primitive
    /// `session-interrupt` uses) and keeps the entry as finished, so
    /// the log stays readable with `get-job-output`.
    fn tool_stop_job(&self, args: &Json) -> Result<String, String> {
        let id = arg_i64(args, "job_id").ok_or("stop-job needs a 'job_id' argument (integer)")?;
        let key = id as u64;
        let mut locked = self
            .state
            .lock()
            .map_err(|_| "server state is poisoned".to_string())?;
        let code = match locked.jobs.get_mut(&key) {
            Some(JobState::Running { child, .. }) => {
                // Kill errors (the child already exited between the
                // lookup and the kill) are not fatal: wait below still
                // reports the real exit code. A failed wait is the
                // only case where the code is genuinely unknown.
                if let Err(e) = child.kill() {
                    eprintln!("stop-job: kill of job {id} failed: {e}");
                }
                match child.wait() {
                    Ok(status) => status.code(),
                    Err(e) => {
                        eprintln!("stop-job: wait for job {id} failed: {e}");
                        None
                    }
                }
            }
            Some(JobState::Done { code, .. }) => {
                return Ok(format!(
                    "job {id} already finished (exit {})",
                    code.map(|c| c.to_string())
                        .unwrap_or_else(|| "signal".to_string())
                ));
            }
            None => return Err(format!("no job {id}")),
        };
        if let Some(slot) = locked.jobs.get_mut(&key) {
            if let JobState::Running {
                log,
                label,
                command,
                started,
                ..
            } = &*slot
            {
                *slot = JobState::Done {
                    code,
                    log: log.clone(),
                    label: label.clone(),
                    command: command.clone(),
                    started: *started,
                    ended: Instant::now(),
                };
            }
        }
        Ok(format!("job {id} stopped"))
    }

    // -- Web tools (through the local `curl` binary) ------------------------

    /// `webfetch`: fetch one URL as text. Only http(s) URLs. The body is
    /// truncated to `max_chars` (default 20000). When a web endpoint is
    /// configured (`--web-api-base` / `FORGE_WEB_API_BASE` / saved
    /// config), it posts `{base}/web/fetch` first — an
    /// OpenAI-compatible gateway's fetch route, which typically
    /// returns extracted markdown — and falls back to a direct fetch
    /// when the endpoint fails.
    fn tool_webfetch(&self, args: &Json) -> Result<String, String> {
        let url = arg_str(args, "url").ok_or("webfetch needs a 'url' argument (string)")?;
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return Err("webfetch only fetches http(s) URLs".to_string());
        }
        let max_chars = arg_i64(args, "max_chars").unwrap_or(20000).max(0) as usize;
        if let Some(base) = self.media.web_base() {
            let key = self.media.web_key().unwrap_or_default();
            let mut fields = vec![
                ("url", Json::Str(url.clone())),
                ("format", Json::Str("markdown".to_string())),
            ];
            if let Some(model) = self.media.web_fetch_model() {
                fields.push(("model", Json::Str(model)));
            }
            let body = json::obj(fields).to_string_compact();
            if let Ok((resp, code, _)) = run_curl_json(&base, "web/fetch", &key, &body, 60) {
                if (200..300).contains(&code) {
                    if let Some(text) = parse_fetch_response(&resp) {
                        return Ok(text.chars().take(max_chars).collect());
                    }
                }
            }
            // Endpoint configured but failed: fall through to the
            // direct fetch rather than failing the tool.
        }
        let (body, code) = run_curl(&["-L", "--max-filesize", "1000000", &url], 30)?;
        if code != 0 {
            return Err(format!("webfetch failed (curl exit {code}): {body}"));
        }
        Ok(body.chars().take(max_chars).collect())
    }

    /// `websearch`: search the web, trying DuckDuckGo, Brave, and Bing
    /// in order until one answers with results. Returns up to 10
    /// results as `title — url` lines. No API key: each engine's
    /// public HTML results page is parsed. One engine being blocked
    /// or unreachable from the operator's network (DuckDuckGo is, from
    /// some) must not take the tool down with it; only when all three
    /// fail does the error say so, naming each failure.
    fn tool_websearch(&self, args: &Json) -> Result<String, String> {
        let query = arg_str(args, "query").ok_or("websearch needs a 'query' argument (string)")?;
        // A configured web endpoint answers first; the engine chain
        // below is the no-config default and the fallback when the
        // endpoint fails.
        if let Some(base) = self.media.web_base() {
            let key = self.media.web_key().unwrap_or_default();
            let mut fields = vec![
                ("query", Json::Str(query.clone())),
                ("limit", Json::Num(10.0)),
                ("max_results", Json::Num(10.0)),
            ];
            if let Some(model) = self.media.web_search_model() {
                fields.push(("model", Json::Str(model)));
            }
            let body = json::obj(fields).to_string_compact();
            if let Ok((resp, code, _)) = run_curl_json(&base, "search", &key, &body, 60) {
                if (200..300).contains(&code) {
                    let results = parse_search_response(&resp);
                    if !results.is_empty() {
                        return Ok(results.join("\n"));
                    }
                }
            }
        }
        let q = url_encode(&query);
        let engines: [(&str, String, SearchParser); 3] = [
            (
                "duckduckgo",
                format!("https://html.duckduckgo.com/html/?q={q}"),
                parse_ddg_results,
            ),
            (
                "brave",
                format!("https://search.brave.com/search?q={q}"),
                parse_brave_results,
            ),
            (
                "bing",
                format!("https://www.bing.com/search?q={q}"),
                parse_bing_results,
            ),
        ];
        let mut failures = Vec::new();
        for (name, url, parse) in engines {
            match run_curl(
                &[
                    "-L",
                    "-A",
                    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36",
                    &url,
                ],
                15,
            ) {
                Ok((body, 0)) => {
                    let results = parse(&body);
                    if !results.is_empty() {
                        return Ok(results.join("\n"));
                    }
                    failures.push(format!("{name}: no results parsed"));
                }
                Ok((body, code)) => {
                    failures.push(format!("{name}: curl exit {code}: {}", body.trim()));
                }
                Err(e) => failures.push(format!("{name}: {e}")),
            }
        }
        Err(format!(
            "websearch failed on every engine ({})",
            failures.join("; ")
        ))
    }

    /// `image-generate` through `call_tool` (used by `execute`): the
    /// text only, the saved file path.
    fn tool_image_generate(&self, args: &Json) -> Result<String, String> {
        Ok(match self.tool_image_generate_outcome(args)? {
            ToolOutcome::Image { text, .. } => text,
            ToolOutcome::Resource { text, .. } => text,
            ToolOutcome::Text(text) => text,
        })
    }

    /// `image-generate`: generate an image from a prompt through an
    /// OpenAI-compatible images endpoint. Needs an API key, from
    /// `--image-api-key`, `FORGE_IMAGE_API_KEY` in the environment, or
    /// the saved config (`forge-anything config set image-api-key`)
    /// (and optionally `--image-api-base` / `FORGE_IMAGE_API_BASE`,
    /// default `https://api.openai.com/v1`, and `--image-model` /
    /// `FORGE_IMAGE_MODEL`, default `dall-e-3`). The image is saved to
    /// `output` (default: a temp file); the image itself returns as
    /// image content, with the saved path as the text fallback.
    /// Default media output: the workdir's `images/` or `videos/`
    /// folder, timestamped, so generated media lands in the normal
    /// workdir layout instead of a temp directory.
    fn media_output(&self, folder: &str, prefix: &str, ext: &str) -> PathBuf {
        let dir = rs_source::workdir_subdir(&self.layers.forge_home, folder);
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        dir.join(format!("{prefix}-{epoch}.{ext}"))
    }

    fn tool_image_generate_outcome(&self, args: &Json) -> Result<ToolOutcome, String> {
        let prompt =
            arg_str(args, "prompt").ok_or("image-generate needs a 'prompt' argument (string)")?;
        let key = self.media.image_key()?;
        let base = self.media.image_base();
        let model = self.media.image_model();
        let size = arg_str(args, "size").unwrap_or_else(|| "1024x1024".to_string());
        let body = json::obj(vec![
            ("model", Json::Str(model)),
            ("prompt", Json::Str(prompt)),
            ("size", Json::Str(size)),
            ("response_format", Json::Str("b64_json".to_string())),
        ])
        .to_string_compact();
        let (resp, code, url) = run_curl_json(&base, "images/generations", &key, &body, 300)?;
        if code != 200 {
            return Err(format!(
                "image-generate failed (HTTP {code}) from {url}: {resp}"
            ));
        }
        let parsed =
            json::parse(&resp).map_err(|e| format!("image-generate: bad API response: {e}"))?;
        let data = parsed
            .get("data")
            .and_then(|d| match d {
                Json::Arr(a) => a.first(),
                _ => None,
            })
            .ok_or("image-generate: API response has no data[0]")?;
        let output = arg_str(args, "output")
            .map(|o| absolutize(&o))
            .unwrap_or_else(|| self.media_output("images", "forge-image", "png"));
        if let Some(b64) = data.get("b64_json").and_then(Json::as_str) {
            let bytes = base64_decode(b64)?;
            self.snapshot_before("image-generate", &output)?;
            fs::write(&output, &bytes)
                .map_err(|e| format!("cannot write '{}': {e}", output.display()))?;
            return Ok(ToolOutcome::Image {
                text: format!("saved {} bytes to '{}'", bytes.len(), output.display()),
                base64_png: base64_encode(&bytes),
            });
        }
        if let Some(url) = data.get("url").and_then(Json::as_str) {
            let (body, code) = run_curl(&["-L", "--max-filesize", "20000000", url], 120)?;
            if code != 0 {
                return Err(format!(
                    "image-generate: failed to download the image (curl exit {code})"
                ));
            }
            self.snapshot_before("image-generate", &output)?;
            fs::write(&output, body.as_bytes())
                .map_err(|e| format!("cannot write '{}': {e}", output.display()))?;
            return Ok(ToolOutcome::Image {
                text: format!("saved {} bytes to '{}'", body.len(), output.display()),
                base64_png: base64_encode(body.as_bytes()),
            });
        }
        Err("image-generate: API response has neither b64_json nor url".to_string())
    }

    /// `video-generate` through `call_tool` (used by `execute`): the
    /// text only, the saved file path.
    fn tool_video_generate(&self, args: &Json) -> Result<String, String> {
        Ok(match self.tool_video_generate_outcome(args)? {
            ToolOutcome::Resource { text, .. } => text,
            ToolOutcome::Image { text, .. } => text,
            ToolOutcome::Text(text) => text,
        })
    }

    /// `video-generate`: generate a video from a prompt through an
    /// OpenAI-compatible videos endpoint. Needs an API key, from
    /// `--video-api-key`, `FORGE_VIDEO_API_KEY`, or the saved config
    /// (`forge-anything config set video-api-key`) (and optionally
    /// `--video-api-base` / `FORGE_VIDEO_API_BASE`, default
    /// `https://api.openai.com/v1`, and `--video-model` /
    /// `FORGE_VIDEO_MODEL`, default `sora-2`). The job is created,
    /// polled until it finishes (up to 10 minutes), and the video is
    /// saved to `output` (default: a temp file). MCP has no video
    /// content block, so the video itself returns as an embedded
    /// resource (base64 blob, video/mp4), with the saved path as
    /// the text fallback.
    fn tool_video_generate_outcome(&self, args: &Json) -> Result<ToolOutcome, String> {
        let prompt =
            arg_str(args, "prompt").ok_or("video-generate needs a 'prompt' argument (string)")?;
        let key = self.media.video_key()?;
        let base = self.media.video_base();
        let model = self.media.video_model();
        let size = arg_str(args, "size").unwrap_or_else(|| "1280x720".to_string());
        let body = json::obj(vec![
            ("model", Json::Str(model)),
            ("prompt", Json::Str(prompt)),
            ("size", Json::Str(size)),
        ])
        .to_string_compact();
        let (resp, code, url) = run_curl_json(&base, "videos", &key, &body, 60)?;
        if code != 200 {
            return Err(format!(
                "video-generate failed (HTTP {code}) from {url}: {resp}"
            ));
        }
        let parsed =
            json::parse(&resp).map_err(|e| format!("video-generate: bad API response: {e}"))?;
        let job_id = parsed
            .get("id")
            .and_then(Json::as_str)
            .ok_or("video-generate: API response has no job id")?
            .to_string();
        let status_url = format!("{}/videos/{job_id}", base.trim_end_matches('/'));
        let start = Instant::now();
        loop {
            if start.elapsed().as_secs() > 600 {
                return Err(format!(
                    "video-generate: job {job_id} did not finish in 10 minutes"
                ));
            }
            std::thread::sleep(std::time::Duration::from_secs(10));
            let (resp, code) = run_curl_get(&status_url, &key, 60)?;
            if code != 200 {
                return Err(format!(
                    "video-generate: status check failed (HTTP {code}): {resp}"
                ));
            }
            let parsed = json::parse(&resp)
                .map_err(|e| format!("video-generate: bad status response: {e}"))?;
            let status = parsed.get("status").and_then(Json::as_str).unwrap_or("");
            match status {
                "completed" => break,
                "failed" | "cancelled" => {
                    return Err(format!(
                        "video-generate: job {job_id} ended as {status}: {resp}"
                    ));
                }
                _ => continue,
            }
        }
        let content_url = format!("{status_url}/content");
        let (bytes, code) = run_curl_bytes(&content_url, &key, 300)?;
        if code != 200 {
            return Err(format!("video-generate: download failed (HTTP {code})"));
        }
        let output = arg_str(args, "output")
            .map(|o| absolutize(&o))
            .unwrap_or_else(|| self.media_output("videos", "forge-video", "mp4"));
        self.snapshot_before("video-generate", &output)?;
        fs::write(&output, &bytes)
            .map_err(|e| format!("cannot write '{}': {e}", output.display()))?;
        Ok(ToolOutcome::Resource {
            text: format!("saved {} bytes to '{}'", bytes.len(), output.display()),
            uri: format!("file://{}", output.display()),
            mime_type: "video/mp4".to_string(),
            base64: base64_encode(&bytes),
        })
    }

    // -- Browser tools ------------------------------------------------------
    //
    // Drive a system browser, one page per server process: the
    // Chromium family (Chrome/Chromium/Brave) over CDP through
    // chromiumoxide, or the Firefox family over WebDriver BiDi when
    // no Chromium-family binary exists. The MCP server is
    // synchronous, so each tool runs its async work on the one shared
    // tokio runtime (`browser_runtime`) with a wall-clock timeout, and
    // never holds the state lock while browser work runs. When no
    // browser binary is found, every browser tool errors in plain
    // words naming what is missing and how to install it; nothing
    // here installs a browser.

    /// The open page, cloned out of the session. Errors when no page
    /// is open, naming the tool that needs it.
    fn open_page(&self, tool: &str) -> Result<Page, String> {
        let locked = self
            .state
            .lock()
            .map_err(|_| "server state is poisoned".to_string())?;
        match locked.browser.as_ref() {
            Some(BrowserSession::Chrome {
                page: Some(page), ..
            }) => Ok(page.clone()),
            _ => Err(format!("{tool}: no page is open (call browser-open first)")),
        }
    }

    /// Launch a fresh browser and return the session (no page yet):
    /// Chromium family first, Firefox family when none exists.
    /// `headless=false` needs a display; Chrome headless uses the new
    /// headless mode (the old `--headless` was removed from Chrome).
    fn launch_browser(
        &self,
        headless: bool,
        timeout_secs: u64,
        prefer: Option<&str>,
    ) -> Result<BrowserSession, String> {
        if !headless && !has_display() {
            return Err(
                "browser-open with headless=false needs a display (no DISPLAY or WAYLAND_DISPLAY set)"
                    .to_string(),
            );
        }
        if prefer == Some("firefox") {
            return match find_firefox() {
                Some(ff) => self.launch_firefox(ff, headless, timeout_secs),
                None => Err(
                    "browser-open: Firefox was requested but no Firefox, LibreWolf, or Waterfox binary was found on PATH"
                        .to_string(),
                ),
            };
        }
        let Some(exe) = find_chrome() else {
            if prefer == Some("chrome") {
                return Err(
                    "browser-open: Chrome was requested but no Chrome, Chromium, or Brave binary was found on PATH"
                        .to_string(),
                );
            }
            return match find_firefox() {
                Some(ff) => self.launch_firefox(ff, headless, timeout_secs),
                None => Err(
                    "browser tools need a Chrome, Chromium, Brave, or Firefox binary, and none was found (looked for google-chrome, chromium, chromium-browser, brave-browser, brave, brave-origin, brave-origin-nightly, firefox, firefox-esr, librewolf, and waterfox on PATH). Install one of them and make sure it is on PATH, then call browser-open again."
                        .to_string(),
                ),
            };
        };
        let mut builder = BrowserConfig::builder()
            .chrome_executable(exe)
            .request_timeout(Duration::from_secs(timeout_secs));
        if let Ok(dir) = browser_profile_dir("chrome") {
            builder = builder.user_data_dir(dir);
        }
        if headless {
            builder = builder.new_headless_mode();
        } else {
            builder = builder.with_head();
        }
        let config = builder
            .build()
            .map_err(|e| format!("browser-open: cannot configure Chrome: {e}"))?;
        let (browser, mut handler) = run_browser(
            timeout_secs,
            "browser-open: Chrome failed to start",
            async {
                Browser::launch(config)
                    .await
                    .map_err(|e| format!("browser-open: Chrome failed to start: {e}"))
            },
        )?;
        // The handler must be driven for the browser to answer at all:
        // one task on the shared runtime, draining events until the
        // browser goes away.
        browser_runtime().spawn(async move {
            while let Some(res) = handler.next().await {
                if res.is_err() {
                    break;
                }
            }
        });
        Ok(BrowserSession::Chrome {
            browser,
            page: None,
            headless,
        })
    }

    /// `browser-open`: open a URL in the session's page. A new call
    /// reuses the open page when the headless setting matches,
    /// otherwise it closes the old browser and launches a fresh one.
    /// Only http/https URLs, the same rule as `webfetch`. Returns
    /// `OK: status=<n> title="<t>" url=<u>`; the status comes from the
    /// navigation timing entry (`responseStatus`), or 0 when Chrome
    /// reports no navigation entry.
    fn tool_browser_open(&self, args: &Json) -> Result<String, String> {
        let url = arg_str(args, "url").ok_or("browser-open needs a 'url' argument (string)")?;
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return Err("browser-open only opens http(s) URLs".to_string());
        }
        // A browser the operator can see and take over is the point
        // on a machine with a screen; headless is for servers.
        // Explicit headless=true still wins.
        let headless = arg_bool(args, "headless").unwrap_or(!has_display());
        let wait_until =
            arg_str(args, "wait_until").unwrap_or_else(|| "domcontentloaded".to_string());
        if !matches!(
            wait_until.as_str(),
            "domcontentloaded" | "load" | "networkidle"
        ) {
            return Err(format!(
                "browser-open: unknown wait_until '{wait_until}' (domcontentloaded, load, networkidle)"
            ));
        }
        let timeout = arg_i64(args, "timeout").unwrap_or(30).clamp(1, 60) as u64;
        let prefer = arg_str(args, "browser");
        if let Some(p) = &prefer {
            if p != "chrome" && p != "firefox" {
                return Err(format!(
                    "browser-open: unknown browser '{p}' (chrome, firefox)"
                ));
            }
        }
        let reuse = {
            let locked = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            locked.browser.as_ref().is_some_and(|s| {
                s.headless() == headless
                    && s.has_page()
                    && match prefer.as_deref() {
                        Some("firefox") => {
                            matches!(s, BrowserSession::Firefox(_))
                        }
                        Some(_) => matches!(s, BrowserSession::Chrome { .. }),
                        None => true,
                    }
            })
        };
        if reuse {
            if let Some(ff) = self.firefox_handle() {
                return self.firefox_navigate(&ff, &url, &wait_until, timeout);
            }
            let page = self.open_page("browser-open")?;
            return self.navigate_page(&page, &url, &wait_until, timeout);
        }
        let old = {
            let mut locked = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            locked.browser.take()
        };
        if let Some(session) = old {
            let _ = self.close_session(session, timeout);
        }
        let mut session = self.launch_browser(headless, timeout, prefer.as_deref())?;
        if matches!(session, BrowserSession::Firefox(_)) {
            // Park the session first so the navigate path can clone
            // its handle out of state like every other tool.
            {
                let mut locked = self
                    .state
                    .lock()
                    .map_err(|_| "server state is poisoned".to_string())?;
                locked.browser = Some(session);
            }
            let ff = self
                .firefox_handle()
                .ok_or("browser-open: Firefox session lost".to_string())?;
            return self.firefox_navigate(&ff, &url, &wait_until, timeout);
        }
        let BrowserSession::Chrome { browser, .. } = &mut session else {
            unreachable!("Firefox handled above");
        };
        let page = run_browser(timeout, "browser-open: cannot open a page", async {
            browser
                .new_page(url.as_str())
                .await
                .map_err(|e| format!("browser-open: cannot open a page: {e}"))
        })?;
        self.wait_ready(&page, &wait_until, timeout)?;
        let (title, final_url, status) = self.page_facts(&page)?;
        {
            let mut locked = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            if let BrowserSession::Chrome { page: slot, .. } = &mut session {
                *slot = Some(page);
            }
            locked.browser = Some(session);
        }
        Ok(format!(
            "OK: status={status} title=\"{}\" url={final_url}",
            title.replace('\\', "\\\\").replace('"', "\\\"")
        ))
    }

    /// Navigate the open page to `url` (the reuse path of
    /// `browser-open`): `goto` resolves after the page loaded, then
    /// the ready-state wait applies `wait_until`.
    fn navigate_page(
        &self,
        page: &Page,
        url: &str,
        wait_until: &str,
        timeout_secs: u64,
    ) -> Result<String, String> {
        run_browser(timeout_secs, "browser-open: navigation failed", async {
            page.goto(url)
                .await
                .map_err(|e| format!("browser-open: navigation to {url} failed: {e}"))?;
            Ok(())
        })?;
        self.wait_ready(page, wait_until, timeout_secs)?;
        let (title, final_url, status) = self.page_facts(page)?;
        Ok(format!(
            "OK: status={status} title=\"{}\" url={final_url}",
            title.replace('\\', "\\\\").replace('"', "\\\"")
        ))
    }

    /// Wait until the page reaches the ready state `wait_until` asks
    /// for: `domcontentloaded` means interactive or complete, `load`
    /// and `networkidle` mean complete. CDP navigation carries no
    /// waitUntil of its own, so `networkidle` here waits for load
    /// complete, not for true request quiescence — the page may still
    /// have requests in flight after it returns.
    fn wait_ready(&self, page: &Page, wait_until: &str, timeout_secs: u64) -> Result<(), String> {
        let want_complete = wait_until != "domcontentloaded";
        run_browser(
            timeout_secs,
            "browser-open: the page did not finish loading",
            async {
                let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
                loop {
                    let state = page
                        .evaluate("document.readyState")
                        .await
                        .map_err(|e| format!("browser-open: cannot read the page state: {e}"))?
                        .into_value::<String>()
                        .map_err(|e| format!("browser-open: cannot read the page state: {e}"))?;
                    if state == "complete" || (!want_complete && state == "interactive") {
                        return Ok(());
                    }
                    if tokio::time::Instant::now() >= deadline {
                        return Err(format!(
                            "browser-open: the page did not reach {} in {timeout_secs}s",
                            if want_complete {
                                "load"
                            } else {
                                "domcontentloaded"
                            }
                        ));
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
        )
    }

    /// The page's title, current URL, and navigation status, for the
    /// `browser-open` result line.
    fn page_facts(&self, page: &Page) -> Result<(String, String, u16), String> {
        run_browser(30, "browser-open: cannot read the page", async {
            let title = page
                .get_title()
                .await
                .map_err(|e| format!("browser-open: cannot read the title: {e}"))?
                .unwrap_or_default();
            let url = page
                .url()
                .await
                .map_err(|e| format!("browser-open: cannot read the URL: {e}"))?
                .unwrap_or_default();
            // `PerformanceNavigationTiming.responseStatus` is the HTTP
            // status of the navigation; 0 when Chrome reports no entry.
            let status = page
                .evaluate(
                    "(() => { const n = performance.getEntriesByType('navigation')[0]; return n ? n.responseStatus : 0; })()",
                )
                .await
                .map_err(|e| format!("browser-open: cannot read the status: {e}"))?
                .into_value::<u16>()
                .unwrap_or(0);
            Ok((title, url, status))
        })
    }

    /// `browser-click`: click the element matching `selector` (CSS, or
    /// `text=...` for the deepest element whose visible text contains
    /// it). Errors when no page is open or the element does not appear
    /// within `timeout` (default 10, max 30). The click does not wait
    /// for a navigation it may trigger; read the page again to see the
    /// result.
    fn tool_browser_click(&self, args: &Json) -> Result<String, String> {
        let selector = arg_str(args, "selector")
            .ok_or("browser-click needs a 'selector' argument (string)")?;
        let timeout = arg_i64(args, "timeout").unwrap_or(10).clamp(1, 30) as u64;
        if let Some(ff) = self.firefox_handle() {
            return self.firefox_click(&ff, &selector, timeout);
        }
        let page = self.open_page("browser-click")?;
        let element = run_browser(
            timeout,
            &format!("browser-click: no element matches '{selector}'"),
            find_element_wait(&page, &selector, Duration::from_secs(timeout)),
        )?;
        run_browser(timeout, "browser-click: the click failed", async {
            element
                .click()
                .await
                .map_err(|e| format!("browser-click: the click failed: {e}"))?;
            Ok(())
        })?;
        let url = run_browser(10, "browser-click: cannot read the URL", async {
            Ok(page
                .url()
                .await
                .map_err(|e| format!("browser-click: cannot read the URL: {e}"))?
                .unwrap_or_default())
        })
        .unwrap_or_default();
        Ok(format!("OK: clicked \"{selector}\" (url={url})"))
    }

    /// `browser-type`: type `text` into the element matching
    /// `selector` (CSS, or `text=...`). With `clear` (default true)
    /// the field is emptied first; with `press_enter` Enter is pressed
    /// after typing. Errors when no page is open or the element does
    /// not appear within `timeout` (default 10, max 30).
    fn tool_browser_type(&self, args: &Json) -> Result<String, String> {
        let selector =
            arg_str(args, "selector").ok_or("browser-type needs a 'selector' argument (string)")?;
        let text = arg_str(args, "text").ok_or("browser-type needs a 'text' argument (string)")?;
        let press_enter = arg_bool(args, "press_enter").unwrap_or(false);
        let clear = arg_bool(args, "clear").unwrap_or(true);
        let timeout = arg_i64(args, "timeout").unwrap_or(10).clamp(1, 30) as u64;
        if let Some(ff) = self.firefox_handle() {
            return self.firefox_type(&ff, &selector, &text, clear, press_enter, timeout);
        }
        let page = self.open_page("browser-type")?;
        let element = run_browser(
            timeout,
            &format!("browser-type: no element matches '{selector}'"),
            find_element_wait(&page, &selector, Duration::from_secs(timeout)),
        )?;
        let chars = text.chars().count();
        run_browser(timeout, "browser-type: typing failed", async {
            if clear {
                element
                    .call_js_fn(
                        "function() { if ('value' in this) { this.value = ''; this.dispatchEvent(new Event('input', {bubbles: true})); } }",
                        true,
                    )
                    .await
                    .map_err(|e| format!("browser-type: cannot clear the field: {e}"))?;
            }
            element
                .click()
                .await
                .map_err(|e| format!("browser-type: cannot focus the field: {e}"))?;
            element
                .type_str(&text)
                .await
                .map_err(|e| format!("browser-type: typing failed: {e}"))?;
            if press_enter {
                element
                    .press_key("Enter")
                    .await
                    .map_err(|e| format!("browser-type: pressing Enter failed: {e}"))?;
            }
            Ok(())
        })?;
        Ok(format!("OK: typed {chars} chars into \"{selector}\""))
    }

    /// `browser-read`: the open page's visible text (not raw HTML),
    /// with its title and URL. `selector` defaults to `body`;
    /// `max_chars` defaults to 20000, max 50000. Errors when no page
    /// is open or the selector matches nothing.
    fn tool_browser_read(&self, args: &Json) -> Result<String, String> {
        let selector = arg_str(args, "selector").unwrap_or_else(|| "body".to_string());
        let max_chars = arg_i64(args, "max_chars").unwrap_or(20000).clamp(1, 50000) as usize;
        if let Some(ff) = self.firefox_handle() {
            return self.firefox_read(&ff, &selector, max_chars);
        }
        let page = self.open_page("browser-read")?;
        let (title, url, text) = run_browser(30, "browser-read: cannot read the page", async {
            let title = page
                .get_title()
                .await
                .map_err(|e| format!("browser-read: cannot read the title: {e}"))?
                .unwrap_or_default();
            let url = page
                .url()
                .await
                .map_err(|e| format!("browser-read: cannot read the URL: {e}"))?
                .unwrap_or_default();
            let element = page
                .find_element(&selector)
                .await
                .map_err(|e| format!("browser-read: no element matches '{selector}': {e}"))?;
            let text = element
                .inner_text()
                .await
                .map_err(|e| format!("browser-read: cannot read the text: {e}"))?
                .unwrap_or_default();
            Ok((title, url, text))
        })?;
        let text: String = text.chars().take(max_chars).collect();
        Ok(format!("title: {title}\nurl: {url}\n{text}"))
    }

    /// `browser-screenshot`: a PNG of the open page (`full_page`
    /// captures beyond the viewport), as image content plus the saved
    /// file path in text (same fallback shape as `image-generate`).
    /// Errors when no page is open.
    fn tool_browser_screenshot(&self, args: &Json) -> Result<ToolOutcome, String> {
        let (text, base64_png) = self.browser_screenshot_png(args)?;
        Ok(ToolOutcome::Image { text, base64_png })
    }

    /// `browser-screenshot` through `call_tool` (used by `execute`):
    /// the text only, the saved file path.
    fn browser_screenshot_text(&self, args: &Json) -> Result<String, String> {
        Ok(self.browser_screenshot_png(args)?.0)
    }

    fn browser_screenshot_png(&self, args: &Json) -> Result<(String, String), String> {
        let full_page = arg_bool(args, "full_page").unwrap_or(false);
        if let Some(ff) = self.firefox_handle() {
            let png = self.firefox_screenshot(&ff, full_page)?;
            let path = self.media_output("images", "forge-screenshot", "png");
            fs::write(&path, &png)
                .map_err(|e| format!("cannot write '{}': {e}", path.display()))?;
            let text = format!("saved {} bytes to '{}'", png.len(), path.display());
            return Ok((text, base64_encode(&png)));
        }
        let page = self.open_page("browser-screenshot")?;
        let png = run_browser(30, "browser-screenshot: cannot capture the page", async {
            page.screenshot(ScreenshotParams::builder().full_page(full_page).build())
                .await
                .map_err(|e| format!("browser-screenshot: cannot capture the page: {e}"))
        })?;
        let path = self.media_output("images", "forge-screenshot", "png");
        fs::write(&path, &png).map_err(|e| format!("cannot write '{}': {e}", path.display()))?;
        let text = format!("saved {} bytes to '{}'", png.len(), path.display());
        Ok((text, base64_encode(&png)))
    }

    /// `browser-close`: close the browser (and its page). Errors when
    /// no browser is open.
    fn tool_browser_close(&self, _args: &Json) -> Result<String, String> {
        let session = {
            let mut locked = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            locked.browser.take()
        };
        let Some(session) = session else {
            return Err("browser-close: no browser is open".to_string());
        };
        self.close_session(session, 10)?;
        Ok("OK: browser closed".to_string())
    }

    // -- Firefox driver (WebDriver BiDi) -----------------------------------
    //
    // Firefox dropped CDP; its automation protocol is WebDriver BiDi:
    // launch with `--remote-debugging-port`, speak JSON over one
    // websocket. Same six tools, same result shapes as the Chromium
    // path. The profile is a fresh temp directory per session, so the
    // operator's own Firefox is never touched.

    /// Close either engine's session. Firefox also loses its temp
    /// profile; the process is killed whether or not `session.end`
    /// answers.
    fn close_session(&self, session: BrowserSession, timeout: u64) -> Result<(), String> {
        match session {
            BrowserSession::Chrome { mut browser, .. } => {
                run_browser(timeout, "browser-close: cannot close the browser", async {
                    browser
                        .close()
                        .await
                        .map(|_| ())
                        .map_err(|e| format!("browser-close: cannot close the browser: {e}"))
                })
            }
            BrowserSession::Firefox(mut ff) => {
                let ws = ff.ws.clone();
                let next_id = ff.next_id.clone();
                let _ = run_browser(timeout, "browser-close: cannot close the browser", async {
                    let _ = bidi_call(&ws, &next_id, "session.end", json::obj(vec![])).await;
                    Ok::<(), String>(())
                });
                // Best-effort cleanup: the session is already
                // unreachable, so a failed kill or profile removal
                // changes nothing the caller can act on.
                let _ = ff.child.kill();
                let _ = ff.child.wait();
                // The profile persists so logins survive sessions.
                Ok(())
            }
        }
    }

    /// The Firefox handle cloned out of state, when the open session
    /// is Firefox with a page. `None` means the Chromium path (or no
    /// session, which the Chromium path errors on in plain words).
    fn firefox_handle(&self) -> Option<FirefoxHandle> {
        let locked = self.state.lock().ok()?;
        match locked.browser.as_ref() {
            Some(BrowserSession::Firefox(ff)) => ff.context.as_ref().map(|context| FirefoxHandle {
                ws: ff.ws.clone(),
                context: context.clone(),
                next_id: ff.next_id.clone(),
            }),
            _ => None,
        }
    }

    /// Launch Firefox with BiDi on a free localhost port and an
    /// isolated temp profile, create the session, and take its first
    /// browsing context.
    fn launch_firefox(
        &self,
        exe: PathBuf,
        headless: bool,
        timeout_secs: u64,
    ) -> Result<BrowserSession, String> {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map(|a| a.port())
            .map_err(|e| format!("browser-open: cannot pick a port for Firefox: {e}"))?;
        let profile = browser_profile_dir("firefox")
            .unwrap_or_else(|_| temp_file("forge-firefox-profile", "dir"));
        fs::create_dir_all(&profile)
            .map_err(|e| format!("browser-open: cannot create the Firefox profile: {e}"))?;
        let mut cmd = Command::new(&exe);
        cmd.arg("--no-remote")
            .arg("--profile")
            .arg(&profile)
            .arg(format!("--remote-debugging-port={port}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if headless {
            cmd.arg("--headless");
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("browser-open: Firefox failed to start: {e}"))?;
        let next_id = Arc::new(std::sync::atomic::AtomicU64::new(1));
        let connected = run_browser(timeout_secs, "browser-open: Firefox failed to start", {
            let next_id = next_id.clone();
            async move {
                let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
                let ws = loop {
                    match async_tungstenite::tokio::connect_async(format!(
                        "ws://127.0.0.1:{port}/session"
                    ))
                    .await
                    {
                        Ok((ws, _)) => break ws,
                        Err(e) => {
                            if tokio::time::Instant::now() >= deadline {
                                return Err(format!(
                                    "browser-open: Firefox BiDi endpoint never answered: {e}"
                                ));
                            }
                            tokio::time::sleep(Duration::from_millis(200)).await;
                        }
                    }
                };
                let ws = Arc::new(tokio::sync::Mutex::new(ws));
                bidi_call(
                    &ws,
                    &next_id,
                    "session.new",
                    json::obj(vec![("capabilities", json::obj(vec![]))]),
                )
                .await
                .map_err(|e| format!("browser-open: Firefox session failed: {e}"))?;
                let tree = bidi_call(&ws, &next_id, "browsingContext.getTree", json::obj(vec![]))
                    .await
                    .map_err(|e| format!("browser-open: Firefox has no page: {e}"))?;
                let context = match tree.get("contexts") {
                    Some(Json::Arr(contexts)) => contexts
                        .first()
                        .and_then(|c| c.get("context"))
                        .and_then(Json::as_str)
                        .map(str::to_string),
                    _ => None,
                }
                .ok_or_else(|| "browser-open: Firefox has no page".to_string())?;
                Ok::<_, String>((ws, context))
            }
        });
        match connected {
            Ok((ws, context)) => Ok(BrowserSession::Firefox(Box::new(FirefoxSession {
                child,
                ws,
                context: Some(context),
                headless,
                next_id,
            }))),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                // The profile persists; a failed launch must not delete logins.
                Err(e)
            }
        }
    }

    /// Navigate the Firefox page and report the same result line as
    /// the Chromium path. BiDi's own navigate wait (`interactive` /
    /// `complete`) can hang past the timeout on pages that are
    /// visibly loaded (github.com, observed live: the page rendered
    /// while `browsingContext.navigate` never answered), so navigate
    /// with `wait: none` and poll `document.readyState` ourselves.
    /// At the deadline a page that is interactive on an http(s) URL
    /// counts as loaded: it is usable, and reporting a timeout for a
    /// loaded page is the defect this replaces.
    fn firefox_navigate(
        &self,
        ff: &FirefoxHandle,
        url: &str,
        wait_until: &str,
        timeout: u64,
    ) -> Result<String, String> {
        let (ws, next_id, context) = (ff.ws.clone(), ff.next_id.clone(), ff.context.clone());
        let url_owned = url.to_string();
        let wait_owned = wait_until.to_string();
        run_browser(timeout + 5, "browser-open: navigation failed", async move {
            bidi_call(
                &ws,
                &next_id,
                "browsingContext.navigate",
                json::obj(vec![
                    ("context", Json::Str(context.clone())),
                    ("url", Json::Str(url_owned.clone())),
                    ("wait", Json::Str("none".to_string())),
                ]),
            )
            .await
            .map_err(|e| format!("browser-open: navigation to {url_owned} failed: {e}"))?;
            let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout);
            let mut last_state = String::new();
            let mut last_url = String::new();
            let mut saw_loading = false;
            loop {
                // Evaluate can fail mid-navigation (context replaced);
                // that is a retry, not a failure, until the deadline.
                let evaluated = bidi_call(
                    &ws,
                    &next_id,
                    "script.evaluate",
                    json::obj(vec![
                        (
                            "expression",
                            Json::Str(
                                "JSON.stringify([document.readyState, location.href])".to_string(),
                            ),
                        ),
                        (
                            "target",
                            json::obj(vec![("context", Json::Str(context.clone()))]),
                        ),
                        ("awaitPromise", Json::Bool(true)),
                    ]),
                )
                .await;
                if let Ok(result) = evaluated {
                    if let Some(text) = result
                        .get("result")
                        .and_then(|r| r.get("value"))
                        .and_then(Json::as_str)
                    {
                        if let Ok(Json::Arr(items)) = json::parse(text) {
                            last_state = items
                                .first()
                                .and_then(Json::as_str)
                                .unwrap_or("")
                                .to_string();
                            last_url = items
                                .get(1)
                                .and_then(Json::as_str)
                                .unwrap_or("")
                                .to_string();
                        }
                    }
                }
                if last_state == "loading" {
                    saw_loading = true;
                }
                // Accept when on the target host, or when this
                // navigation was seen loading and landed elsewhere
                // (cross-host redirect). A reused session's previous
                // page is neither.
                let committed = firefox_on_target(&url_owned, &last_url) || saw_loading;
                if firefox_ready(&wait_owned, &last_state) && committed {
                    return Ok::<(), String>(());
                }
                if tokio::time::Instant::now() >= deadline {
                    if firefox_loaded_enough(&last_state, &last_url) && committed {
                        return Ok::<(), String>(());
                    }
                    return Err(format!(
                        "browser-open: navigation to {url_owned} did not reach {wait_owned} in {timeout}s (readyState={last_state}, url={last_url})"
                    ));
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        })?;
        let facts = self.firefox_evaluate(
            ff,
            "JSON.stringify([document.title, location.href, (performance.getEntriesByType('navigation')[0] || {}).responseStatus || 0])",
            timeout,
        )?;
        let parsed = json::parse(facts.as_str().unwrap_or("[]")).unwrap_or(Json::Arr(vec![]));
        let (title, final_url, status) = match &parsed {
            Json::Arr(items) => (
                items
                    .first()
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string(),
                items
                    .get(1)
                    .and_then(Json::as_str)
                    .unwrap_or(url)
                    .to_string(),
                match items.get(2) {
                    Some(Json::Num(n)) => *n as u16,
                    _ => 0,
                },
            ),
            _ => (String::new(), url.to_string(), 0),
        };
        Ok(format!(
            "OK: status={status} title=\"{}\" url={final_url}",
            title.replace('\\', "\\\\").replace('"', "\\\"")
        ))
    }

    /// Evaluate one expression in the Firefox page; returns the
    /// result value as Json (strings stay strings).
    fn firefox_evaluate(
        &self,
        ff: &FirefoxHandle,
        expression: &str,
        timeout: u64,
    ) -> Result<Json, String> {
        let (ws, next_id, context) = (ff.ws.clone(), ff.next_id.clone(), ff.context.clone());
        let expression = expression.to_string();
        run_browser(
            timeout,
            "browser: cannot evaluate in the page",
            async move {
                let result = bidi_call(
                    &ws,
                    &next_id,
                    "script.evaluate",
                    json::obj(vec![
                        ("expression", Json::Str(expression)),
                        ("target", json::obj(vec![("context", Json::Str(context))])),
                        ("awaitPromise", Json::Bool(true)),
                    ]),
                )
                .await?;
                if let Some(exception) = result.get("exceptionDetails") {
                    let text = exception
                        .get("text")
                        .and_then(Json::as_str)
                        .unwrap_or("script error");
                    return Err(format!("browser: page script failed: {text}"));
                }
                Ok(result
                    .get("result")
                    .and_then(|r| r.get("value"))
                    .cloned()
                    .unwrap_or(Json::Null))
            },
        )
    }

    /// Wait for the selector to match in Firefox, running `action_js`
    /// (which receives the element as `el`) once it does. Returns
    /// false on timeout.
    fn firefox_act(
        &self,
        ff: &FirefoxHandle,
        selector: &str,
        action_js: &str,
        timeout: u64,
    ) -> Result<bool, String> {
        let find = firefox_find_js(selector);
        let expression = format!(
            "(() => {{ const el = {find}; if (!el) return false; {action_js} return true; }})()"
        );
        let (ws, next_id, context) = (ff.ws.clone(), ff.next_id.clone(), ff.context.clone());
        run_browser(
            timeout + 5,
            "browser: cannot evaluate in the page",
            async move {
                let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout);
                loop {
                    let result = bidi_call(
                        &ws,
                        &next_id,
                        "script.evaluate",
                        json::obj(vec![
                            ("expression", Json::Str(expression.clone())),
                            (
                                "target",
                                json::obj(vec![("context", Json::Str(context.clone()))]),
                            ),
                            ("awaitPromise", Json::Bool(true)),
                        ]),
                    )
                    .await?;
                    let value = result
                        .get("result")
                        .and_then(|r| r.get("value"))
                        .cloned()
                        .unwrap_or(Json::Null);
                    if value.as_bool() == Some(true) {
                        return Ok(true);
                    }
                    if tokio::time::Instant::now() >= deadline {
                        return Ok(false);
                    }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            },
        )
    }

    fn firefox_click(
        &self,
        ff: &FirefoxHandle,
        selector: &str,
        timeout: u64,
    ) -> Result<String, String> {
        let acted = self.firefox_act(ff, selector, "el.scrollIntoView(); el.click();", timeout)?;
        if !acted {
            return Err(format!("browser-click: no element matches '{selector}'"));
        }
        let url = self
            .firefox_evaluate(ff, "location.href", 10)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        Ok(format!("OK: clicked \"{selector}\" (url={url})"))
    }

    fn firefox_type(
        &self,
        ff: &FirefoxHandle,
        selector: &str,
        text: &str,
        clear: bool,
        press_enter: bool,
        timeout: u64,
    ) -> Result<String, String> {
        let text_js = Json::Str(text.to_string()).to_string_compact();
        let clear_js = if clear {
            "if ('value' in el) { el.value = ''; el.dispatchEvent(new Event('input', {bubbles: true})); }"
        } else {
            ""
        };
        let enter_js = if press_enter {
            "el.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', bubbles: true})); el.dispatchEvent(new KeyboardEvent('keyup', {key: 'Enter', bubbles: true})); if (el.form) el.form.requestSubmit ? el.form.requestSubmit() : el.form.submit();"
        } else {
            ""
        };
        let action = format!(
            "el.scrollIntoView(); el.focus(); {clear_js} document.execCommand('insertText', false, {text_js}); {enter_js}"
        );
        let acted = self.firefox_act(ff, selector, &action, timeout)?;
        if !acted {
            return Err(format!("browser-type: no element matches '{selector}'"));
        }
        Ok(format!(
            "OK: typed {} chars into \"{selector}\"",
            text.chars().count()
        ))
    }

    fn firefox_read(
        &self,
        ff: &FirefoxHandle,
        selector: &str,
        max_chars: usize,
    ) -> Result<String, String> {
        let find = firefox_find_js(selector);
        let expression = format!(
            "(() => {{ const el = {find}; if (!el) return null; return JSON.stringify([document.title, location.href, el.innerText || el.textContent || '']); }})()"
        );
        let value = self.firefox_evaluate(ff, &expression, 30)?;
        let Some(text) = value.as_str() else {
            return Err(format!("browser-read: no element matches '{selector}'"));
        };
        let parsed = json::parse(text).unwrap_or(Json::Arr(vec![]));
        let (title, url, body) = match &parsed {
            Json::Arr(items) => (
                items
                    .first()
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string(),
                items
                    .get(1)
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string(),
                items
                    .get(2)
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string(),
            ),
            _ => (String::new(), String::new(), String::new()),
        };
        let body: String = body.chars().take(max_chars).collect();
        Ok(format!("title: {title}\nurl: {url}\n{body}"))
    }

    fn firefox_screenshot(&self, ff: &FirefoxHandle, full_page: bool) -> Result<Vec<u8>, String> {
        let (ws, next_id, context) = (ff.ws.clone(), ff.next_id.clone(), ff.context.clone());
        let origin = if full_page { "document" } else { "viewport" };
        let data = run_browser(
            30,
            "browser-screenshot: cannot capture the page",
            async move {
                let result = bidi_call(
                    &ws,
                    &next_id,
                    "browsingContext.captureScreenshot",
                    json::obj(vec![
                        ("context", Json::Str(context)),
                        ("origin", Json::Str(origin.to_string())),
                    ]),
                )
                .await
                .map_err(|e| format!("browser-screenshot: cannot capture the page: {e}"))?;
                result
                    .get("data")
                    .and_then(Json::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| "browser-screenshot: no image data returned".to_string())
            },
        )?;
        base64_decode(&data)
    }

    // -- ArtCraft bridge tools ----------------------------------------------
    //
    // Two tools that reach ArtCraft's Crafting Apps (FigCraft, WordCraft,
    // and fifteen more) through the apps' own MCP servers: `artcraft-open`
    // checks the app is installed and opens it on the screen;
    // `artcraft-call` forwards one tool call to the app's MCP server
    // (spawned as a stdio subprocess) and returns its result. The apps
    // are an external runtime requirement, like Chrome for the browser
    // tools: when one is absent, both tools error in plain words. The
    // workflow is a laptop/PC with a screen, not a server — the agent
    // opens the app and works visibly in it. The full app map, with
    // sources, is `forge-artcraft-apps-map.md` next to the specs.

    /// `artcraft-open`: check the app is installed and open it on the
    /// screen (spawns the GUI binary detached; a reaper thread waits on
    /// it so no zombie accumulates over a long server run). Errors in
    /// plain words when the app is not installed or, on Linux, when
    /// there is no display.
    fn tool_artcraft_open(&self, args: &Json) -> Result<String, String> {
        let app = arg_str(args, "app").ok_or(format!(
            "artcraft-open needs an 'app' argument (one of: {})",
            artcraft_slugs()
        ))?;
        let entry = artcraft_app(&app).ok_or_else(|| {
            format!(
                "unknown ArtCraft app '{app}' (one of: {})",
                artcraft_slugs()
            )
        })?;
        let gui = find_artcraft_binary(entry.gui, entry.mac_app).ok_or_else(|| {
            format!(
                "artcraft-open: {app} is not installed (looked for '{}' on PATH, in /Applications/{}.app, and in the usual install locations). Install it from https://getartcraft.com/apps, then call artcraft-open again. AppImage installs are not auto-detected, so install the app's regular CLI package instead.",
                entry.gui, entry.mac_app
            )
        })?;
        #[cfg(target_os = "linux")]
        if !has_display() {
            return Err(
                "artcraft-open needs a display — run on a laptop or PC with a screen".to_string(),
            );
        }
        let mut cmd = Command::new(&gui);
        // Extra CLI arguments first, then the document to open.
        if let Some(Json::Arr(extra)) = args.get("args") {
            for a in extra {
                let s = a
                    .as_str()
                    .ok_or("artcraft-open 'args' must be an array of strings")?;
                cmd.arg(s);
            }
        }
        if let Some(file) = arg_str(args, "file") {
            cmd.arg(file);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("artcraft-open: cannot open {app}: {e}"))?;
        let pid = child.id();
        // Reap the child when it exits, so no zombie accumulates.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(format!("OK: {app} opened (pid {pid})"))
    }

    /// `artcraft-list`: list the 17 ArtCraft apps with installed or
    /// not, one line each: slug, display name, installed, and the CLI
    /// binary path when found. Probes the CLI binary — the one
    /// `artcraft-call` needs — through the same lookup
    /// `artcraft-open` and `artcraft-call` use, so the answer matches
    /// exactly what a call would find. Spawns nothing: only
    /// filesystem probes, so it is a read. AppImage installs are not
    /// auto-detected, so they show as not installed.
    fn tool_artcraft_list(&self, _args: &Json) -> Result<String, String> {
        let mut lines: Vec<String> = Vec::with_capacity(ARTCRAFT_APPS.len() + 2);
        let mut installed = 0;
        for app in ARTCRAFT_APPS {
            match find_artcraft_binary(app.cli, app.mac_app) {
                Some(path) => {
                    installed += 1;
                    lines.push(format!(
                        "{} ({}): installed — {}",
                        app.slug,
                        app.mac_app,
                        path.display()
                    ));
                }
                None => lines.push(format!("{} ({}): not installed", app.slug, app.mac_app)),
            }
        }
        lines.push(format!(
            "{installed} of {} ArtCraft apps installed.",
            ARTCRAFT_APPS.len()
        ));
        lines.push(
            "AppImage installs are not auto-detected, so an app installed only as an AppImage shows as not installed; install the app's regular CLI package instead."
                .to_string(),
        );
        Ok(lines.join("\n"))
    }

    /// `artcraft-call`: forward one tool call to an app's MCP server and
    /// return its result text. The server is spawned on first use per
    /// app and reused; a dead server is respawned on the next call.
    fn tool_artcraft_call(&self, args: &Json) -> Result<String, String> {
        let (text, _image) = self.artcraft_call_parts(args)?;
        Ok(text)
    }

    /// `artcraft-call` through `call_tool_outcome`: an upstream image
    /// result comes back as image content, the same shape as
    /// `browser-screenshot`.
    fn tool_artcraft_call_outcome(&self, args: &Json) -> Result<ToolOutcome, String> {
        let (text, image) = self.artcraft_call_parts(args)?;
        match image {
            Some(base64_png) => Ok(ToolOutcome::Image { text, base64_png }),
            None => Ok(ToolOutcome::Text(text)),
        }
    }

    /// The shared core of `artcraft-call`: resolve the app and its CLI,
    /// build the server argv (headless or attach, plus confinement),
    /// get or spawn the session, make the call. Returns the result
    /// text and, when the upstream returned a PNG image, its base64.
    /// An upstream tool error is a Forge error carrying the upstream
    /// message; a transport failure (spawn, handshake, timeout, EOF)
    /// drops the dead session so the next call respawns a fresh server.
    fn artcraft_call_parts(&self, args: &Json) -> Result<(String, Option<String>), String> {
        let app = arg_str(args, "app").ok_or(format!(
            "artcraft-call needs an 'app' argument (one of: {})",
            artcraft_slugs()
        ))?;
        let entry = artcraft_app(&app).ok_or_else(|| {
            format!(
                "unknown ArtCraft app '{app}' (one of: {})",
                artcraft_slugs()
            )
        })?;
        let tool = arg_str(args, "tool")
            .ok_or("artcraft-call needs a 'tool' argument (the upstream tool name)")?;
        let arguments = args.get("arguments").cloned().unwrap_or(Json::Obj(vec![]));
        if !matches!(arguments, Json::Obj(_)) {
            return Err("artcraft-call 'arguments' must be an object".to_string());
        }
        let attach = arg_bool(args, "attach").unwrap_or(false);
        let timeout = arg_i64(args, "timeout").unwrap_or(30).clamp(1, 60) as u64;
        let root = arg_str(args, "root").unwrap_or_else(default_artcraft_root);
        // The attach check comes before CLI resolution, so it errors
        // the same way whether or not the app is installed.
        if attach && entry.attach_args.is_none() {
            return Err(format!(
                "artcraft-call: {app} has no attach mode (its MCP server is headless-only); call without attach"
            ));
        }
        let cli = find_artcraft_binary(entry.cli, entry.mac_app).ok_or_else(|| {
            format!(
                "artcraft-call: {app} is not installed (looked for '{}' on PATH, in /Applications/{}.app, and in the usual install locations). Install it from https://getartcraft.com/apps, then call artcraft-call again. AppImage installs are not auto-detected, so install the app's regular CLI package instead.",
                entry.cli, entry.mac_app
            )
        })?;
        let mut argv: Vec<String> = vec!["mcp".to_string()];
        if attach {
            let attach_args = entry.attach_args.expect("checked above");
            argv.extend(attach_args.iter().map(|s| s.to_string()));
        } else {
            argv.extend(entry.headless_args.iter().map(|s| s.to_string()));
            argv.extend(artcraft_root_argv(entry, &root));
        }
        // The session cache is keyed by (app, attach, root): a headless
        // call and an attach call for the same app spawn different
        // servers (different argv), so sharing one cached child across
        // launch shapes would drive the wrong server.
        let session_key = (app.clone(), attach, root.clone());
        let session = {
            let locked = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            match locked.artcraft.get(&session_key) {
                Some(s) => Arc::clone(s),
                None => {
                    // Spawn outside the state lock (it takes time),
                    // then insert; a concurrent spawn for the same app
                    // just wastes one child — its stdin closes when
                    // the dropped session goes away, so it exits on
                    // EOF by the standard MCP lifecycle.
                    drop(locked);
                    let spawned = ArtcraftSession::spawn(&cli, &argv, timeout).map_err(|e| {
                        format!("artcraft-call: cannot start {app}'s MCP server: {e}")
                    })?;
                    let arc = Arc::new(Mutex::new(spawned));
                    let mut locked = self
                        .state
                        .lock()
                        .map_err(|_| "server state is poisoned".to_string())?;
                    locked
                        .artcraft
                        .insert(session_key.clone(), Arc::clone(&arc));
                    arc
                }
            }
        };
        let mut session = session
            .lock()
            .map_err(|_| "artcraft session is poisoned".to_string())?;
        if !session.is_alive() {
            // The server died since the last call: respawn in place.
            let spawned = ArtcraftSession::spawn(&cli, &argv, timeout)
                .map_err(|e| format!("artcraft-call: cannot restart {app}'s MCP server: {e}"))?;
            *session = spawned;
        }
        let call = match session.call(&tool, &arguments, timeout) {
            Ok(call) => call,
            Err(e) => {
                drop(session);
                let mut locked = self
                    .state
                    .lock()
                    .map_err(|_| "server state is poisoned".to_string())?;
                locked.artcraft.remove(&session_key);
                return Err(format!("artcraft-call: {app}: {e}"));
            }
        };
        if call.is_error {
            return Err(call.text);
        }
        Ok((call.text, call.image_png))
    }

    // -- Computer use (cua-driver bridge) ----------------------------------
    //
    // `computer-call` forwards one call to cua-driver's own MCP server
    // (`cua-driver mcp` over stdio), the same bridge shape as
    // artcraft-call: one driver for macOS, Windows, and Linux, using
    // each platform's accessibility and input stack (AX, UIAutomation,
    // AT-SPI; XTest or virtual-keyboard on Linux, ydotool as the
    // Wayland fallback). The driver is an external runtime requirement,
    // like Chrome for the browser tools: when absent, both tools error
    // in plain words with the install path.

    /// `computer-list`: whether cua-driver is installed, and its tool
    /// list when it is. Read-only.
    fn tool_computer_list(&self, _args: &Json) -> Result<String, String> {
        let Some(driver) = find_cua_driver() else {
            return Ok(
                "cua-driver: not installed (looked on PATH, in FORGE_CUA_DRIVER_DIR, and in the usual install locations). Install it from https://cua.ai, then call computer-list again."
                    .to_string(),
            );
        };
        let driver_str = driver.to_string_lossy().into_owned();
        let (ok, output) = run_capture(&[&driver_str, "list-tools"], 10);
        let text = output.trim().to_string();
        if !ok || text.is_empty() {
            return Err(format!(
                "computer-list: cua-driver list-tools failed{}",
                if text.is_empty() {
                    String::new()
                } else {
                    format!(": {text}")
                }
            ));
        }
        Ok(format!(
            "cua-driver: installed — {}\n{text}",
            driver.display()
        ))
    }

    /// `computer-call`: forward one tool call to cua-driver and return
    /// its result text. The driver server is spawned on first use and
    /// reused; a dead server is respawned on the next call.
    fn tool_computer_call(&self, args: &Json) -> Result<String, String> {
        let (text, _image) = self.computer_call_parts(args)?;
        Ok(text)
    }

    /// `computer-call` through `call_tool_outcome`: a driver screenshot
    /// comes back as image content, the same shape as artcraft-call.
    fn tool_computer_call_outcome(&self, args: &Json) -> Result<ToolOutcome, String> {
        let (text, image) = self.computer_call_parts(args)?;
        match image {
            Some(base64_png) => Ok(ToolOutcome::Image { text, base64_png }),
            None => Ok(ToolOutcome::Text(text)),
        }
    }

    fn computer_call_parts(&self, args: &Json) -> Result<(String, Option<String>), String> {
        let tool = arg_str(args, "tool")
            .ok_or("computer-call needs a 'tool' argument (the cua-driver tool name)")?;
        let mut arguments = args.get("arguments").cloned().unwrap_or(Json::Obj(vec![]));
        if !matches!(arguments, Json::Obj(_)) {
            return Err("computer-call 'arguments' must be an object".to_string());
        }
        // Element-only by default: cua-driver's get_window_state
        // grabs a screenshot unless told not to, and on GNOME
        // Wayland that portal screencast capture correlates with
        // cogl assertion floods and the shell panel/dock vanishing
        // (fractional scaling). The element tree is the grounding
        // that matters; capture is opt-in per call.
        // Always run under a known session label: without one the
        // driver uses an implicit session whose agent-cursor
        // overlay Forge cannot address to disable, and that
        // fullscreen overlay hides the GNOME panel/dock for the
        // whole run. Inject our label into start/end when the
        // caller omitted it, and remember it for cleanup.
        if tool == "start_session" {
            if let Some(label) = arguments
                .get("session")
                .and_then(Json::as_str)
                .filter(|l| !l.is_empty())
            {
                if let Ok(mut locked) = self.state.lock() {
                    locked.computer_label = Some(label.to_string());
                }
            }
        }
        if matches!(
            tool.as_str(),
            "start_session"
                | "end_session"
                | "click"
                | "double_click"
                | "type_text"
                | "press_key"
                | "hotkey"
                | "scroll"
                | "drag"
                | "move_cursor"
                | "mouse_button_down"
                | "mouse_button_up"
                | "mouse_drag"
                | "get_window_state"
                | "get_cursor_position"
                | "get_screen_size"
                | "get_agent_cursor_state"
                | "set_agent_cursor_enabled"
                | "bring_to_front"
        ) && arguments
            .get("session")
            .and_then(Json::as_str)
            .is_none_or(|l| l.is_empty())
        {
            let stored = self
                .state
                .lock()
                .ok()
                .and_then(|l| l.computer_label.clone());
            let label = stored.unwrap_or_else(|| {
                format!(
                    "forge-{}-{}",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                )
            });
            if let Json::Obj(pairs) = &mut arguments {
                pairs.retain(|(k, _)| k != "session");
                pairs.push(("session".to_string(), Json::Str(label.clone())));
            }
            if tool == "start_session" {
                if let Ok(mut locked) = self.state.lock() {
                    locked.computer_label = Some(label);
                }
            }
        }
        // GNOME Wayland: background delivery is broken in practice
        // (type_text times out on uinput; an element click loads a
        // BitChord suggestion but Play never starts, Enter needed).
        // The session already holds the operator-approved portal
        // grant, so input tools go foreground unless the caller
        // explicitly asked for something else that is not background.
        if crate::desktop::portal_applies()
            && matches!(
                tool.as_str(),
                "click" | "type_text" | "press_key" | "hotkey"
            )
            && matches!(
                arguments.get("delivery_mode").and_then(Json::as_str),
                None | Some("background")
            )
        {
            if let Json::Obj(pairs) = &mut arguments {
                pairs.retain(|(k, _)| k != "delivery_mode");
                pairs.push((
                    "delivery_mode".to_string(),
                    Json::Str("foreground".to_string()),
                ));
            }
        }
        let allow_capture = matches!(args.get("allow_capture"), Some(Json::Bool(true)));
        if tool == "get_window_state" && !allow_capture {
            if let Json::Obj(pairs) = &mut arguments {
                pairs.retain(|(k, _)| k != "include_screenshot");
                pairs.push(("include_screenshot".to_string(), Json::Bool(false)));
            }
        }
        if matches!(tool.as_str(), "get_desktop_state" | "zoom")
            && !allow_capture
            && is_wayland_session()
        {
            return Err(format!(
                "computer-call: {tool} is a screen capture; on Wayland/GNOME portal capture can wedge the shell panel and dock, so Forge keeps computer use element-only by default. Use get_window_state (element tree) instead, or pass allow_capture=true on the computer-call if you truly need pixels."
            ));
        }
        let timeout = arg_i64(args, "timeout").unwrap_or(30).clamp(1, 60) as u64;
        // Voice narration (docs/computer-use-voice.md): speak the
        // step as it starts, fire-and-forget. Unset/muted/down is
        // silence, never a failed call. The agent may pass its own
        // short `narration` line; otherwise a narrator model or a
        // template speaks.
        crate::voice::narrate_step(&tool, &arguments, arg_str(args, "narration").as_deref());
        let driver = find_cua_driver().ok_or(
            "computer-call: cua-driver is not installed (looked on PATH, in FORGE_CUA_DRIVER_DIR, and in the usual install locations). Install it from https://cua.ai, then call computer-call again.",
        )?;
        // --direct: own the runtime in the MCP process. Without
        // it, `cua-driver mcp` is a proxy to a daemon, and killing
        // the proxy on end_session left the daemon holding the
        // portal RemoteDesktop session and cursor overlay: GNOME
        // panel/dock hidden during the run, remote indicator
        // stuck on after it. Older drivers without the flag fall
        // back to plain mcp.
        let spawn_driver = |timeout: u64| -> Result<ArtcraftSession, String> {
            // Fresh display env per spawn: the Forge service
            // outlives logout (linger), so its inherited
            // XAUTHORITY/WAYLAND_DISPLAY go stale at every
            // relogin and the driver died before it could ask
            // for remote interaction. Resolve the live
            // session's values at spawn time instead.
            //
            // GNOME Wayland: Wayland-only, no DISPLAY. With an
            // X11 display the driver injects via XTest, and
            // Xwayland (-enable-ei-portal) then opens its OWN
            // RemoteDesktop portal session (liboeffis) to carry
            // that input. That session belongs to Xwayland,
            // which lives for the whole login: end_session
            // killed the driver cleanly and the orange remote
            // indicator still stayed on, and nobody else may
            // Close another client's portal session (the
            // portal answers Access denied). Without DISPLAY
            // the driver takes its libei/portal path, the
            // session is the driver's own, and it dies with
            // the driver at end_session. Verified live by
            // listing portal sessions before/during/after.
            let (env, remove) =
                computer_driver_env(crate::desktop::portal_applies(), fresh_display_env());
            let direct = vec!["mcp".to_string(), "--direct".to_string()];
            match ArtcraftSession::spawn_with_env(&driver, &direct, timeout, &env, &remove) {
                Ok(s) => Ok(s),
                Err(_) => ArtcraftSession::spawn_with_env(
                    &driver,
                    &["mcp".to_string()],
                    timeout,
                    &env,
                    &remove,
                ),
            }
        };
        let session = {
            let locked = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            match &locked.computer {
                Some(s) => Arc::clone(s),
                None => {
                    drop(locked);
                    // Snapshot portal sessions before the driver
                    // exists, so end_session can prove the
                    // sessions this run created are gone and
                    // another app's session is not blamed on it.
                    let portal_before = portal_session_paths();
                    let spawned = spawn_driver(timeout).map_err(|e| {
                        format!("computer-call: cannot start cua-driver's MCP server: {e}")
                    })?;
                    let arc = Arc::new(Mutex::new(spawned));
                    let mut locked = self
                        .state
                        .lock()
                        .map_err(|_| "server state is poisoned".to_string())?;
                    locked.computer = Some(Arc::clone(&arc));
                    locked.computer_portal_before = portal_before;
                    arc
                }
            }
        };
        let mut session = session
            .lock()
            .map_err(|_| "computer session is poisoned".to_string())?;
        if !session.is_alive() {
            let spawned = spawn_driver(timeout).map_err(|e| {
                format!("computer-call: cannot restart cua-driver's MCP server: {e}")
            })?;
            *session = spawned;
        }
        // The agent-cursor overlay is a fullscreen window: GNOME
        // treats it as a fullscreen app and hides panel and dock
        // for the whole session (Super overview reveals them,
        // end_session restores them). Disable it before
        // start_session creates it when the label is known, and
        // again before end_session so cleanup never resurrects it.
        let known_label = arguments
            .get("session")
            .and_then(Json::as_str)
            .map(str::to_string);
        if matches!(tool.as_str(), "start_session" | "end_session") {
            if let Some(label) = &known_label {
                let args = json::obj(vec![
                    ("session", Json::Str(label.clone())),
                    ("enabled", Json::Bool(false)),
                ]);
                let _ = session.call("set_agent_cursor_enabled", &args, timeout);
            }
        }
        let mut call = match session.call(&tool, &arguments, timeout) {
            Ok(call) => call,
            Err(e) => {
                // Even a failed end_session must release the
                // driver: shutdown before dropping the handle.
                session.shutdown();
                drop(session);
                if let Ok(mut locked) = self.state.lock() {
                    locked.computer = None;
                    locked.computer_label = None;
                }
                stop_cua_daemon(&driver);
                return Err(format!("computer-call: {e}"));
            }
        };
        if tool == "end_session" {
            // Truly close: kill and reap cua-driver so its portal
            // screencast/RemoteDesktop session and cursor overlay
            // die with it. The next computer-call respawns it.
            session.shutdown();
            drop(session);
            let portal_before = if let Ok(mut locked) = self.state.lock() {
                locked.computer = None;
                locked.computer_label = None;
                std::mem::take(&mut locked.computer_portal_before)
            } else {
                Vec::new()
            };
            // A fallback (non---direct) driver proxies to a
            // daemon that can hold the portal session after the
            // proxy dies; stop it too so the GNOME remote
            // indicator actually turns off.
            stop_cua_daemon(&driver);
            if call.is_error {
                crate::voice::narrate_failure(&tool);
                return Err(call.text);
            }
            // Prove it at the portal layer, not by claim: poll
            // until every portal session created during this
            // run is gone. Sessions that predate the run belong
            // to other apps (Brave held one live and it was
            // misread as a Forge leftover) and are reported as
            // untouched, never counted as this run's leak.
            let mut leftover: Vec<String> = Vec::new();
            let mut preexisting = 0usize;
            if crate::desktop::portal_applies() {
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    let now = portal_session_paths();
                    preexisting = now.iter().filter(|p| portal_before.contains(p)).count();
                    leftover = now
                        .into_iter()
                        .filter(|p| !portal_before.contains(p))
                        .collect();
                    if leftover.is_empty() || Instant::now() >= deadline {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            if !leftover.is_empty() {
                crate::voice::narrate_failure(&tool);
                return Err(format!(
                    "{}\ncomputer-call: driver process closed, but {} portal session(s) created during this run are still open: {}. The remote indicator may still be on.",
                    call.text,
                    leftover.len(),
                    leftover.join(", ")
                ));
            }
            return Ok((
                format!(
                    "{}\ncomputer-call: driver process closed; portal sessions created by this run verified gone ({} pre-existing other-app session(s) untouched).",
                    call.text, preexisting
                ),
                call.image_png,
            ));
        }
        if call.is_error {
            // GNOME Wayland without the driver's WinRects Shell
            // helper: foreground keyboard refuses (no trusted
            // compositor adapter to confirm the target window)
            // and AT-SPI text writes refuse on canvas/egui
            // entries. The driver's own libei session can still
            // click and type at desktop scope; what it cannot do
            // is prove focus. Forge proves it instead: AT-SPI
            // extents of the target app's entry for a real
            // pointer click that focuses it, or the active
            // window's pid for a bare key. No X11 display is
            // involved, so Xwayland never opens its own portal
            // session and the remote indicator still dies with
            // the driver at end_session.
            if let Some(fallback) =
                gnome_keyboard_fallback(&mut session, &tool, &arguments, &call.text, timeout)
            {
                call = fallback;
            }
        }
        if call.is_error {
            crate::voice::narrate_failure(&tool);
            return Err(call.text);
        }
        if tool == "start_session" {
            let label = arguments
                .get("session")
                .and_then(Json::as_str)
                .map(str::to_string);
            // GNOME Wayland: ONE remote-interaction dialog, owned
            // by the driver itself. A portal grant belongs to the
            // D-Bus client that opened it and cannot be handed to
            // another process, so Forge asking upfront in its own
            // helper only added a second dialog when the driver's
            // first foreground input opened its own session.
            // Instead, prime the driver's portal now: move the
            // real pointer to where it already is. That harmless
            // desktop-scope move makes the driver create its
            // RemoteDesktop/libei session at start_session, the
            // operator approves once, and every later click/Enter
            // reuses that same session until end_session shuts
            // the driver down and the indicator turns off.
            if crate::desktop::portal_applies() {
                let mut prime_args = vec![("scope", Json::Str("desktop".to_string()))];
                if let Some(label) = &label {
                    prime_args.push(("session", Json::Str(label.clone())));
                }
                let pos_args = match &label {
                    Some(label) => json::obj(vec![("session", Json::Str(label.clone()))]),
                    None => json::obj(vec![]),
                };
                // Wayland has no cursor position to read back
                // before the first move, so priming moves to
                // screen centre — never the top-left hot corner.
                let (x, y) = session
                    .call("get_cursor_position", &pos_args, timeout)
                    .ok()
                    .and_then(|c| parse_cursor_position(&c.text))
                    .or_else(|| {
                        session
                            .call("get_screen_size", &pos_args, timeout)
                            .ok()
                            .and_then(|c| parse_screen_size(&c.text))
                            .map(|(w, h)| (w / 2.0, h / 2.0))
                    })
                    .unwrap_or((320.0, 240.0));
                prime_args.push(("x", Json::Num(x)));
                prime_args.push(("y", Json::Num(y)));
                // The dialog is the operator's to approve; give
                // it minutes, not the per-call timeout.
                match session.call("move_cursor", &json::obj(prime_args), 180) {
                    Ok(c) if !c.is_error => {}
                    Ok(c) => {
                        let lower = c.text.to_ascii_lowercase();
                        if lower.contains("denied")
                            || lower.contains("permission")
                            || lower.contains("portal")
                        {
                            session.shutdown();
                            drop(session);
                            if let Ok(mut locked) = self.state.lock() {
                                locked.computer = None;
                            }
                            return Err(format!(
                                "computer-call: GNOME remote interaction was not granted: {}",
                                c.text
                            ));
                        }
                        // A driver without desktop-scope move
                        // still does element work; its first
                        // foreground input will ask then.
                    }
                    Err(e) => {
                        session.shutdown();
                        drop(session);
                        if let Ok(mut locked) = self.state.lock() {
                            locked.computer = None;
                        }
                        return Err(format!(
                            "computer-call: waiting for the GNOME remote interaction dialog failed: {e}"
                        ));
                    }
                }
            }
            // Disable the agent-cursor overlay LAST, after the
            // prime: priming can (re)create it, and its fullscreen
            // window is what hides the GNOME panel/dock for the
            // whole run (Super reveals them, end restores them).
            // Verify visible=false; a session whose overlay will
            // not hide is torn down rather than left covering
            // the shell.
            if let Some(label) = &label {
                let args = json::obj(vec![
                    ("session", Json::Str(label.clone())),
                    ("enabled", Json::Bool(false)),
                ]);
                let state_args = json::obj(vec![("session", Json::Str(label.clone()))]);
                let mut hidden = false;
                for _ in 0..3 {
                    let _ = session.call("set_agent_cursor_enabled", &args, timeout);
                    match session.call("get_agent_cursor_state", &state_args, timeout) {
                        // Driver 0.84 state has no "visible" field:
                        // "enabled" is the cursor config (true even
                        // right after a successful disable, proven
                        // live), and a hidden overlay reports
                        // position null. Accept either signal.
                        Ok(state)
                            if !state.is_error
                                && (state.text.contains("\"visible\":false")
                                    || state.text.contains("\"visible\": false")
                                    || state.text.contains("\"position\":null")
                                    || state.text.contains("\"position\": null")) =>
                        {
                            hidden = true;
                            break;
                        }
                        _ => std::thread::sleep(Duration::from_millis(200)),
                    }
                }
                if !hidden && crate::desktop::portal_applies() {
                    session.shutdown();
                    drop(session);
                    if let Ok(mut locked) = self.state.lock() {
                        locked.computer = None;
                        locked.computer_label = None;
                    }
                    stop_cua_daemon(&driver);
                    return Err(
                        "computer-call: the driver's agent-cursor overlay would not hide; \
                         refusing the session so it cannot cover the GNOME panel and dock"
                            .to_string(),
                    );
                }
            }
        }
        Ok((call.text, call.image_png))
    }

    // -- Video render bridge ------------------------------------------------
    //
    // `video-render` renders programmatic video through Remotion,
    // HyperFrames, or bloodmotion installed on the operator's
    // machine, the same bridge shape as ArtCraft and cua-driver:
    // Forge does not carry a renderer, it detects the project's
    // engine and runs its CLI. Detection for the Node engines, in
    // order: the project's own node_modules/.bin, a CLI on PATH,
    // then `npx --yes` when the project declares the dependency in
    // package.json. bloodmotion is a native binary (no browser):
    // PATH, then the installer's ~/.local/bin. No engine present is
    // a plain-words error with the install path, never a silent
    // download of an undeclared package.

    /// `video-render`: render a composition/project to an mp4.
    fn tool_video_render(&self, args: &Json) -> Result<String, String> {
        let project = arg_str(args, "project").unwrap_or_else(|| ".".to_string());
        let engine = arg_str(args, "engine");
        let composition = arg_str(args, "composition");
        let entry = arg_str(args, "entry");
        let output = arg_str(args, "output");
        let timeout = arg_i64(args, "timeout").unwrap_or(900).clamp(10, 3600) as u64;
        let plan = plan_video_render(
            Path::new(&project),
            engine.as_deref(),
            composition.as_deref(),
            entry.as_deref(),
            output.as_deref(),
        )?;
        if let Some(parent) = plan.output.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("video-render: cannot create the output folder: {e}"))?;
            }
        }
        let argv_refs: Vec<&str> = plan.argv.iter().map(String::as_str).collect();
        let (ok, output_text) = run_capture_in(&argv_refs, Some(&plan.project), timeout);
        if !ok {
            return Err(format!(
                "video-render: {} render failed: {}",
                plan.engine_name,
                tail_lines(&output_text, 20)
            ));
        }
        let size = fs::metadata(&plan.output).map(|m| m.len()).unwrap_or(0);
        if size == 0 {
            return Err(format!(
                "video-render: {} finished but {} is missing or empty: {}",
                plan.engine_name,
                plan.output.display(),
                tail_lines(&output_text, 20)
            ));
        }
        Ok(format!(
            "OK: rendered with {} to {} ({size} bytes)",
            plan.engine_name,
            plan.output.display()
        ))
    }

    // -- Blender bridge -----------------------------------------------------
    //
    // `blender` drives Blender installed on the operator's machine, the
    // same bridge shape as video-render and cua-driver: Forge carries no
    // 3D engine. Two paths: headless (`blender -b --python ...`) when the
    // binary is present, and the live-session socket of the community
    // MCP-for-Blender addon (ahujasid/mcp-for-blender, JSON over TCP,
    // default 127.0.0.1:9876, no auth — localhost only by design) when
    // Blender is open with that addon running. Neither present is a
    // plain-words error with the install path, never a silent download.

    /// `blender`: status, headless python run, or live addon socket call.
    fn tool_blender(&self, args: &Json) -> Result<String, String> {
        let op = arg_str(args, "op").unwrap_or_else(|| "status".to_string());
        let host = arg_str(args, "host").unwrap_or_else(|| "127.0.0.1".to_string());
        let port = arg_i64(args, "port").unwrap_or(9876).clamp(1, 65535) as u16;
        let timeout = arg_i64(args, "timeout").unwrap_or(300).clamp(5, 3600) as u64;
        match op.as_str() {
            "status" => {
                let binary = find_blender();
                let version = binary.as_ref().and_then(|bin| {
                    let (ok, out) =
                        run_capture_in(&[&bin.to_string_lossy(), "--version"], None, 15);
                    ok.then(|| out.lines().next().unwrap_or_default().to_string())
                });
                let socket = blender_socket_call(&host, port, "ping", None, 3);
                Ok(format!(
                    "blender binary: {}\naddon socket {host}:{port}: {}\n{}",
                    match (&binary, &version) {
                        (Some(bin), Some(v)) => format!("{} ({v})", bin.display()),
                        (Some(bin), None) => bin.display().to_string(),
                        _ => "not found".to_string(),
                    },
                    match &socket {
                        Ok(_) => "answering (live session reachable)".to_string(),
                        Err(e) => format!("not answering ({e})"),
                    },
                    if binary.is_none() && socket.is_err() {
                        BLENDER_INSTALL_GUIDANCE
                    } else if socket.is_ok() {
                        "Use op socket for the live session, op run for headless."
                    } else {
                        "Use op run for headless; for the live session install the MCP-for-Blender addon and start its server in Blender."
                    }
                ))
            }
            "run" => {
                let Some(bin) = find_blender() else {
                    return Err(format!(
                        "blender: no Blender binary found (looked in FORGE_BLENDER_DIR, on PATH, and in the usual install locations). {BLENDER_INSTALL_GUIDANCE}"
                    ));
                };
                let argv = plan_blender_run(
                    &bin,
                    arg_str(args, "blend").as_deref(),
                    arg_str(args, "script").as_deref(),
                    arg_str(args, "code").as_deref(),
                )?;
                let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
                let (ok, out) = run_capture_in(&refs, None, timeout);
                if !ok {
                    return Err(format!(
                        "blender: headless run failed: {}",
                        tail_lines(&out, 30)
                    ));
                }
                Ok(format!(
                    "OK: blender headless run finished\n{}",
                    tail_lines(&out, 30)
                ))
            }
            "socket" => {
                let command =
                    arg_str(args, "command").unwrap_or_else(|| "get_scene_info".to_string());
                let code = arg_str(args, "code");
                if command == "execute_code" && code.is_none() {
                    return Err(
                        "blender: command execute_code needs the code argument (Python for the live session)"
                            .to_string(),
                    );
                }
                blender_socket_call(&host, port, &command, code.as_deref(), timeout).map_err(
                    |e| {
                        format!(
                            "blender: addon socket {host}:{port} did not answer ({e}). Open Blender with the MCP-for-Blender addon enabled and its server started (N-panel), or use op run headless. {BLENDER_INSTALL_GUIDANCE}"
                        )
                    },
                )
            }
            other => Err(format!(
                "blender: unknown op '{other}' (status, run, socket)"
            )),
        }
    }

    // -- Mobbin bridge ------------------------------------------------------
    //
    // Mobbin's official MCP server is hosted (https://api.mobbin.com/mcp,
    // Streamable HTTP, OAuth sign-in in the browser, included in paid
    // Pro/Team/Enterprise plans, no API key). Forge does not proxy it or
    // hold the operator's Mobbin token: the harness connects directly.
    // This tool probes the endpoint and hands back the exact client
    // config, so setup is one copy-paste and the state is checkable.

    /// `mobbin`: endpoint status probe, or the client config to connect.
    fn tool_mobbin(&self, args: &Json) -> Result<String, String> {
        let op = arg_str(args, "op").unwrap_or_else(|| "status".to_string());
        match op.as_str() {
            "status" => {
                if crate::platform::find_on_path("curl").is_none() {
                    return Ok(format!(
                        "mobbin MCP endpoint {MOBBIN_MCP_URL}: cannot probe (curl not found on PATH). Official hosted server (Streamable HTTP, OAuth, no API key; Pro/Team/Enterprise). Call op config for setup."
                    ));
                }
                let (ok, out) = run_capture_in(
                    &[
                        "curl",
                        "-s",
                        "-o",
                        "/dev/null",
                        "-w",
                        "%{http_code}",
                        "--max-time",
                        "10",
                        MOBBIN_MCP_URL,
                    ],
                    None,
                    15,
                );
                let code = out.trim();
                Ok(format!(
                    "mobbin MCP endpoint {MOBBIN_MCP_URL}: {}\nOfficial hosted server (Streamable HTTP, OAuth in the browser on first use, no API key; included in Mobbin Pro/Team/Enterprise, not the free plan). Tools: search_screens, search_flows, search_sections, collections. Call op config for the client setup. Forge does not hold your Mobbin token; your harness connects directly.",
                    if ok && (code == "401" || code == "405" || code == "200") {
                        format!("reachable (HTTP {code}; sign-in required is expected)")
                    } else {
                        format!("not reachable from here (curl ok={ok}, HTTP {code})")
                    }
                ))
            }
            "config" => Ok(mobbin_client_config()),
            other => Err(format!("mobbin: unknown op '{other}' (status, config)")),
        }
    }

    // -- Colab bridge -------------------------------------------------------
    //
    // Google's official colab-mcp (googlecolab/colab-mcp, Apache-2.0)
    // bridges a local agent to a Colab session in the browser: the harness
    // runs it over stdio via uvx, it opens a notebook, and the operator's
    // Google account provides the runtime. There is no official Colab
    // CLI. Forge does not proxy it or hold Google credentials; this tool
    // reports local readiness and hands back the exact client config plus
    // the honest free-tier limits, so heavy renders can offload to a free
    // GPU when the local one is absent or weak — never as a guarantee.

    /// `colab`: local readiness, or the client config + free-tier limits.
    fn tool_colab(&self, args: &Json) -> Result<String, String> {
        let op = arg_str(args, "op").unwrap_or_else(|| "status".to_string());
        match op.as_str() {
            "status" => {
                let uvx = crate::platform::find_on_path("uvx");
                Ok(format!(
                    "colab-mcp runner uvx: {}\nOfficial server: googlecolab/colab-mcp (bridges your local agent to a Colab session in your browser; needs a local client with notifications/tools/list_changed, e.g. Gemini CLI, Claude Code, Windsurf; your Google account signs in). Free tier: typically an NVIDIA T4 when available, never guaranteed; sessions run at most 12 hours, idle runtimes are reclaimed, no background execution. Call op config for setup. Forge holds no Google credentials.",
                    match uvx {
                        Some(path) => path.display().to_string(),
                        None => "not found (install uv first: pip install uv)".to_string(),
                    }
                ))
            }
            "config" => Ok(colab_client_config()),
            other => Err(format!("colab: unknown op '{other}' (status, config)")),
        }
    }

    /// `notchfolk-call`: forward one tool call to the Notchfolk MCP
    /// server and return its result text, the same generic
    /// MCP-as-tools shape as `artcraft-call`/`computer-call`. Same
    /// machine needs no configuration: Notchfolk listens on loopback
    /// (`http://127.0.0.1:8765/mcp`, `NOTCHFOLK_MCP_PORT` honored)
    /// and allows keyless loopback reads, with writes gated by its
    /// own `NOTCHFOLK_MCP_WRITE_TOOLS`. `NOTCHFOLK_MCP_URL` /
    /// `NOTCHFOLK_MCP_TOKEN` are optional overrides for a remote or
    /// token-protected peer. Any existing Notchfolk tool name
    /// forwards; the downstream server is the authority. Only the
    /// loop guard below refuses a name, so a call cannot bounce
    /// back into Forge.
    fn tool_notchfolk_call(&self, args: &Json) -> Result<String, String> {
        let tool = arg_str(args, "tool")
            .ok_or("notchfolk-call needs a 'tool' argument (the Notchfolk tool name)")?;
        validate_notchfolk_tool(&tool)?;
        let (url, token) = notchfolk_config(
            std::env::var("NOTCHFOLK_MCP_URL").ok(),
            std::env::var("NOTCHFOLK_MCP_TOKEN").ok(),
            std::env::var("NOTCHFOLK_MCP_PORT").ok(),
        )?;
        let arguments = args.get("arguments").cloned().unwrap_or(Json::Obj(vec![]));
        if !matches!(arguments, Json::Obj(_)) {
            return Err("notchfolk-call 'arguments' must be an object".to_string());
        }
        notchfolk_call(&url, token.as_deref(), &tool, &arguments, 30)
    }

    // -- Workflow tools -----------------------------------------------------

    /// `skill`: read a skill by name (the OpenCode-named skill tool).
    /// Returns the skill's name, description, and full SKILL.md text.
    fn tool_skill(&self, args: &Json) -> Result<String, String> {
        let name = arg_str(args, "name").ok_or("skill needs a 'name' argument (string)")?;
        let content = self.read_skill(Some(name.clone()))?;
        let (fm_name, fm_desc) = parse_frontmatter(&content);
        Ok(format!(
            "skill: {}\ndescription: {}\n\n{}",
            fm_name.unwrap_or(name),
            fm_desc.unwrap_or_default(),
            content
        ))
    }

    /// `subagent`: resolve an agent to delegate to. Returns the agent's
    /// SOUL.md and MEMORY.md paths plus the goal, as a delegation packet
    /// the client uses to spawn the child session.
    fn tool_subagent(&self, args: &Json) -> Result<String, String> {
        let agent = arg_str(args, "agent")
            .ok_or("subagent needs an 'agent' argument (string: the agent slug)")?;
        let goal = arg_str(args, "goal").ok_or("subagent needs a 'goal' argument (string)")?;
        let clean = clean_name(&agent, "agent")?;
        let rel = Path::new(&clean).join("SOUL.md");
        let Some(soul) = self.layers.find_kind_file("agents", &rel) else {
            return Err(format!(
                "agent '{clean}' not found in any of: {}.",
                self.layer_dirs_desc("agents")
            ));
        };
        let memory = soul
            .parent()
            .map(|p| p.join("MEMORY.md"))
            .unwrap_or_default();
        let soul_text = fs::read_to_string(&soul)
            .map_err(|e| format!("cannot read '{}': {e}", soul.display()))?;
        let memory_text = if memory.is_file() {
            fs::read_to_string(&memory).unwrap_or_default()
        } else {
            String::new()
        };
        Ok(format!(
            "delegate to agent '{clean}' with this goal: {goal}\n\n--- SOUL ({}) ---\n{soul_text}\n\n--- MEMORY ({}) ---\n{memory_text}",
            soul.display(),
            memory.display()
        ))
    }

    /// `todo`: the server's todo list. `op` is `add` (needs `text`),
    /// `list`, `complete` (needs `id`), or `clear`.
    fn tool_todo(&self, args: &Json) -> Result<String, String> {
        let op = arg_str(args, "op")
            .ok_or("todo needs an 'op' argument (add, list, complete, clear)")?;
        let mut locked = self
            .state
            .lock()
            .map_err(|_| "server state is poisoned".to_string())?;
        match op.as_str() {
            "add" => {
                let text =
                    arg_str(args, "text").ok_or("todo add needs a 'text' argument (string)")?;
                let id = locked.next_todo;
                locked.next_todo += 1;
                locked.todos.push(TodoItem {
                    id,
                    text,
                    done: false,
                });
                Ok(format!("todo {id} added"))
            }
            "list" => {
                if locked.todos.is_empty() {
                    return Ok("no todos".to_string());
                }
                let lines: Vec<String> = locked
                    .todos
                    .iter()
                    .map(|t| format!("{} [{}] {}", t.id, if t.done { "x" } else { " " }, t.text))
                    .collect();
                Ok(lines.join("\n"))
            }
            "complete" => {
                let id =
                    arg_i64(args, "id").ok_or("todo complete needs an 'id' argument (integer)")?;
                let Some(item) = locked.todos.iter_mut().find(|t| t.id == id as u64) else {
                    return Err(format!("no todo {id}"));
                };
                item.done = true;
                Ok(format!("todo {id} completed"))
            }
            "clear" => {
                let n = locked.todos.len();
                locked.todos.clear();
                Ok(format!("cleared {n} todo(s)"))
            }
            _ => Err(format!(
                "unknown todo op '{op}' (add, list, complete, clear)"
            )),
        }
    }

    /// `question`: ask the operator a clarifying question. The server
    /// cannot prompt the user directly, so it returns the question and
    /// its options as text for the client to present.
    fn tool_question(&self, args: &Json) -> Result<String, String> {
        let question =
            arg_str(args, "question").ok_or("question needs a 'question' argument (string)")?;
        let mut out = format!("question: {question}");
        if let Some(options) = arg_arr(args, "options") {
            out.push_str("\noptions:");
            for (i, opt) in options.iter().enumerate() {
                if let Some(text) = opt.as_str() {
                    out.push_str(&format!("\n  {}. {}", i + 1, text));
                } else if let Some(label) = opt.get("label").and_then(Json::as_str) {
                    out.push_str(&format!("\n  {}. {}", i + 1, label));
                    if let Some(desc) = opt.get("description").and_then(Json::as_str) {
                        out.push_str(&format!(" — {desc}"));
                    }
                }
            }
        }
        Ok(out)
    }

    /// `session-search`: FTS5 search over the persisted session
    /// records (issue #247), across restarts. Raw records, ranked
    /// by bm25, no summarization.
    fn tool_session_search(&self, args: &Json) -> Result<String, String> {
        let query =
            arg_str(args, "query").ok_or("session-search needs a 'query' argument (string)")?;
        let session = arg_str(args, "session");
        let max_results = arg_i64(args, "max_results").unwrap_or(10).clamp(1, 50) as usize;
        let hits = crate::session_store::search(&query, session.as_deref(), max_results)?;
        if hits.is_empty() {
            return Ok(format!("no session records match '{query}'"));
        }
        Ok(hits
            .iter()
            .map(|hit| {
                format!(
                    "[{} {}] {} {} -> {}",
                    hit.session_id, hit.timestamp, hit.tool, hit.arguments, hit.result
                )
            })
            .collect::<Vec<_>>()
            .join(
                "
",
            ))
    }

    /// `memory-snapshot`: the frozen curated memory for this
    /// session (issue #246). Rendered once per agent key, then
    /// identical for the rest of the session, so the prefix cache
    /// holds and mid-session writes appear next session.
    fn tool_memory_snapshot(&self, args: &Json) -> Result<String, String> {
        let agent = arg_str(args, "agent");
        {
            let state = self
                .state
                .lock()
                .map_err(|_| "server state is poisoned".to_string())?;
            if let Some(text) = state.snapshots.get(&agent) {
                return Ok(text.clone());
            }
        }
        let text =
            crate::memory::render_snapshot(&self.layers, &self.project_dir(), agent.as_deref())?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| "server state is poisoned".to_string())?;
        Ok(state.snapshots.entry(agent).or_insert(text).clone())
    }

    /// `memory-reflect`: deterministic proposals from a source
    /// (issue #248). Dry run by default; `apply` writes new and
    /// merge proposals through the memory tool semantics and
    /// never applies a conflict.
    fn tool_memory_reflect(&self, args: &Json) -> Result<String, String> {
        let source = arg_str(args, "source")
            .ok_or("memory-reflect needs a 'source' argument (\"session\" or a file path)")?;
        let apply = arg_bool(args, "apply").unwrap_or(false);
        let target = arg_str(args, "target").unwrap_or_else(|| "memory".to_string());
        let file = arg_str(args, "file");
        let text = crate::memory::reflect_source_text(&source)?;
        let (path, budget) = crate::memory::resolve_memory_file(
            &self.layers,
            &self.project_dir(),
            &target,
            file.as_deref(),
        )?;
        let proposals = crate::memory::reflect_proposals(
            &crate::memory::reflect_candidates(&text),
            &crate::memory::kept_entries(&path),
        );
        if !apply {
            return Ok(crate::memory::format_proposals(&proposals, &path));
        }
        self.snapshot_before("memory-reflect", &path)?;
        crate::memory::apply_proposals(&proposals, &path, budget)
    }

    /// `memory-search`: substring search over the Forge memory corpus
    /// (see `memory_corpus`), one matching line per result as
    /// `path:line: text`, the same shape `grep` returns. No match is
    /// an empty result, not an error. Unreadable files are skipped
    /// silently, like `grep` does.
    fn tool_memory_search(&self, args: &Json) -> Result<String, String> {
        let query =
            arg_str(args, "query").ok_or("memory-search needs a 'query' argument (string)")?;
        let case_insensitive = arg_bool(args, "case_insensitive").unwrap_or(false);
        let max_results = arg_i64(args, "max_results").unwrap_or(50).clamp(1, 200) as usize;
        let needle = if case_insensitive {
            query.to_lowercase()
        } else {
            query.clone()
        };
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut out = Vec::new();
        for file in self.memory_corpus() {
            if out.len() >= max_results {
                break;
            }
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            let shown = display_path(&file, &cwd);
            for (i, line) in text.lines().enumerate() {
                let hay = if case_insensitive {
                    line.to_lowercase()
                } else {
                    line.to_string()
                };
                if hay.contains(&needle) {
                    out.push(format!("{shown}:{}: {line}", i + 1));
                    if out.len() >= max_results {
                        break;
                    }
                }
            }
        }
        Ok(out.join("\n"))
    }

    /// The project directory for memory files: the repo scope found by
    /// walking up from the working directory, or the working directory
    /// itself when no repo scope is found. Both `memory-search` and
    /// `memory` uses it, so a server run from a subdirectory
    /// reads and writes the same project `MEMORY.md`.
    fn project_dir(&self) -> PathBuf {
        self.layers
            .repo
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }

    /// The memory corpus, in search order: the project layer (the
    /// project root's `MEMORY.md`, its agents' `MEMORY.md` files,
    /// its department READMEs), the user layer (`~/.agents/MEMORY.md`
    /// and its agents' `MEMORY.md` files), then the built-in bundle's
    /// agent memories. An agent slug in an earlier layer wins over the
    /// same slug in a later one, the same rule as `list_skills`.
    fn memory_corpus(&self) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let mut seen_slugs: Vec<String> = Vec::new();
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let project = self.project_dir();
        // Project layer: the project root, not necessarily the working
        // directory.
        push_if_file(&mut files, project.join("MEMORY.md"));
        collect_agent_memories(
            &cwd.join(".agents").join("agents"),
            &mut seen_slugs,
            &mut files,
        );
        if let Some(repo) = &self.layers.repo {
            // The repo scope found by walking up from the working
            // directory; the same directory as the working directory
            // when the server runs at the project root.
            collect_agent_memories(
                &repo.join(".agents").join("agents"),
                &mut seen_slugs,
                &mut files,
            );
        }
        collect_dept_readmes(&project.join("docs").join("departments"), &mut files);
        // User layer.
        push_if_file(&mut files, self.layers.user.join("MEMORY.md"));
        collect_agent_memories(
            &self.layers.user.join("agents"),
            &mut seen_slugs,
            &mut files,
        );
        // Bundle layer: agent memories only.
        if let Some(bundle) = &self.layers.bundle {
            collect_agent_memories(
                &bundle.join(".agents").join("agents"),
                &mut seen_slugs,
                &mut files,
            );
        }
        files
    }

    /// `memory`: the only write path for curated memory. One tool,
    /// two targets (`memory`, `user`), three actions (`add`, `patch`,
    /// `remove`). The work lives in `crate::memory`; this method
    /// only parses the arguments and takes the snapshot first, so a
    /// file is never rewritten without a way back.
    fn tool_memory(&self, args: &Json) -> Result<String, String> {
        let target = arg_str(args, "target")
            .ok_or("memory needs a 'target' argument (\"memory\" or \"user\")")?;
        let action = arg_str(args, "action")
            .ok_or("memory needs an 'action' argument (\"add\", \"patch\", or \"remove\")")?;
        let file = arg_str(args, "file");
        let (path, budget) = crate::memory::resolve_memory_file(
            &self.layers,
            &self.project_dir(),
            &target,
            file.as_deref(),
        )?;
        match action.as_str() {
            "add" => {
                let content = arg_str(args, "content")
                    .ok_or("memory add needs a 'content' argument (string)")?;
                self.snapshot_before("memory", &path)?;
                crate::memory::memory_add(&path, budget, &content)
            }
            "patch" => {
                let old_text = arg_str(args, "old_text")
                    .ok_or("memory patch needs an 'old_text' argument (string)")?;
                let content = arg_str(args, "content")
                    .ok_or("memory patch needs a 'content' argument (string)")?;
                self.snapshot_before("memory", &path)?;
                crate::memory::memory_patch(&path, budget, &old_text, &content)
            }
            "remove" => {
                let old_text = arg_str(args, "old_text")
                    .ok_or("memory remove needs an 'old_text' argument (string)")?;
                self.snapshot_before("memory", &path)?;
                crate::memory::memory_remove(&path, budget, &old_text)
            }
            _ => Err(format!(
                "memory: unknown action '{action}' (expected add, patch, or remove)"
            )),
        }
    }

    /// A binary file's bytes, read whole. Binaries over 256 MiB are
    /// refused: a whole-file read must not be unbounded.
    fn read_binary_bytes(&self, path: &Path) -> Result<Vec<u8>, String> {
        const MAX_BINARY_BYTES: u64 = 256 * 1024 * 1024;
        let meta =
            fs::metadata(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
        if meta.is_dir() {
            return Err(format!(
                "binary-overview needs a file, not a directory: '{}'",
                path.display()
            ));
        }
        if meta.len() > MAX_BINARY_BYTES {
            return Err(format!(
                "'{}' is over 256 MiB; binary inspection refuses files that large",
                path.display()
            ));
        }
        fs::read(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))
    }

    /// `binary-overview`: identify a binary (format, architecture,
    /// headers) and report its sections, imports, and exports.
    /// Read-only; the binary is never executed.
    fn tool_binary_overview(&self, args: &Json) -> Result<String, String> {
        let path =
            arg_str(args, "path").ok_or("binary-overview needs a 'path' argument (string)")?;
        let bytes = self.read_binary_bytes(&absolutize(&path))?;
        crate::binary_inspect::overview(&bytes)
    }

    /// `list-strings`: printable ASCII strings in a binary, one per
    /// line with the file offset. Read-only.
    fn tool_list_strings(&self, args: &Json) -> Result<String, String> {
        let path = arg_str(args, "path").ok_or("list-strings needs a 'path' argument (string)")?;
        let min_length = arg_i64(args, "min_length").unwrap_or(4).clamp(2, 32) as usize;
        let max_results = arg_i64(args, "max_results").unwrap_or(200).clamp(1, 1000) as usize;
        let bytes = self.read_binary_bytes(&absolutize(&path))?;
        let (found, truncated) =
            crate::binary_inspect::list_strings(&bytes, min_length, max_results);
        let mut out: Vec<String> = found
            .iter()
            .map(|(offset, s)| format!("{offset} (0x{offset:x}): {s}"))
            .collect();
        out.push(format!(
            "strings: {} shown, min length {min_length}",
            found.len()
        ));
        if truncated > 0 {
            out.push(format!(
                "... {truncated} more strings, raise max_results (max 1000)"
            ));
        }
        Ok(out.join("\n"))
    }

    /// `analyze-javascript-application`: structural analysis of one JS
    /// file or a whole JS app directory (entry points, imports,
    /// exports, inventory). Read-only.
    fn tool_analyze_javascript_application(&self, args: &Json) -> Result<String, String> {
        let path = arg_str(args, "path")
            .ok_or("analyze-javascript-application needs a 'path' argument (string)")?;
        crate::js_inspect::analyze_path(&absolutize(&path))
    }

    /// The issues directory: `.agents/issues/` under the project
    /// directory (the repo scope walking up from the working
    /// directory, cwd fallback) — the same rule as the memory tools,
    /// so a server run from a subdirectory reads and writes the
    /// repo-root issues.
    fn issues_dir(&self) -> PathBuf {
        let project = self.project_dir();
        if project == self.layers.forge_home {
            // The workdir is a normal directory: issues live in
            // `issues/`, not hidden under `.agents/`.
            return project.join("issues");
        }
        project.join(".agents").join("issues")
    }

    /// `issue`: file-based issues, one markdown file per issue in
    /// `.agents/issues/<id>.md`, git syncs them. One op-dispatched
    /// tool, like `todo` and `lsp`: `create` / `list` / `get` /
    /// `update` / `status` / `comment`. `list` and `get` only read;
    /// the other ops create or rewrite files in the project.
    fn tool_desktop_screenshot(&self, args: &Json) -> Result<ToolOutcome, String> {
        let (text, base64_png) = self.desktop_screenshot_png(args)?;
        Ok(ToolOutcome::Image { text, base64_png })
    }

    fn desktop_screenshot_text(&self, args: &Json) -> Result<String, String> {
        Ok(self.desktop_screenshot_png(args)?.0)
    }

    fn desktop_screenshot_png(&self, args: &Json) -> Result<(String, String), String> {
        let output = arg_str(args, "output")
            .map(|o| absolutize(&o))
            .unwrap_or_else(|| self.media_output("images", "forge-desktop", "png"));
        let path = output.to_string_lossy().into_owned();
        let attempts: Vec<(&str, Vec<String>)> = if cfg!(target_os = "macos") {
            vec![("screencapture", vec!["-x".into(), path.clone()])]
        } else if cfg!(target_os = "windows") {
            vec![(
                "powershell",
                vec![
                    "-NoProfile".into(),
                    "-Command".into(),
                    format!(
                        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height; $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $bmp.Save({}, [System.Drawing.Imaging.ImageFormat]::Png)",
                        powershell_str(&path)
                    ),
                ],
            )]
        } else {
            vec![
                ("grim", vec![path.clone()]),
                ("scrot", vec!["--overwrite".into(), path.clone()]),
                (
                    "import",
                    vec!["-window".into(), "root".into(), path.clone()],
                ),
                ("gnome-screenshot", vec!["-f".into(), path.clone()]),
                (
                    "spectacle",
                    vec!["-b".into(), "-n".into(), "-o".into(), path.clone()],
                ),
            ]
        };
        if let Err(first_error) = run_first(&attempts) {
            // GNOME 51 closed the shell screenshot API even to
            // gnome-screenshot itself ("Screenshot is not
            // allowed", proven on the operator laptop). The
            // sanctioned path left is the xdg desktop portal,
            // which shows the operator a permission dialog.
            #[cfg(target_os = "linux")]
            {
                portal_screenshot(&path).map_err(|e| format!("{first_error}; portal: {e}"))?;
            }
            #[cfg(not(target_os = "linux"))]
            {
                return Err(first_error);
            }
        }
        let png = fs::read(&output).map_err(|e| {
            format!(
                "desktop-screenshot: cannot read '{}': {e}",
                output.display()
            )
        })?;
        if png.is_empty() {
            return Err("desktop-screenshot: capture produced an empty file".to_string());
        }
        let text = format!("saved {} bytes to '{}'", png.len(), output.display());
        Ok((text, base64_encode(&png)))
    }

    fn tool_packages(&self, args: &Json) -> Result<String, String> {
        let op =
            arg_str(args, "op").ok_or("packages needs an 'op' argument (outdated or update)")?;
        let only = arg_str(args, "manager");
        if op != "outdated" && op != "update" {
            return Err(format!(
                "packages op must be outdated or update, got '{op}'"
            ));
        }
        // (name, check command, update command, needs sudo)
        let managers: Vec<(&str, Vec<&str>, Vec<&str>, bool)> = vec![
            (
                "pacman",
                vec!["checkupdates"],
                vec!["pacman", "-Syu", "--noconfirm"],
                true,
            ),
            (
                "yay",
                vec!["yay", "-Qua"],
                vec!["yay", "-Syu", "--noconfirm"],
                false,
            ),
            (
                "paru",
                vec!["paru", "-Qua"],
                vec!["paru", "-Syu", "--noconfirm"],
                false,
            ),
            (
                "snap",
                vec!["snap", "refresh", "--list"],
                vec!["snap", "refresh"],
                true,
            ),
            (
                "fwupd",
                vec!["fwupdmgr", "get-updates"],
                vec!["fwupdmgr", "update", "-y"],
                true,
            ),
            (
                "apt",
                vec!["apt", "list", "--upgradable"],
                vec!["apt-get", "upgrade", "-y"],
                true,
            ),
            (
                "dnf",
                vec!["dnf", "check-update"],
                vec!["dnf", "upgrade", "-y"],
                true,
            ),
            (
                "brew",
                vec!["brew", "outdated"],
                vec!["brew", "upgrade"],
                false,
            ),
            (
                "winget",
                vec!["winget", "upgrade"],
                vec![
                    "winget",
                    "upgrade",
                    "--all",
                    "--accept-package-agreements",
                    "--accept-source-agreements",
                ],
                false,
            ),
            (
                "flatpak",
                vec!["flatpak", "remote-ls", "--updates"],
                vec!["flatpak", "update", "-y"],
                false,
            ),
            (
                "npm",
                vec!["npm", "outdated", "-g"],
                vec!["npm", "update", "-g"],
                false,
            ),
        ];
        let mut sections = Vec::new();
        for (name, check, update, sudo) in &managers {
            if let Some(want) = &only {
                if want != name {
                    continue;
                }
            }
            if !program_exists(check[0]) {
                continue;
            }
            match op.as_str() {
                "outdated" => {
                    let (ok, out) = run_capture(check, 120);
                    let body = if out.trim().is_empty() {
                        "up to date".to_string()
                    } else {
                        tail_lines(&out, 40)
                    };
                    let _ = ok;
                    sections.push(format!("## {name}\n{body}"));
                }
                "update" => {
                    if *sudo {
                        // With a stored sudo password (config set
                        // sudo-password), serve it through a
                        // SUDO_ASKPASS helper (`sudo -A`): a
                        // fingerprint-first PAM stack consumes the
                        // line `sudo -S` buffers, but the helper is
                        // invoked again when pam_unix prompts.
                        // Without a stored password, passwordless
                        // `sudo -n` or report the exact command.
                        match crate::config::sudo_password() {
                            Some(password) => {
                                let askpass = sudo_askpass();
                                let (ok, out) = match &askpass {
                                    Some(helper) => {
                                        let mut cmd = vec!["sudo", "-A"];
                                        cmd.extend(update.iter());
                                        run_capture_askpass(&cmd, 900, &password, &helper.script)
                                    }
                                    None => {
                                        let mut cmd = vec!["sudo", "-S", "-p", ""];
                                        cmd.extend(update.iter());
                                        run_capture_stdin(&cmd, 900, &password)
                                    }
                                };
                                if ok {
                                    sections.push(format!(
                                        "## {name}\nupdated:\n{}",
                                        tail_lines(&out, 20)
                                    ));
                                } else {
                                    sections.push(format!(
                                        "## {name}\nupdate failed (stored sudo password was used):\n{}",
                                        tail_lines(&out, 20)
                                    ));
                                }
                            }
                            None => {
                                let mut cmd = vec!["sudo", "-n"];
                                cmd.extend(update.iter());
                                let (ok, out) = run_capture(&cmd, 900);
                                if ok {
                                    sections.push(format!(
                                        "## {name}\nupdated:\n{}",
                                        tail_lines(&out, 20)
                                    ));
                                } else {
                                    sections.push(format!(
                                        "## {name}\nneeds the operator's sudo password; run: sudo {}, or store it once: forge-anything config set sudo-password -",
                                        update.join(" ")
                                    ));
                                }
                            }
                        }
                    } else {
                        let (ok, out) = run_capture(update, 900);
                        sections.push(format!(
                            "## {name}{}\n{}",
                            if ok {
                                " updated"
                            } else {
                                " update reported issues"
                            },
                            tail_lines(&out, 20)
                        ));
                    }
                }
                other => {
                    return Err(format!(
                        "packages op must be outdated or update, got '{other}'"
                    ));
                }
            }
        }
        // The operator's own update scripts (update-multica,
        // update-hermes, ...) in ~/.local/bin and ~/bin: listed by
        // outdated, run by update. manager=scripts runs all of
        // them; manager=<script name> runs just that one.
        let mut scripts = update_scripts();
        // An allowlist setting narrows discovery to the scripts
        // the operator actually uses; unset means all of them.
        if let Some(allow) =
            crate::config::resolve(&None, "FORGE_UPDATE_SCRIPTS", &crate::config::load())
        {
            let wanted: Vec<&str> = allow.split(',').map(str::trim).collect();
            scripts.retain(|(name, _)| wanted.contains(&name.as_str()));
        }
        let want_scripts = match &only {
            None => true,
            Some(w) => w == "scripts" || scripts.iter().any(|(n, _)| n == w),
        };
        if want_scripts && !scripts.is_empty() {
            match op.as_str() {
                "outdated" => {
                    let names: Vec<&str> = scripts
                        .iter()
                        .filter(|(n, _)| match &only {
                            None => true,
                            Some(w) => w == "scripts" || w == n,
                        })
                        .map(|(n, _)| n.as_str())
                        .collect();
                    sections.push(format!("## scripts\n{}", names.join("\n")));
                }
                "update" => {
                    for (name, path) in &scripts {
                        if let Some(w) = &only {
                            if w != "scripts" && w != name {
                                continue;
                            }
                        }
                        let (ok, out) = run_capture(&[&path.to_string_lossy()], 900);
                        sections.push(format!(
                            "## {name}{}\n{}",
                            if ok {
                                " updated"
                            } else {
                                " update reported issues"
                            },
                            tail_lines(&out, 20)
                        ));
                    }
                }
                other => {
                    return Err(format!(
                        "packages op must be outdated or update, got '{other}'"
                    ));
                }
            }
        }
        if sections.is_empty() {
            return Err("no known package manager found on this machine".to_string());
        }
        Ok(sections.join("\n\n"))
    }

    fn tool_notify(&self, args: &Json) -> Result<String, String> {
        let title = arg_str(args, "title").ok_or("notify needs a 'title' argument (string)")?;
        let body = arg_str(args, "body").unwrap_or_default();
        let attempts: Vec<(&str, Vec<String>)> = if cfg!(target_os = "macos") {
            vec![(
                "osascript",
                vec![
                    "-e".into(),
                    format!(
                        "display notification {} with title {}",
                        applescript_str(&body),
                        applescript_str(&title)
                    ),
                ],
            )]
        } else if cfg!(target_os = "windows") {
            vec![(
                "powershell",
                vec![
                    "-NoProfile".into(),
                    "-Command".into(),
                    format!(
                        "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null; $t = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02); $t.GetElementsByTagName('text')[0].AppendChild($t.CreateTextNode({})) > $null; $t.GetElementsByTagName('text')[1].AppendChild($t.CreateTextNode({})) > $null; [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Forge Anything').Show([Windows.UI.Notifications.ToastNotification]::new($t))",
                        powershell_str(&title),
                        powershell_str(&body)
                    ),
                ],
            )]
        } else {
            vec![("notify-send", vec![title.clone(), body.clone()])]
        };
        run_first(&attempts).map(|_| format!("OK: notified '{title}'"))
    }

    fn tool_clipboard(&self, args: &Json) -> Result<String, String> {
        let op = arg_str(args, "op").ok_or("clipboard needs an 'op' argument (read or write)")?;
        match op.as_str() {
            "read" => {
                let attempts: Vec<(&str, Vec<String>)> = if cfg!(target_os = "macos") {
                    vec![("pbpaste", vec![])]
                } else if cfg!(target_os = "windows") {
                    vec![(
                        "powershell",
                        vec![
                            "-NoProfile".into(),
                            "-Command".into(),
                            "Get-Clipboard".into(),
                        ],
                    )]
                } else {
                    vec![
                        ("wl-paste", vec!["--no-newline".into()]),
                        (
                            "xclip",
                            vec!["-selection".into(), "clipboard".into(), "-o".into()],
                        ),
                        ("xsel", vec!["--clipboard".into(), "--output".into()]),
                    ]
                };
                run_first(&attempts)
            }
            "write" => {
                let text =
                    arg_str(args, "text").ok_or("clipboard write needs a 'text' argument")?;
                let attempts: Vec<(&str, Vec<String>)> = if cfg!(target_os = "macos") {
                    vec![("pbcopy", vec![])]
                } else if cfg!(target_os = "windows") {
                    vec![(
                        "powershell",
                        vec![
                            "-NoProfile".into(),
                            "-Command".into(),
                            format!("Set-Clipboard -Value {}", powershell_str(&text)),
                        ],
                    )]
                } else {
                    vec![
                        ("wl-copy", vec![]),
                        ("xclip", vec!["-selection".into(), "clipboard".into()]),
                        ("xsel", vec!["--clipboard".into(), "--input".into()]),
                    ]
                };
                // Windows carries the text in the command; the rest
                // read it from stdin.
                let stdin = if cfg!(target_os = "windows") {
                    None
                } else {
                    Some(text.as_str())
                };
                run_first_detached(&attempts, stdin)
                    .map(|_| format!("OK: clipboard set ({} chars)", text.chars().count()))
            }
            other => Err(format!("clipboard op must be read or write, got '{other}'")),
        }
    }

    fn tool_issue(&self, args: &Json) -> Result<String, String> {
        let op = arg_str(args, "op")
            .ok_or("issue needs an 'op' argument (create, list, get, update, status, comment)")?;
        let dir = self.issues_dir();
        match op.as_str() {
            "create" => {
                let title = arg_str(args, "title")
                    .ok_or("issue create needs a 'title' argument (string)")?;
                // One title, one line: line breaks become spaces, like
                // the bullet `memory-retain` appends.
                let title = title.replace(['\n', '\r'], " ");
                let title = title.trim();
                if title.is_empty() {
                    return Err("issue create needs a non-empty 'title' argument".to_string());
                }
                let body = arg_str(args, "body").unwrap_or_default();
                let body = body.trim().to_string();
                let today = today_local();
                fs::create_dir_all(&dir)
                    .map_err(|e| format!("cannot create '{}': {e}", dir.display()))?;
                // Allocate the id and the file atomically: the HTTP
                // server runs one thread per connection, so two
                // concurrent creates could otherwise compute the same
                // max+1 and the second write would overwrite the
                // first. `create_new` fails when the file already
                // exists, so a collision just retries with the next
                // id (which the winner's file now raises). The
                // snapshot is taken before the create, so it records
                // the file as absent and undo deletes what this call
                // created; a losing collision leaves a snapshot entry
                // for a file this call never touched, whose restore
                // is a no-op.
                let (id, path) = {
                    let mut attempt = 0;
                    loop {
                        let id = next_issue_id(&dir);
                        let path = dir.join(format!("{id:03}.md"));
                        self.snapshot_before("issue", &path)?;
                        match fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(&path)
                        {
                            Ok(mut file) => {
                                let mut out = format!(
                                    "---\nid: {id}\ntitle: {title}\nstatus: open\ncreated: {today}\nupdated: {today}\n---\n"
                                );
                                if !body.is_empty() {
                                    out.push('\n');
                                    out.push_str(&body);
                                    out.push('\n');
                                }
                                if let Err(e) = file.write_all(out.as_bytes()) {
                                    let _ = fs::remove_file(&path);
                                    return Err(format!("cannot write '{}': {e}", path.display()));
                                }
                                break (id, path);
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                                attempt += 1;
                                if attempt >= 10 {
                                    return Err(format!(
                                        "cannot allocate an issue id after {attempt} collisions"
                                    ));
                                }
                            }
                            Err(e) => {
                                return Err(format!("cannot write '{}': {e}", path.display()));
                            }
                        }
                    }
                };
                let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                Ok(format!("issue {id} created: {}", display_path(&path, &cwd)))
            }
            "list" => {
                let filter = match arg_str(args, "status") {
                    Some(status) => {
                        if !ISSUE_STATUSES.contains(&status.as_str()) {
                            return Err(format!(
                                "invalid issue status '{status}' (open, in-progress, blocked, closed)"
                            ));
                        }
                        Some(status)
                    }
                    None => None,
                };
                let mut issues: Vec<(i64, String, String)> = Vec::new();
                if let Ok(entries) = read_dir_sorted(&dir) {
                    for entry in entries {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        let Some(stem) = name.strip_suffix(".md") else {
                            continue;
                        };
                        let Ok(id) = stem.parse::<i64>() else {
                            continue;
                        };
                        let Ok(text) = fs::read_to_string(entry.path()) else {
                            continue;
                        };
                        // A file without a frontmatter block is not an
                        // issue the tool wrote; skip it rather than
                        // failing the whole list, like `grep` skips
                        // unreadable files.
                        let Some(parts) = parse_issue(&text) else {
                            continue;
                        };
                        let title = issue_fm_value(&parts.fm, "title").unwrap_or("").to_string();
                        let status = issue_fm_value(&parts.fm, "status")
                            .unwrap_or("")
                            .to_string();
                        if let Some(want) = &filter {
                            if status != *want {
                                continue;
                            }
                        }
                        issues.push((id, title, status));
                    }
                }
                if issues.is_empty() {
                    return Ok("no issues".to_string());
                }
                issues.sort_by_key(|(id, _, _)| *id);
                let lines: Vec<String> = issues
                    .iter()
                    .map(|(id, title, status)| format!("{id:03} [{status}] {title}"))
                    .collect();
                Ok(lines.join("\n"))
            }
            "get" | "update" | "status" | "comment" => {
                let id = arg_issue_id(args).ok_or(format!(
                    "issue {op} needs an 'id' argument (integer, e.g. 1)"
                ))?;
                if id < 1 {
                    return Err(format!("invalid issue id '{id}': ids start at 1"));
                }
                let path = dir.join(format!("{id:03}.md"));
                if !path.is_file() {
                    return Err(format!("no issue {id}"));
                }
                let text = fs::read_to_string(&path)
                    .map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
                if op == "get" {
                    return Ok(text);
                }
                let Some(mut parts) = parse_issue(&text) else {
                    return Err(format!(
                        "issue {id} has no frontmatter block: '{}'",
                        path.display()
                    ));
                };
                match op.as_str() {
                    "update" => {
                        let new_title =
                            arg_str(args, "title").map(|t| t.replace(['\n', '\r'], " "));
                        let new_title = new_title
                            .as_deref()
                            .map(str::trim)
                            .filter(|t| !t.is_empty());
                        let new_body = arg_str(args, "body")
                            .map(|b| b.trim().to_string())
                            .filter(|b| !b.is_empty());
                        if new_title.is_none() && new_body.is_none() {
                            return Err(
                                "issue update needs a 'title' and/or a 'body' argument".to_string()
                            );
                        }
                        if let Some(title) = new_title {
                            set_issue_fm(&mut parts.fm, "title", title);
                        }
                        if let Some(body) = new_body {
                            parts.body = body;
                        }
                        set_issue_fm(&mut parts.fm, "updated", &today_local());
                        self.snapshot_before("issue", &path)?;
                        fs::write(&path, render_issue(&parts))
                            .map_err(|e| format!("cannot write '{}': {e}", path.display()))?;
                        Ok(format!("issue {id} updated"))
                    }
                    "status" => {
                        let status = arg_str(args, "status").ok_or(
                            "issue status needs a 'status' argument (open, in-progress, blocked, closed)",
                        )?;
                        if !ISSUE_STATUSES.contains(&status.as_str()) {
                            return Err(format!(
                                "invalid issue status '{status}' (open, in-progress, blocked, closed)"
                            ));
                        }
                        set_issue_fm(&mut parts.fm, "status", &status);
                        set_issue_fm(&mut parts.fm, "updated", &today_local());
                        self.snapshot_before("issue", &path)?;
                        fs::write(&path, render_issue(&parts))
                            .map_err(|e| format!("cannot write '{}': {e}", path.display()))?;
                        Ok(format!("issue {id} status set to {status}"))
                    }
                    "comment" => {
                        let text = arg_str(args, "text")
                            .ok_or("issue comment needs a 'text' argument (string)")?;
                        // One comment, one bullet: line breaks become
                        // spaces, like the bullet `memory-retain`
                        // appends.
                        let text = text.replace(['\n', '\r'], " ");
                        let text = text.trim();
                        if text.is_empty() {
                            return Err(
                                "issue comment needs a non-empty 'text' argument".to_string()
                            );
                        }
                        parts.comments.push(format!("- {}: {text}", today_local()));
                        set_issue_fm(&mut parts.fm, "updated", &today_local());
                        self.snapshot_before("issue", &path)?;
                        fs::write(&path, render_issue(&parts))
                            .map_err(|e| format!("cannot write '{}': {e}", path.display()))?;
                        Ok(format!("comment added to issue {id}"))
                    }
                    _ => unreachable!(),
                }
            }
            _ => Err(format!(
                "unknown issue op '{op}' (create, list, get, update, status, comment)"
            )),
        }
    }

    /// `forge`: this server's session info (name, version, working directory,
    /// source checkout, tool count, and uptime).
    fn tool_forge(&self, _args: &Json) -> Result<String, String> {
        let locked = self
            .state
            .lock()
            .map_err(|_| "server state is poisoned".to_string())?;
        let uptime = locked.started.elapsed().as_secs();
        let cwd = std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "?".to_string());
        let layers = format!(
            "repo scope: {}\nuser scope: {}\nbundle: {}",
            self.layers
                .repo
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "(none)".to_string()),
            self.layers.user.display(),
            self.layers
                .bundle
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "(none)".to_string()),
        );
        Ok(format!(
            "server: {} v{}\nworking directory: {}\n{}\ntools: {}\nuptime: {}s\nevents logged: {}",
            SERVER_NAME,
            crate::version::version(),
            cwd,
            layers,
            TOOL_NAMES.len(),
            uptime,
            locked.events.len()
        ))
    }

    /// `mcp-events`: this server's event log (one line per tool call).
    fn tool_mcp_events(&self, _args: &Json) -> Result<String, String> {
        let locked = self
            .state
            .lock()
            .map_err(|_| "server state is poisoned".to_string())?;
        if locked.events.is_empty() {
            return Ok("no events yet".to_string());
        }
        Ok(locked.events.join("\n"))
    }

    /// `mcp-resource`: read a Forge resource by URI:
    /// `forge://skills/<name>`, `forge://commands/<name>`,
    /// `forge://agents/<slug>` (returns the SOUL.md).
    fn tool_mcp_resource(&self, args: &Json) -> Result<String, String> {
        let uri = arg_str(args, "uri").ok_or("mcp-resource needs a 'uri' argument (string)")?;
        let rest = uri
            .strip_prefix("forge://")
            .ok_or("mcp-resource URIs start with 'forge://'")?;
        let (kind, name) = rest
            .split_once('/')
            .ok_or("mcp-resource URI shape: forge://<kind>/<name>")?;
        let path = match kind {
            "skills" => {
                let clean = clean_name(name, "skill")?;
                let rel = Path::new(&clean).join("SKILL.md");
                self.layers.find_kind_file("skills", &rel).ok_or_else(|| {
                    format!(
                        "skill '{clean}' not found in any of: {}.",
                        self.layer_dirs_desc("skills")
                    )
                })?
            }
            "commands" => {
                let clean = clean_name(name, "command")?;
                let rel = PathBuf::from(format!("{clean}.md"));
                self.layers
                    .find_kind_file("commands", &rel)
                    .ok_or_else(|| {
                        format!(
                            "command '{clean}' not found in any of: {}.",
                            self.layer_dirs_desc("commands")
                        )
                    })?
            }
            "agents" => {
                let clean = clean_name(name, "agent")?;
                let rel = Path::new(&clean).join("SOUL.md");
                self.layers.find_kind_file("agents", &rel).ok_or_else(|| {
                    format!(
                        "agent '{clean}' not found in any of: {}.",
                        self.layer_dirs_desc("agents")
                    )
                })?
            }
            _ => {
                return Err(format!(
                    "unknown resource kind '{kind}' (skills, commands, agents)"
                ));
            }
        };
        read_named_file(&path, "resource", name)
    }

    /// `artifact`: write a durable output file (a report, a note, a
    /// generated doc) and return its path. `path` is relative to the
    /// working directory; `content` is the file text. It goes through
    /// `call_tool`, not straight to `tool_write`, so the policy gate
    /// and the undo snapshot apply exactly as they do to `write`.
    fn tool_artifact(&self, args: &Json) -> Result<String, String> {
        let path = arg_str(args, "path").ok_or("artifact needs a 'path' argument (string)")?;
        let content =
            arg_str(args, "content").ok_or("artifact needs a 'content' argument (string)")?;
        self.call_tool(
            "write",
            &json::obj(vec![
                ("path", Json::Str(path)),
                ("content", Json::Str(content)),
            ]),
        )
    }

    /// `automation`: run a script file (a `.sh` in the source checkout
    /// or an absolute path) through the local shell, with the same
    /// timeout as `shell` (default 30s, max 300s).
    fn tool_automation(&self, args: &Json) -> Result<String, String> {
        let script = arg_str(args, "script")
            .ok_or("automation needs a 'script' argument (string: the script path)")?;
        let full = absolutize(&script);
        if !full.is_file() {
            return Err(format!("automation script not found: '{}'", full.display()));
        }
        let mut call = json::obj(vec![(
            "command",
            Json::Str(format!("sh {}", shell_quote(&full))),
        )]);
        if let Some(t) = arg_i64(args, "timeout") {
            if let Json::Obj(pairs) = &mut call {
                pairs.push(("timeout".to_string(), Json::Num(t as f64)));
            }
        }
        // Through `call_tool`, not straight to `tool_shell`: automation
        // must not smuggle a shell call past the policy gate.
        self.call_tool("shell", &call)
    }

    /// `machine`: this machine's facts: OS, architecture, working
    /// directory, CPU count, and the `forge-anything` version.
    fn tool_machine(&self, _args: &Json) -> Result<String, String> {
        let cwd = std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "?".to_string());
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        Ok(format!(
            "os: {}\narch: {}\nworking directory: {}\ncpus: {}\nforge-anything: {}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            cwd,
            cpus,
            crate::version::version()
        ))
    }

    /// `lsp`: text-based symbol lookup (no language server; the search
    /// is grep over the code). `op` is `definition` (find `fn`/`struct`/
    /// `enum`/`trait`/`class`/`def` declarations of `symbol` under
    /// `path`), `references` (every line mentioning `symbol`), or
    /// `symbols` (every declared symbol in the file `path`).
    fn tool_lsp(&self, args: &Json) -> Result<String, String> {
        let op = arg_str(args, "op")
            .ok_or("lsp needs an 'op' argument (definition, references, symbols)")?;
        let path = arg_str(args, "path").unwrap_or_else(|| ".".to_string());
        let full = absolutize(&path);
        match op.as_str() {
            "symbols" => {
                let text = fs::read_to_string(&full)
                    .map_err(|e| format!("cannot read '{}': {e}", full.display()))?;
                let mut out = Vec::new();
                for line in text.lines() {
                    let t = line.trim();
                    for prefix in [
                        "fn ", "struct ", "enum ", "trait ", "impl ", "class ", "def ", "const ",
                        "type ",
                    ] {
                        if let Some(rest) = t.strip_prefix(prefix) {
                            let name: String = rest
                                .chars()
                                .take_while(|c| c.is_alphanumeric() || *c == '_')
                                .collect();
                            if !name.is_empty() {
                                out.push(format!("{prefix}{name}"));
                            }
                            break;
                        }
                    }
                }
                Ok(out.join("\n"))
            }
            "definition" | "references" => {
                let symbol = arg_str(args, "symbol")
                    .ok_or("lsp definition/references need a 'symbol' argument (string)")?;
                let (dir, single) = if full.is_dir() {
                    (full.clone(), None)
                } else {
                    (
                        full.parent()
                            .map(|p| p.to_path_buf())
                            .unwrap_or_else(|| PathBuf::from(".")),
                        Some(full.clone()),
                    )
                };
                let mut rels: Vec<String> = match &single {
                    Some(f) => vec![
                        f.strip_prefix(&dir)
                            .unwrap_or(f)
                            .to_string_lossy()
                            .replace('\\', "/"),
                    ],
                    None => {
                        let mut all = Vec::new();
                        collect_glob(&dir, &dir, "**/*", &mut all);
                        all
                    }
                };
                rels.retain(|r| {
                    r.ends_with(".rs")
                        || r.ends_with(".py")
                        || r.ends_with(".js")
                        || r.ends_with(".ts")
                        || r.ends_with(".md")
                });
                let mut out = Vec::new();
                for rel in rels {
                    let Ok(text) = fs::read_to_string(dir.join(&rel)) else {
                        continue;
                    };
                    for (i, line) in text.lines().enumerate() {
                        if op == "references" && line.contains(&symbol) {
                            out.push(format!("{}:{}: {}", rel, i + 1, line.trim()));
                        } else if op == "definition" {
                            let t = line.trim();
                            let is_decl = ["fn ", "struct ", "enum ", "trait ", "class ", "def "]
                                .iter()
                                .any(|p| t.starts_with(p) && t[p.len()..].starts_with(&symbol));
                            if is_decl {
                                out.push(format!("{}:{}: {}", rel, i + 1, line.trim()));
                            }
                        }
                        if out.len() >= 100 {
                            break;
                        }
                    }
                    if out.len() >= 100 {
                        break;
                    }
                }
                Ok(out.join("\n"))
            }
            _ => Err(format!(
                "unknown lsp op '{op}' (definition, references, symbols)"
            )),
        }
    }

    /// `plan`: write a plan file from a goal (`docs/plans/<name>.md`
    /// under the source checkout, or `path` when given). `phases` is an
    /// array of phase names; `tasks` is an array of task lines.
    fn tool_plan(&self, args: &Json) -> Result<String, String> {
        let goal = arg_str(args, "goal").ok_or("plan needs a 'goal' argument (string)")?;
        let name = arg_str(args, "name").unwrap_or_else(|| "plan".to_string());
        let clean = clean_name(&name, "plan")?;
        let path = match arg_str(args, "path") {
            Some(p) => absolutize(&p),
            None => {
                // Plans belong in the operator's project when the server
                // runs inside one (the repo scope), and in the working
                // directory otherwise: never in the bundle cache, which
                // is not the operator's project.
                let base = match &self.layers.repo {
                    Some(repo) => repo.clone(),
                    None => std::env::current_dir()
                        .map_err(|e| format!("cannot read current directory: {e}"))?,
                };
                base.join("docs").join("plans").join(format!("{clean}.md"))
            }
        };
        let mut out = format!("# Plan: {goal}\n\n");
        if let Some(phases) = arg_arr(args, "phases") {
            for (i, phase) in phases.iter().enumerate() {
                if let Some(text) = phase.as_str() {
                    out.push_str(&format!("## Phase {}: {text}\n\n", i + 1));
                }
            }
        }
        if let Some(tasks) = arg_arr(args, "tasks") {
            out.push_str("## Tasks\n\n");
            for task in tasks {
                if let Some(text) = task.as_str() {
                    out.push_str(&format!("- [ ] {text}\n"));
                }
            }
        }
        if arg_arr(args, "phases").is_none() && arg_arr(args, "tasks").is_none() {
            out.push_str("- [ ] \n");
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
        }
        self.snapshot_before("plan", &path)?;
        fs::write(&path, &out).map_err(|e| format!("cannot write '{}': {e}", path.display()))?;
        Ok(format!("wrote plan to '{}'", path.display()))
    }

    /// `execute`: run several tool calls in one request. `calls` is an
    /// array of `{tool, arguments}`; each runs in order and the results
    /// come back in order. A nested `execute` is rejected.
    fn tool_execute(&self, args: &Json) -> Result<String, String> {
        let calls = arg_arr(args, "calls")
            .ok_or("execute needs a 'calls' argument (array of {tool, arguments})")?;
        let mut results = Vec::new();
        for call in calls {
            let tool = call
                .get("tool")
                .and_then(Json::as_str)
                .ok_or("each execute call needs a 'tool' (string)")?;
            if tool == "execute" {
                return Err("execute cannot nest inside execute".to_string());
            }
            let call_args = call.get("arguments").cloned().unwrap_or(Json::Obj(vec![]));
            match self.call_tool(tool, &call_args) {
                Ok(text) => results.push(format!("{tool}: ok\n{text}")),
                Err(msg) => results.push(format!("{tool}: error\n{msg}")),
            }
        }
        Ok(results.join("\n---\n"))
    }

    /// `security`: the operator control plane for the security layer.
    /// Ops: `list` (pending approvals, then the last 10 decided),
    /// `approve` (needs `id`: replays the queued call),
    /// `deny` (needs `id`), `snapshots` (lists undo snapshots),
    /// `undo` (needs `id`: restores a file's snapshotted bytes),
    /// `policy` (the effective policy). This tool always runs and is
    /// rate-limit exempt: the operator must always reach approvals
    /// and undo. Arguments and results in `list` are redacted, so a
    /// secret queued in an argument cannot leak through the queue.
    fn tool_security(&self, args: &Json) -> Result<String, String> {
        let op = arg_str(args, "op").ok_or(
            "security needs an 'op' argument (list, approve, deny, snapshots, undo, or policy)",
        )?;
        match op.as_str() {
            "list" => {
                let entries = self.security.approvals.list();
                if entries.is_empty() {
                    return Ok("no approvals yet".to_string());
                }
                let mut lines = Vec::new();
                for e in &entries {
                    let mut line = format!(
                        "#{} {} {} {}",
                        e.id,
                        e.tool,
                        e.status.as_str(),
                        crate::security::ago(e.created_ms)
                    );
                    if self.security.approvals.is_expired(e) {
                        line.push_str(" (expired)");
                    }
                    line.push_str(&format!(
                        "\n  args: {}",
                        self.security.redact(&e.arguments.to_string_compact())
                    ));
                    if let Some(result) = &e.result {
                        line.push_str(&format!("\n  result: {}", self.security.redact(result)));
                    }
                    lines.push(line);
                }
                Ok(lines.join("\n"))
            }
            "approve" => {
                let id = arg_i64(args, "id")
                    .ok_or("security approve needs an 'id' argument (integer: the approval id)")?;
                let entry = self
                    .security
                    .approvals
                    .get(id as u64)
                    .ok_or_else(|| format!("no approval #{id}"))?;
                if entry.status != crate::security::ApprovalStatus::Pending {
                    return Err(format!(
                        "approval #{id} is already {}",
                        entry.status.as_str()
                    ));
                }
                if self.security.approvals.is_expired(&entry) {
                    return Err(format!(
                        "approval #{id} expired (pending approvals last 1 hour); the call was never run"
                    ));
                }
                if self.security.policy.verdict(&entry.tool) == crate::security::Verdict::Deny {
                    return Err(format!(
                        "approval #{id} refused: {} is now denied by policy",
                        entry.tool
                    ));
                }
                // Claim first, so two approvers cannot both replay the
                // same call; then replay and record the outcome.
                self.security.approvals.claim(entry.id)?;
                let outcome = self.dispatch_tool(&entry.tool, &entry.arguments);
                let result = match &outcome {
                    Ok(text) => text.clone(),
                    Err(msg) => msg.clone(),
                };
                let _ = self.security.approvals.set_result(entry.id, result);
                outcome.map(|text| format!("approved #{id}: {} executed\n{text}", entry.tool))
            }
            "deny" => {
                let id = arg_i64(args, "id")
                    .ok_or("security deny needs an 'id' argument (integer: the approval id)")?;
                let entry = self.security.approvals.decide(
                    id as u64,
                    crate::security::ApprovalStatus::Denied,
                    None,
                )?;
                Ok(format!("denied #{}: {}", entry.id, entry.tool))
            }
            "snapshots" => {
                let entries = self.security.snapshots.list();
                if entries.is_empty() {
                    return Ok("no snapshots yet".to_string());
                }
                Ok(entries
                    .iter()
                    .map(|e| {
                        format!(
                            "#{} {} {} {}",
                            e.id,
                            e.tool,
                            e.path,
                            crate::security::ago(e.created_ms)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            "undo" => {
                let id = arg_i64(args, "id")
                    .ok_or("security undo needs an 'id' argument (integer: the snapshot id)")?;
                let (path, new_id) = self.security.snapshots.undo(id as u64)?;
                Ok(format!("restored '{path}' (undo snapshot #{new_id})"))
            }
            "policy" => Ok(self.security.policy.describe()),
            _ => Err(format!(
                "unknown security op '{op}' (list, approve, deny, snapshots, undo, policy)"
            )),
        }
    }
}

/// Quote a path for `sh -c` (single quotes, escaping inner quotes).
fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

/// Run `curl` with the given arguments (plus a max time) and return
/// (stdout, exit code). `curl` is the only network the server uses:
/// the server itself never opens a socket.
fn run_curl(args: &[&str], max_time_secs: u64) -> Result<(String, i32), String> {
    let mut cmd = Command::new("curl");
    cmd.arg("-sS")
        .arg("--max-time")
        .arg(max_time_secs.to_string());
    for a in args {
        cmd.arg(a);
    }
    cmd.stdin(Stdio::null());
    let out = cmd
        .output()
        .map_err(|e| format!("curl is not available: {e}"))?;
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    // curl writes its own diagnosis (certificate, DNS, timeout) to
    // stderr; without it a failure reads as a bare exit code with an
    // empty body, which is how websearch exit 60 arrived undiagnosable.
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stderr = stderr.trim();
    let text = if code != 0 && !stderr.is_empty() {
        if stdout.trim().is_empty() {
            stderr.to_string()
        } else {
            format!("{stdout}\n{stderr}")
        }
    } else {
        stdout
    };
    Ok((text, code))
}

/// Fold curl's stderr diagnosis into a response body when curl itself
/// failed (non-zero exit): the HTTP code is 0 then and the body empty,
/// so without stderr the failure is undiagnosable ("HTTP 0: ").
fn curl_body_with_stderr(body: String, stderr: &[u8], exit_code: Option<i32>) -> String {
    let stderr = String::from_utf8_lossy(stderr);
    let stderr = stderr.trim();
    if exit_code == Some(0) || stderr.is_empty() {
        return body;
    }
    if body.trim().is_empty() {
        stderr.to_string()
    } else {
        format!("{body}\n{stderr}")
    }
}

/// Split curl's `-w "\n%{http_code}"` suffix off a response: (body, code).
fn split_http_code(out: Vec<u8>) -> (Vec<u8>, i32) {
    match out.iter().rposition(|b| *b == b'\n') {
        Some(i) => {
            let code = std::str::from_utf8(&out[i + 1..])
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(-1);
            (out[..i].to_vec(), code)
        }
        None => (out, -1),
    }
}

/// A base URL pasted as the full endpoint (`{base}/images/generations`)
/// already carries the path the tool appends, so the request would hit a
/// doubled path and 404. Strip that suffix once, keeping a bare base
/// untouched.
fn strip_endpoint(base: &str, path: &str) -> String {
    let trimmed = base.trim_end_matches('/');
    match trimmed.strip_suffix(&format!("/{path}")) {
        Some(head) if !head.is_empty() => head.to_string(),
        _ => trimmed.to_string(),
    }
}

/// POST a JSON body to `<base>/<path>` with a bearer key (through
/// `curl`), returning (body, HTTP code, the URL called). The URL comes
/// back so a failure can name the endpoint it actually reached. The body
/// is written to a temp file so the shell never sees the prompt or the
/// key.
fn run_curl_json(
    base: &str,
    path: &str,
    key: &str,
    body: &str,
    max_time_secs: u64,
) -> Result<(String, i32, String), String> {
    let tmp = temp_file("forge-mcp-body", "json");
    fs::write(&tmp, body).map_err(|e| format!("cannot write temp body: {e}"))?;
    let url = format!("{}/{}", base.trim_end_matches('/'), path);
    let data_arg = format!("@{}", tmp.display());
    let mut cmd = Command::new("curl");
    cmd.arg("-sS")
        .arg("--max-time")
        .arg(max_time_secs.to_string())
        .arg("-w")
        .arg("\n%{http_code}");
    // An empty key sends no Authorization header at all: a local web
    // gateway may need no key, and a bare "Bearer " helps nobody.
    if !key.is_empty() {
        cmd.arg("-H").arg(format!("Authorization: Bearer {key}"));
    }
    let out = cmd
        .arg("-H")
        .arg("Content-Type: application/json")
        .arg("-d")
        .arg(&data_arg)
        .arg(&url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl is not available: {e}"))?;
    let _ = fs::remove_file(&tmp);
    let (body, code) = split_http_code(out.stdout);
    let body = curl_body_with_stderr(
        String::from_utf8_lossy(&body).into_owned(),
        &out.stderr,
        out.status.code(),
    );
    Ok((body, code, url))
}

/// Loop guard only: any existing Notchfolk MCP tool name forwards
/// (the downstream server is the authority), except the
/// Notchfolk-side bridge back into Forge, so Forge -> Notchfolk ->
/// Forge cannot be constructed.
fn validate_notchfolk_tool(tool: &str) -> Result<(), String> {
    if tool == "forge_call" || tool.starts_with("forge_") {
        return Err(format!(
            "Notchfolk bridge loop blocked: tool '{tool}' cannot be proxied"
        ));
    }
    Ok(())
}

/// Same-machine default: Notchfolk's MCP server listens on loopback
/// `http://127.0.0.1:8765/mcp` (its `NOTCHFOLK_MCP_PORT` moves the
/// port) and allows keyless loopback reads, so neither variable is
/// required here. `NOTCHFOLK_MCP_URL` / `NOTCHFOLK_MCP_TOKEN` are
/// optional overrides for a remote or token-protected peer; the
/// token, when set, is sent as a bearer header, and when unset no
/// Authorization header is sent at all.
fn notchfolk_config(
    url: Option<String>,
    token: Option<String>,
    port: Option<String>,
) -> Result<(String, Option<String>), String> {
    let url = url.unwrap_or_default().trim().to_string();
    let url = if url.is_empty() {
        let port = port.unwrap_or_default();
        let port = port.trim();
        let port: u16 = if port.is_empty() {
            8765
        } else {
            port.parse()
                .ok()
                .filter(|port| *port != 0)
                .ok_or("NOTCHFOLK_MCP_PORT must be a port number (1-65535)")?
        };
        format!("http://127.0.0.1:{port}/mcp")
    } else {
        url
    };
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("NOTCHFOLK_MCP_URL must be an http or https MCP endpoint".to_string());
    }
    let token = token.unwrap_or_default().trim().to_string();
    Ok((url, (!token.is_empty()).then_some(token)))
}

struct McpHttpResponse {
    body: String,
    code: i32,
    session_id: Option<String>,
}

/// One streamable HTTP POST through curl. Request and response bodies are
/// capped at 1 MiB, and the bearer value is never copied into an error.
fn notchfolk_http_post(
    url: &str,
    token: Option<&str>,
    session_id: Option<&str>,
    body: &str,
    max_time: Duration,
) -> Result<McpHttpResponse, String> {
    const MAX_MCP_BODY: usize = 1_048_576;
    if body.len() > MAX_MCP_BODY {
        return Err("Notchfolk MCP request is larger than 1 MiB".to_string());
    }
    // The bearer token, when one is configured, travels in a 0600 curl
    // config file, never in argv (readable via ps / /proc/<pid>/cmdline
    // by local users). Keyless loopback sends no Authorization header.
    if let Some(token) = token {
        if token
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '\\')
        {
            return Err(
                "NOTCHFOLK_MCP_TOKEN contains characters curl config cannot carry".to_string(),
            );
        }
    }
    let body_file = temp_file("forge-notchfolk-body", "json");
    let headers_file = temp_file("forge-notchfolk-headers", "txt");
    let config_file = temp_file("forge-notchfolk-curl", "conf");
    write_private_file(&body_file, body).map_err(|e| format!("cannot write temp body: {e}"))?;
    // Pre-create 0600 so curl's header dump (Mcp-Session-Id) is never 0644.
    write_private_file(&headers_file, "").map_err(|e| format!("cannot write temp headers: {e}"))?;
    let mut config = String::new();
    if let Some(token) = token {
        config.push_str(&format!("header = \"Authorization: Bearer {token}\"\n"));
    }
    if let Some(session_id) = session_id {
        config.push_str(&format!("header = \"Mcp-Session-Id: {session_id}\"\n"));
    }
    write_private_file(&config_file, &config)
        .map_err(|e| format!("cannot write temp curl config: {e}"))?;
    let mut cmd = Command::new("curl");
    cmd.arg("-sS")
        .arg("--max-time")
        .arg(format!("{:.6}", max_time.as_secs_f64().clamp(0.001, 30.0)))
        .arg("--max-filesize")
        .arg(MAX_MCP_BODY.to_string())
        .arg("-D")
        .arg(&headers_file)
        .arg("-w")
        .arg("\n%{http_code}")
        .arg("-H")
        .arg("Accept: application/json, text/event-stream")
        .arg("-H")
        .arg("Content-Type: application/json")
        .arg("-K")
        .arg(&config_file);
    let data = format!("@{}", body_file.display());
    let output = cmd
        .arg("-d")
        .arg(data)
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl is not available: {e}"));
    let _ = fs::remove_file(&body_file);
    let _ = fs::remove_file(&config_file);
    let output = output?;
    let headers = fs::read_to_string(&headers_file).unwrap_or_default();
    let _ = fs::remove_file(&headers_file);
    let (body, code) = split_http_code(output.stdout);
    // curl exit 63 is CURLE_FILESIZE_EXCEEDED (--max-filesize): the peer
    // sent more than the cap, so name the cap instead of handing the
    // truncated body to the JSON parser as a mystery parse failure.
    if output.status.code() == Some(63) || body.len() > MAX_MCP_BODY {
        return Err("Notchfolk MCP response is larger than 1 MiB".to_string());
    }
    let body = curl_body_with_stderr(
        String::from_utf8_lossy(&body).into_owned(),
        &output.stderr,
        output.status.code(),
    );
    let session_id = headers.lines().rev().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if !name.trim().eq_ignore_ascii_case("mcp-session-id") {
            return None;
        }
        let value = value.trim();
        if !value.is_empty()
            && value.len() <= 256
            && value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            Some(value.to_string())
        } else {
            None
        }
    });
    Ok(McpHttpResponse {
        body,
        code,
        session_id,
    })
}

fn mcp_response_json(body: &str) -> Result<Json, String> {
    let trimmed = body.trim();
    if trimmed.starts_with('{') {
        return json::parse(trimmed).map_err(|e| format!("invalid JSON response: {e}"));
    }
    for line in body.lines().rev() {
        if let Some(data) = line.strip_prefix("data:") {
            let data = data.trim();
            if data.starts_with('{') {
                return json::parse(data).map_err(|e| format!("invalid SSE JSON response: {e}"));
            }
        }
    }
    Err("response was neither JSON nor an MCP SSE message".to_string())
}

fn mcp_response_error(response: &Json) -> Option<String> {
    response
        .get("error")
        .and_then(|error| error.get("message"))
        .and_then(Json::as_str)
        .map(str::to_string)
}

fn notchfolk_tool_text(response: &Json) -> Result<String, String> {
    if let Some(message) = mcp_response_error(response) {
        return Err(format!("Notchfolk MCP protocol error: {message}"));
    }
    let result = response
        .get("result")
        .ok_or("Notchfolk MCP response has no result")?;
    let mut texts = Vec::new();
    if let Some(Json::Arr(content)) = result.get("content") {
        for block in content {
            if let Some(text) = block.get("text").and_then(Json::as_str) {
                texts.push(text.to_string());
            }
        }
    }
    let text = if texts.is_empty() {
        result
            .get("structuredContent")
            .unwrap_or(result)
            .to_string_compact()
    } else {
        texts.join("\n")
    };
    if result.get("isError").and_then(Json::as_bool) == Some(true) {
        Err(format!("Notchfolk tool error: {text}"))
    } else {
        Ok(text)
    }
}

fn notchfolk_http_error(url: &str, response: &McpHttpResponse) -> String {
    let detail = response.body.trim();
    if response.code == 0 {
        format!(
            "Notchfolk MCP at {url} is unreachable: {}",
            if detail.is_empty() {
                "connection failed"
            } else {
                detail
            }
        )
    } else {
        format!(
            "Notchfolk MCP at {url} returned HTTP {}: {}",
            response.code,
            if detail.is_empty() {
                "empty response"
            } else {
                detail
            }
        )
    }
}

fn notchfolk_call(
    url: &str,
    token: Option<&str>,
    action: &str,
    arguments: &Json,
    timeout_secs: u64,
) -> Result<String, String> {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs.clamp(1, 30));
    let remaining = || {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|duration| !duration.is_zero())
            .ok_or_else(|| format!("Notchfolk MCP at {url} timed out"))
    };
    let initialize = json::obj(vec![
        ("jsonrpc", Json::Str("2.0".to_string())),
        ("id", Json::Num(1.0)),
        ("method", Json::Str("initialize".to_string())),
        (
            "params",
            json::obj(vec![
                ("protocolVersion", Json::Str(PROTOCOL_VERSION.to_string())),
                ("capabilities", json::obj(vec![])),
                (
                    "clientInfo",
                    json::obj(vec![
                        ("name", Json::Str(SERVER_NAME.to_string())),
                        ("version", Json::Str(crate::version::version())),
                    ]),
                ),
            ]),
        ),
    ])
    .to_string_compact();
    let initialized = notchfolk_http_post(url, token, None, &initialize, remaining()?)?;
    if !(200..300).contains(&initialized.code) {
        return Err(notchfolk_http_error(url, &initialized));
    }
    let initialized_json = mcp_response_json(&initialized.body)
        .map_err(|e| format!("Notchfolk MCP initialize failed: {e}"))?;
    if let Some(message) = mcp_response_error(&initialized_json) {
        return Err(format!("Notchfolk MCP initialize failed: {message}"));
    }
    if initialized_json.get("result").is_none() {
        return Err("Notchfolk MCP initialize response has no result".to_string());
    }
    let session_id = initialized
        .session_id
        .ok_or("Notchfolk MCP initialize response has no session id")?;

    let notification = json::obj(vec![
        ("jsonrpc", Json::Str("2.0".to_string())),
        ("method", Json::Str("notifications/initialized".to_string())),
    ])
    .to_string_compact();
    let notified = notchfolk_http_post(url, token, Some(&session_id), &notification, remaining()?)?;
    if !(200..300).contains(&notified.code) {
        return Err(notchfolk_http_error(url, &notified));
    }

    let call = json::obj(vec![
        ("jsonrpc", Json::Str("2.0".to_string())),
        ("id", Json::Num(2.0)),
        ("method", Json::Str("tools/call".to_string())),
        (
            "params",
            json::obj(vec![
                ("name", Json::Str(action.to_string())),
                ("arguments", arguments.clone()),
            ]),
        ),
    ])
    .to_string_compact();
    let called = notchfolk_http_post(url, token, Some(&session_id), &call, remaining()?)?;
    if !(200..300).contains(&called.code) {
        return Err(notchfolk_http_error(url, &called));
    }
    let response = mcp_response_json(&called.body)
        .map_err(|e| format!("Notchfolk MCP tools/call failed: {e}"))?;
    notchfolk_tool_text(&response)
}

/// GET a URL with a bearer key (through `curl`), returning (body, HTTP code).
fn run_curl_get(url: &str, key: &str, max_time_secs: u64) -> Result<(String, i32), String> {
    let auth = format!("Authorization: Bearer {key}");
    let out = Command::new("curl")
        .arg("-sS")
        .arg("--max-time")
        .arg(max_time_secs.to_string())
        .arg("-w")
        .arg("\n%{http_code}")
        .arg("-H")
        .arg(auth)
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl is not available: {e}"))?;
    let (body, code) = split_http_code(out.stdout);
    let body = curl_body_with_stderr(
        String::from_utf8_lossy(&body).into_owned(),
        &out.stderr,
        out.status.code(),
    );
    Ok((body, code))
}

/// GET a URL with a bearer key (through `curl`), returning raw bytes + HTTP code.
fn run_curl_bytes(url: &str, key: &str, max_time_secs: u64) -> Result<(Vec<u8>, i32), String> {
    let auth = format!("Authorization: Bearer {key}");
    let out = Command::new("curl")
        .arg("-sS")
        .arg("--max-time")
        .arg(max_time_secs.to_string())
        .arg("-w")
        .arg("\n%{http_code}")
        .arg("-H")
        .arg(auth)
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl is not available: {e}"))?;
    if out.status.code() != Some(0) {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stderr = stderr.trim();
        return Err(if stderr.is_empty() {
            format!("curl failed (exit {:?})", out.status.code())
        } else {
            format!("curl failed: {stderr}")
        });
    }
    Ok(split_http_code(out.stdout))
}

/// A temp file path under the system temp directory.
/// Create a file 0600 from the first byte (no 0644 window), refusing to
/// follow a pre-existing path.
fn write_private_file(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(contents.as_bytes())
}

fn temp_file(prefix: &str, ext: &str) -> PathBuf {
    // The counter keeps parallel calls in one process apart even when
    // the system clock is too coarse to separate them (Windows
    // SystemTime ticks can repeat across threads): pid + epoch alone
    // let concurrent notchfolk posts share body/headers/config paths
    // and clobber each other's session id.
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "{prefix}-{}-{epoch}-{seq}.{ext}",
        std::process::id()
    ))
}

/// Percent-encode a query string value (`+` for spaces).
fn url_encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Extract up to 10 results from a DuckDuckGo HTML results page
/// (`<a class="result__a" href="...">title</a>`).
fn parse_ddg_results(body: &str) -> Vec<String> {
    let mut results = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("result__a\" href=\"") {
        let after = &rest[start + "result__a\" href=\"".len()..];
        let Some(end_quote) = after.find('"') else {
            break;
        };
        let href = &after[..end_quote];
        let after_href = &after[end_quote + 1..];
        let Some(gt) = after_href.find('>') else {
            break;
        };
        let title_start = &after_href[gt + 1..];
        let Some(end_a) = title_start.find("</a>") else {
            break;
        };
        let title = html_unescape(title_start[..end_a].trim());
        results.push(format!("{title} — {href}"));
        if results.len() >= 10 {
            break;
        }
        rest = &title_start[end_a + 4..];
    }
    results
}

/// One search engine's HTML results parser.
type SearchParser = fn(&str) -> Vec<String>;

/// Parse Brave's HTML results: each result carries a
/// `search-snippet-title` div whose `title` attribute is the result
/// title, preceded by a `<cite>` breadcrumb (`https://domain › path`)
/// that reconstructs the URL. The anchor href itself is an opaque
/// redirect token, so the breadcrumb is the honest source.
fn parse_brave_results(body: &str) -> Vec<String> {
    let mut results = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("search-snippet-title") {
        let after = &rest[start..];
        let Some(title_at) = after.find("title=\"") else {
            break;
        };
        let title_start = &after[title_at + "title=\"".len()..];
        let Some(title_end) = title_start.find('"') else {
            break;
        };
        let title = html_unescape(&title_start[..title_end]);
        // The cite breadcrumb sits just before the title div.
        let before = &rest[..start];
        let url = before.rfind("<cite").and_then(|cite_at| {
            let cite = &before[cite_at..];
            let text = strip_tags(cite);
            let text = text.trim();
            let text = text.strip_prefix("https://").unwrap_or(text);
            let mut parts = text.split('›').map(str::trim).filter(|p| !p.is_empty());
            let host = parts.next()?;
            let path: Vec<&str> = parts.collect();
            if path.is_empty() {
                Some(format!("https://{host}"))
            } else {
                Some(format!("https://{host}/{}", path.join("/")))
            }
        });
        if let Some(url) = url {
            if !title.is_empty() {
                results.push(format!("{title} — {url}"));
                if results.len() >= 10 {
                    break;
                }
            }
        }
        rest = &title_start[title_end..];
    }
    results
}

/// Parse Bing's HTML results: `<h2><a href="...bing.com/ck/a?...&u=a1
/// <base64url>...">title</a></h2>`, where the `u` parameter carries
/// the real URL base64-encoded behind an `a1` prefix.
fn parse_bing_results(body: &str) -> Vec<String> {
    let mut results = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("<h2><a ") {
        let after = &rest[start..];
        let Some(href_at) = after.find("href=\"") else {
            break;
        };
        let href_start = &after[href_at + "href=\"".len()..];
        let Some(href_end) = href_start.find('"') else {
            break;
        };
        let href = html_unescape(&href_start[..href_end]);
        let after_href = &href_start[href_end..];
        let Some(gt) = after_href.find('>') else {
            break;
        };
        let title_start = &after_href[gt + 1..];
        let Some(end_a) = title_start.find("</a>") else {
            break;
        };
        let title = html_unescape(strip_tags(&title_start[..end_a]).trim());
        let url = bing_redirect_target(&href).unwrap_or(href);
        if !title.is_empty() {
            results.push(format!("{title} — {url}"));
            if results.len() >= 10 {
                break;
            }
        }
        rest = &title_start[end_a + 4..];
    }
    results
}

/// The real URL inside a Bing `ck/a` redirect href, when present.
fn bing_redirect_target(href: &str) -> Option<String> {
    let u = href.split("&u=").nth(1)?.split('&').next()?;
    let encoded = u.strip_prefix("a1").unwrap_or(u);
    let mut padded = encoded.replace('-', "+").replace('_', "/");
    while padded.len() % 4 != 0 {
        padded.push('=');
    }
    let bytes = base64_decode(&padded).ok()?;
    String::from_utf8(bytes).ok()
}

/// Remove HTML tags, keeping the text between them.
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Parse an OpenAI-compatible search endpoint's response into
/// `title — url` lines. Gateways differ in shape, so accept the
/// common ones: a top-level array, or an object carrying the list
/// under `results`, `data`, or `items`; each item's title under
/// `title` or `name`, its URL under `url` or `link`. A plain-text
/// response passes through line by line.
fn parse_search_response(resp: &str) -> Vec<String> {
    let Ok(parsed) = json::parse(resp) else {
        return resp
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(10)
            .map(str::to_string)
            .collect();
    };
    let items = match &parsed {
        Json::Arr(items) => Some(items.clone()),
        Json::Obj(_) => ["results", "data", "items"]
            .iter()
            .find_map(|k| match parsed.get(k) {
                Some(Json::Arr(items)) => Some(items.clone()),
                _ => None,
            }),
        _ => None,
    };
    let Some(items) = items else {
        return Vec::new();
    };
    let mut results = Vec::new();
    for item in &items {
        let title = item
            .get("title")
            .and_then(Json::as_str)
            .or_else(|| item.get("name").and_then(Json::as_str));
        let url = item
            .get("url")
            .and_then(Json::as_str)
            .or_else(|| item.get("link").and_then(Json::as_str));
        if let (Some(title), Some(url)) = (title, url) {
            results.push(format!("{title} — {url}"));
            if results.len() >= 10 {
                break;
            }
        }
    }
    results
}

/// Parse an OpenAI-compatible fetch endpoint's response into text:
/// `markdown`, `content`, or `text` at the top level or under
/// `data`. A plain-text response is itself.
fn parse_fetch_response(resp: &str) -> Option<String> {
    let Ok(parsed) = json::parse(resp) else {
        let text = resp.trim();
        return (!text.is_empty()).then(|| resp.to_string());
    };
    for holder in [&parsed, parsed.get("data").unwrap_or(&parsed)] {
        for key in ["markdown", "content", "text"] {
            if let Some(text) = holder.get(key).and_then(Json::as_str) {
                if !text.trim().is_empty() {
                    return Some(text.to_string());
                }
            }
            // Gateways that wrap the extraction: {"content":
            // {"format": "markdown", "text": "..."}}.
            if let Some(text) = holder
                .get(key)
                .and_then(|nested| nested.get("text"))
                .and_then(Json::as_str)
            {
                if !text.trim().is_empty() {
                    return Some(text.to_string());
                }
            }
        }
    }
    None
}

/// Unescape the few HTML entities a search result title can carry.
fn html_unescape(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// Run one async browser step on the shared runtime, with a
/// wall-clock timeout. On timeout the error is `what` (the caller
/// phrases it as the tool's own failure); any error the step itself
/// returns passes through unchanged.
fn run_browser<F, T>(timeout_secs: u64, what: &str, fut: F) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    let out = browser_runtime()
        .block_on(async { tokio::time::timeout(Duration::from_secs(timeout_secs), fut).await });
    match out {
        Ok(result) => result,
        Err(_) => Err(format!("{what} (timed out after {timeout_secs}s)")),
    }
}

/// The Firefox session's clonable parts, for tool calls that run
/// outside the state lock.
struct FirefoxHandle {
    ws: Arc<tokio::sync::Mutex<FirefoxWs>>,
    context: String,
    next_id: Arc<std::sync::atomic::AtomicU64>,
}

/// One WebDriver BiDi command: send, then read until the matching
/// response id arrives (events in between are skipped). An `error`
/// response becomes an Err naming it.
async fn bidi_call(
    ws: &Arc<tokio::sync::Mutex<FirefoxWs>>,
    next_id: &Arc<std::sync::atomic::AtomicU64>,
    method: &str,
    params: Json,
) -> Result<Json, String> {
    use async_tungstenite::tungstenite::Message;
    let id = next_id.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let request = json::obj(vec![
        ("id", Json::Num(id as f64)),
        ("method", Json::Str(method.to_string())),
        ("params", params),
    ])
    .to_string_compact();
    let mut socket = ws.lock().await;
    socket
        .send(Message::Text(request.into()))
        .await
        .map_err(|e| format!("Firefox BiDi send failed: {e}"))?;
    loop {
        let message = socket
            .next()
            .await
            .ok_or("Firefox BiDi connection closed")?
            .map_err(|e| format!("Firefox BiDi read failed: {e}"))?;
        let Message::Text(text) = message else {
            continue;
        };
        let Ok(parsed) = json::parse(&text) else {
            continue;
        };
        if parsed.get("id") != Some(&Json::Num(id as f64)) {
            continue;
        }
        if let Some(error) = parsed.get("error").and_then(Json::as_str) {
            let detail = parsed.get("message").and_then(Json::as_str).unwrap_or("");
            return Err(format!("{error}: {detail}"));
        }
        return Ok(parsed.get("result").cloned().unwrap_or(Json::Null));
    }
}

/// Whether a Firefox page's readyState satisfies `wait_until`:
/// domcontentloaded accepts interactive, load and networkidle need
/// complete (networkidle has no BiDi equivalent; complete is the
/// honest approximation, same as before).
fn firefox_ready(wait_until: &str, ready_state: &str) -> bool {
    match wait_until {
        "domcontentloaded" => matches!(ready_state, "interactive" | "complete"),
        _ => ready_state == "complete",
    }
}

/// Whether a page at the navigation deadline is loaded enough to
/// report success instead of a timeout: interactive or complete on
/// a real http(s) URL. A page still `loading`, or still on
/// about:blank, is a genuine timeout.
/// Whether the page URL is on the navigation target's host, so a
/// reused session cannot report the previous page's readyState as
/// the new navigation. Same-host redirects pass; cross-host
/// redirects fall through to the deadline check, which also
/// requires this, so they report a timeout naming both URLs.
fn firefox_on_target(target_url: &str, current_url: &str) -> bool {
    fn host(url: &str) -> &str {
        url.split("://")
            .nth(1)
            .unwrap_or("")
            .split(['/', ':', '?', '#'])
            .next()
            .unwrap_or("")
    }
    let target = host(target_url);
    !target.is_empty() && host(current_url).eq_ignore_ascii_case(target)
}

fn firefox_loaded_enough(ready_state: &str, current_url: &str) -> bool {
    matches!(ready_state, "interactive" | "complete")
        && (current_url.starts_with("http://") || current_url.starts_with("https://"))
}

/// The JS that finds one element for a selector: CSS via
/// querySelector, `text=...` via the same deepest-match XPath the
/// Chromium path uses.
fn firefox_find_js(selector: &str) -> String {
    if let Some(text) = selector.strip_prefix("text=") {
        let xpath = format!(
            "//*[contains(normalize-space(), {}) and not(descendant::*[contains(normalize-space(), {})])]",
            xpath_literal(text),
            xpath_literal(text)
        );
        format!(
            "document.evaluate({}, document, null, XPathResult.FIRST_ORDERED_NODE_TYPE, null).singleNodeValue",
            Json::Str(xpath).to_string_compact()
        )
    } else {
        format!(
            "document.querySelector({})",
            Json::Str(selector.to_string()).to_string_compact()
        )
    }
}

/// Find a system Firefox-family binary on PATH.
fn find_firefox() -> Option<PathBuf> {
    const NAMES: &[&str] = &["firefox", "firefox-esr", "librewolf", "waterfox"];
    for name in NAMES {
        if let Some(found) = crate::platform::find_on_path(name) {
            return Some(found);
        }
    }
    for candidate in [
        "/usr/bin/firefox",
        "/usr/lib/firefox/firefox",
        "/Applications/Firefox.app/Contents/MacOS/firefox",
        "/Applications/LibreWolf.app/Contents/MacOS/librewolf",
        "C:\\Program Files\\Mozilla Firefox\\firefox.exe",
        "C:\\Program Files (x86)\\Mozilla Firefox\\firefox.exe",
    ] {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

/// Find a system Chrome/Chromium binary, mirroring chromiumoxide's own
/// detection (PATH names, then the usual install paths). `None` when
/// there is no browser at all, which the browser tools report in plain
/// words instead of launching.
fn find_chrome() -> Option<PathBuf> {
    const NAMES: &[&str] = &[
        "google-chrome-stable",
        "google-chrome",
        "chrome",
        "chrome-browser",
        "google-chrome-beta",
        "google-chrome-dev",
        "chromium",
        "chromium-browser",
        // Brave is Chromium under the hood and speaks the same CDP;
        // plenty of machines have Brave and no Chrome at all.
        "brave-browser",
        "brave",
        "brave-origin",
        "brave-origin-nightly",
    ];
    for name in NAMES {
        if let Some(found) = crate::platform::find_on_path(name) {
            return Some(found);
        }
    }
    for candidate in [
        "/opt/google/chrome/chrome",
        "/opt/chromium.org/chromium/chromium",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
        "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
        "C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
        "C:\\Program Files (x86)\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
    ] {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

/// How a headless ArtCraft MCP server is confined to one directory.
enum ArtcraftRoot {
    /// The app takes no root flags.
    None,
    /// `--automation-read-root <dir> --automation-write-root <dir>`.
    Automation,
    /// `--read-root <dir> --write-root <dir>`.
    ReadWrite,
    /// `--root <dir>`.
    Root,
    /// The directory as a positional argument after `mcp`.
    Positional,
}

/// One ArtCraft Crafting App: the names of its two binaries and how its
/// MCP server is driven. Every app ships a desktop app (`<app>`) and a
/// CLI (`<app>-cli`), and the MCP server is `<app>-cli mcp` over stdio.
/// The full map, with sources, is `forge-artcraft-apps-map.md` next to
/// the specs; the design is in `forge-artcraft-bridge-spec.md`.
struct ArtcraftApp {
    slug: &'static str,
    /// macOS application name, for /Applications/<App>.app.
    mac_app: &'static str,
    /// GUI binary name (`<app>`).
    gui: &'static str,
    /// CLI binary name (`<app>-cli`), which hosts the MCP server.
    cli: &'static str,
    /// Extra args after `<cli> mcp` for a headless server.
    headless_args: &'static [&'static str],
    /// Extra args after `<cli> mcp` for driving the running app, or
    /// None when the app has no attach mode. In attach mode no root
    /// flags are passed: the app is already open with its own files.
    attach_args: Option<&'static [&'static str]>,
    /// How a headless server is confined to a directory.
    root: ArtcraftRoot,
}

static ARTCRAFT_APPS: &[ArtcraftApp] = &[
    ArtcraftApp {
        slug: "photocraft",
        mac_app: "PhotoCraft",
        gui: "photocraft",
        cli: "photocraft-cli",
        headless_args: &[],
        attach_args: None,
        root: ArtcraftRoot::Automation,
    },
    ArtcraftApp {
        slug: "vectorcraft",
        mac_app: "VectorCraft",
        gui: "vectorcraft",
        cli: "vectorcraft-cli",
        headless_args: &[],
        attach_args: None,
        root: ArtcraftRoot::Automation,
    },
    ArtcraftApp {
        slug: "filmcraft",
        mac_app: "FilmCraft",
        gui: "filmcraft",
        cli: "filmcraft-cli",
        headless_args: &[],
        attach_args: None,
        root: ArtcraftRoot::None,
    },
    ArtcraftApp {
        slug: "lightcraft",
        mac_app: "LightCraft",
        gui: "lightcraft",
        cli: "lightcraft-cli",
        headless_args: &[],
        attach_args: Some(&["--connect", "127.0.0.1:7980"]),
        root: ArtcraftRoot::Positional,
    },
    ArtcraftApp {
        slug: "pdfcraft",
        mac_app: "PdfCraft",
        gui: "pdfcraft",
        cli: "pdfcraft-cli",
        headless_args: &[],
        attach_args: None,
        root: ArtcraftRoot::Root,
    },
    ArtcraftApp {
        slug: "effectcraft",
        mac_app: "EffectCraft",
        gui: "effectcraft",
        cli: "effectcraft-cli",
        headless_args: &[],
        attach_args: None,
        root: ArtcraftRoot::None,
    },
    ArtcraftApp {
        slug: "anicraft",
        mac_app: "AniCraft",
        gui: "anicraft",
        cli: "anicraft-cli",
        headless_args: &[],
        attach_args: None,
        root: ArtcraftRoot::Automation,
    },
    ArtcraftApp {
        slug: "designcraft",
        mac_app: "DesignCraft",
        gui: "designcraft",
        cli: "designcraft-cli",
        headless_args: &["--headless"],
        // Bare `mcp` drives the open window while the Launcher's
        // AI-agents switch is on.
        attach_args: Some(&[]),
        root: ArtcraftRoot::None,
    },
    ArtcraftApp {
        slug: "figcraft",
        mac_app: "FigCraft",
        gui: "figcraft",
        cli: "figcraft-cli",
        headless_args: &[],
        attach_args: Some(&["--attach", "7979"]),
        root: ArtcraftRoot::Automation,
    },
    ArtcraftApp {
        slug: "texturecraft",
        mac_app: "TextureCraft",
        gui: "texturecraft",
        cli: "texturecraft-cli",
        headless_args: &["--headless"],
        attach_args: None,
        root: ArtcraftRoot::ReadWrite,
    },
    ArtcraftApp {
        slug: "materialcraft",
        mac_app: "MaterialCraft",
        gui: "materialcraft",
        cli: "materialcraft-cli",
        headless_args: &["--headless"],
        attach_args: None,
        root: ArtcraftRoot::ReadWrite,
    },
    ArtcraftApp {
        slug: "soundcraft",
        mac_app: "SoundCraft",
        gui: "soundcraft",
        cli: "soundcraft-cli",
        headless_args: &[],
        attach_args: None,
        root: ArtcraftRoot::Automation,
    },
    ArtcraftApp {
        slug: "wordcraft",
        mac_app: "WordCraft",
        gui: "wordcraft",
        cli: "wordcraft-cli",
        headless_args: &[],
        attach_args: None,
        root: ArtcraftRoot::Automation,
    },
    ArtcraftApp {
        slug: "deckcraft",
        mac_app: "DeckCraft",
        gui: "deckcraft",
        cli: "deckcraft-cli",
        headless_args: &[],
        attach_args: None,
        root: ArtcraftRoot::Automation,
    },
    ArtcraftApp {
        slug: "cadcraft",
        mac_app: "CADCraft",
        gui: "cadcraft",
        cli: "cadcraft-cli",
        headless_args: &[],
        // The app must have been started with `--control 7979`
        // (pass it via `artcraft-open` `args`).
        attach_args: Some(&["--connect", "127.0.0.1:7979"]),
        root: ArtcraftRoot::Automation,
    },
    ArtcraftApp {
        slug: "gridcraft",
        mac_app: "GridCraft",
        gui: "gridcraft",
        cli: "gridcraft-cli",
        headless_args: &["--headless"],
        // Bare `mcp` drives the open window while AI agents are on.
        attach_args: Some(&[]),
        root: ArtcraftRoot::None,
    },
    ArtcraftApp {
        slug: "craft-anything",
        mac_app: "Craft Anything",
        gui: "craft-anything",
        cli: "craft-anything-cli",
        headless_args: &[],
        attach_args: None,
        root: ArtcraftRoot::None,
    },
];

fn artcraft_app(slug: &str) -> Option<&'static ArtcraftApp> {
    ARTCRAFT_APPS.iter().find(|a| a.slug == slug)
}

/// The known app slugs, comma-separated, for plain-words errors.
fn artcraft_slugs() -> String {
    ARTCRAFT_APPS
        .iter()
        .map(|a| a.slug)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Confinement flags for a headless server: the directory the agent
/// works in, in the form this app takes.
/// The default ArtCraft headless root: the Forge workdir
/// (`~/forge-anything`), created on first use. Falls back to the
/// server's working directory when the home dir cannot be resolved —
/// the old behaviour, and how files ended up loose in `$HOME` on a
/// deployed server whose unit sets no WorkingDirectory.
fn default_artcraft_root() -> String {
    match crate::service::workdir() {
        Ok(dir) => default_artcraft_root_for(&dir),
        Err(_) => std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .to_string_lossy()
            .into_owned(),
    }
}

/// The default root for an explicit workdir: creates the folder on
/// first use and returns it. Split out so tests can pass a scratch
/// dir instead of touching the real `$HOME`.
fn default_artcraft_root_for(dir: &Path) -> String {
    let _ = std::fs::create_dir_all(dir);
    dir.to_string_lossy().into_owned()
}

fn artcraft_root_argv(entry: &ArtcraftApp, root: &str) -> Vec<String> {
    match entry.root {
        ArtcraftRoot::None => vec![],
        ArtcraftRoot::Automation => vec![
            "--automation-read-root".to_string(),
            root.to_string(),
            "--automation-write-root".to_string(),
            root.to_string(),
        ],
        ArtcraftRoot::ReadWrite => vec![
            "--read-root".to_string(),
            root.to_string(),
            "--write-root".to_string(),
            root.to_string(),
        ],
        ArtcraftRoot::Root => vec!["--root".to_string(), root.to_string()],
        ArtcraftRoot::Positional => vec![root.to_string()],
    }
}

/// Find an ArtCraft binary by name, mirroring `find_chrome`: the
/// `FORGE_ARTCRAFT_CLI_DIR` override first (tests and nonstandard
/// installs), then PATH, then the known install locations. `mac_app`
/// is the /Applications/<App>.app name for the macOS lookup. The
/// AppImage form (`<AppImage> --cli mcp`) is NOT searched: there is no
/// known directory to look in, so a machine with only an AppImage
/// installed gets the plain-words not-installed error.
/// One planned video render: the engine, the exact argv, and where
/// the mp4 lands. Planning is separate from running so detection and
/// argument shape are unit-testable without a renderer installed.
#[derive(Debug)]
struct VideoRenderPlan {
    engine_name: &'static str,
    argv: Vec<String>,
    project: PathBuf,
    output: PathBuf,
}

/// Whether a project's package.json declares a dependency. A plain
/// substring check on the quoted name: enough to tell a Remotion
/// project from a HyperFrames one without a JSON dependency here.
fn project_declares(project: &Path, package: &str) -> bool {
    let Ok(text) = fs::read_to_string(project.join("package.json")) else {
        return false;
    };
    let Ok(parsed) = json::parse(&text) else {
        return false;
    };
    ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .any(|section| {
            parsed
                .get(section)
                .and_then(|deps| deps.get(package))
                .is_some()
        })
}

/// The engine CLI argv prefix for one engine in one project: the
/// project's own node_modules/.bin first, then PATH, then
/// `npx --yes <cli>` when the project declares the dependency (npx
/// then resolves the declared package; an undeclared one is never
/// downloaded silently). `None` when the engine is not available.
fn video_engine_prefix(project: &Path, cli: &str, declared: bool) -> Option<Vec<String>> {
    for name in [cli.to_string(), format!("{cli}.cmd"), format!("{cli}.exe")] {
        let local = project.join("node_modules").join(".bin").join(&name);
        if local.is_file() {
            return Some(vec![local.to_string_lossy().into_owned()]);
        }
    }
    if let Some(found) = crate::platform::find_on_path(cli) {
        return Some(vec![found.to_string_lossy().into_owned()]);
    }
    if declared {
        if let Some(npx) = crate::platform::find_on_path("npx") {
            return Some(vec![
                npx.to_string_lossy().into_owned(),
                "--yes".to_string(),
                cli.to_string(),
            ]);
        }
    }
    None
}

/// Locate the bloodmotion binary: FORGE_BLOODMOTION_DIR first (tests
/// and explicit installs; set-but-empty means not installed), then
/// PATH, then the official installer's locations (~/.local/bin on
/// Linux/macOS, %LOCALAPPDATA%\bloodmotion on Windows).
fn find_bloodmotion() -> Option<PathBuf> {
    let names = ["bloodmotion", "bloodmotion.exe"];
    if let Ok(dir) = std::env::var("FORGE_BLOODMOTION_DIR") {
        if dir.is_empty() {
            return None;
        }
        for name in names {
            let candidate = PathBuf::from(&dir).join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        return None;
    }
    if let Some(found) = crate::platform::find_on_path("bloodmotion") {
        return Some(found);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(format!("{home}/.local/bin/bloodmotion")));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(format!(
            "{local}\\bloodmotion\\bloodmotion.exe"
        )));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Whether a project is an HTML composition folder: an index.html
/// carrying data-composition-id, the page shape bloodmotion and
/// HyperFrames both render.
fn project_is_html_composition(project: &Path) -> bool {
    fs::read_to_string(project.join("index.html"))
        .map(|text| text.contains("data-composition-id"))
        .unwrap_or(false)
}

fn plan_video_render(
    project: &Path,
    engine: Option<&str>,
    composition: Option<&str>,
    entry: Option<&str>,
    output: Option<&str>,
) -> Result<VideoRenderPlan, String> {
    let bloodmotion = find_bloodmotion().map(|p| vec![p.to_string_lossy().into_owned()]);
    plan_video_render_with(project, engine, composition, entry, output, bloodmotion)
}

/// Planning with the bloodmotion prefix injected, so tests never
/// mutate process env (which races parallel test execution).
fn plan_video_render_with(
    project: &Path,
    engine: Option<&str>,
    composition: Option<&str>,
    entry: Option<&str>,
    output: Option<&str>,
    bloodmotion: Option<Vec<String>>,
) -> Result<VideoRenderPlan, String> {
    if !project.is_dir() {
        return Err(format!(
            "video-render: project {} is not a directory",
            project.display()
        ));
    }
    let remotion_declared =
        project_declares(project, "remotion") || project_declares(project, "@remotion/cli");
    let hyperframes_declared = project_declares(project, "hyperframes");
    let remotion = video_engine_prefix(project, "remotion", remotion_declared);
    let hyperframes = video_engine_prefix(project, "hyperframes", hyperframes_declared);
    let html_composition = project_is_html_composition(project);
    let chosen = match engine {
        Some("remotion") => remotion.map(|p| ("Remotion", p)),
        Some("hyperframes") => hyperframes.map(|p| ("HyperFrames", p)),
        Some("bloodmotion") => bloodmotion.map(|p| ("bloodmotion", p)),
        Some(other) => {
            return Err(format!(
                "video-render: unknown engine '{other}' (remotion, hyperframes, bloodmotion)"
            ));
        }
        None => match (remotion_declared, hyperframes_declared) {
            (true, true) => {
                return Err(
                    "video-render: the project declares both Remotion and HyperFrames; pass engine to choose one"
                        .to_string(),
                );
            }
            (true, false) => remotion.map(|p| ("Remotion", p)),
            (false, true) => hyperframes.map(|p| ("HyperFrames", p)),
            // An HTML composition folder with no declared Node engine
            // is bloodmotion's shape: prefer the native binary (no
            // browser) when it is installed.
            (false, false) if html_composition && bloodmotion.is_some() => {
                bloodmotion.map(|p| ("bloodmotion", p))
            }
            (false, false) => match (remotion, hyperframes) {
                (Some(p), None) => Some(("Remotion", p)),
                (None, Some(p)) => Some(("HyperFrames", p)),
                (Some(_), Some(_)) => {
                    return Err(
                        "video-render: both Remotion and HyperFrames are installed and the project declares neither; pass engine to choose one"
                            .to_string(),
                    );
                }
                (None, None) => None,
            },
        },
    };
    let Some((engine_name, mut argv)) = chosen else {
        return Err(
            "video-render: no engine is available for this project (looked for Remotion and HyperFrames in node_modules/.bin and on PATH, and bloodmotion on PATH and in ~/.local/bin). Install bloodmotion (download its installer from https://github.com/bikinmotion/bloodmotion/releases/latest/download/install.sh, read it, then run it; plus FFmpeg), or install a Node engine in the project (npm install remotion @remotion/cli, or npm install hyperframes) with Node.js and FFmpeg present, then call video-render again."
                .to_string(),
        );
    };
    let output_path = match output {
        Some(path) => {
            let path = PathBuf::from(path);
            if path.is_absolute() {
                path
            } else {
                project.join(path)
            }
        }
        None => project.join("out").join("video.mp4"),
    };
    argv.push("render".to_string());
    if engine_name == "bloodmotion" {
        if composition.is_some() || entry.is_some() {
            return Err(
                "video-render: bloodmotion takes neither composition nor entry; the composition id lives in the page's data-composition-id, and the project folder is the input"
                    .to_string(),
            );
        }
        argv.push(project.to_string_lossy().into_owned());
        argv.push("-o".to_string());
        argv.push(output_path.to_string_lossy().into_owned());
        argv.push("--quality".to_string());
        argv.push("high".to_string());
    } else if engine_name == "Remotion" {
        let Some(composition) = composition else {
            return Err(
                "video-render: Remotion needs a composition id (the composition argument); list them with npx remotion compositions"
                    .to_string(),
            );
        };
        if let Some(entry) = entry {
            argv.push(entry.to_string());
        }
        argv.push(composition.to_string());
        argv.push(output_path.to_string_lossy().into_owned());
    } else {
        if let Some(composition) = composition {
            argv.push("-c".to_string());
            argv.push(composition.to_string());
        }
        argv.push("-o".to_string());
        argv.push(output_path.to_string_lossy().into_owned());
    }
    Ok(VideoRenderPlan {
        engine_name,
        argv,
        project: project.to_path_buf(),
        output: output_path,
    })
}

const BLENDER_INSTALL_GUIDANCE: &str = "Install Blender 3.0+ from https://www.blender.org/download/ (Forge never downloads it for you). For the live session, also install the community MCP-for-Blender addon (uvx mcp-for-blender install-addon), enable Interface: MCP for Blender in Edit > Preferences > Add-ons, then start its server from the N-panel; it listens on 127.0.0.1:9876 with no authentication, so keep it localhost-only.";

const MOBBIN_MCP_URL: &str = "https://api.mobbin.com/mcp";

/// The exact Mobbin client config (official manual Streamable HTTP setup).
fn mobbin_client_config() -> String {
    format!(
        "Add Mobbin to your MCP client (official hosted server, Streamable HTTP, OAuth sign-in on first use, no API key; needs a Mobbin Pro/Team/Enterprise plan):\n\n{{\n  \"mcpServers\": {{\n    \"mobbin\": {{\n      \"url\": \"{MOBBIN_MCP_URL}\"\n    }}\n  }}\n}}\n\nClaude Code: claude mcp add --transport http mobbin {MOBBIN_MCP_URL}\nClients that need the transport stated (e.g. Cline) add \"type\": \"streamableHttp\" beside url. Per-client guides: https://docs.mobbin.com/mcp/clients/overview"
    )
}

/// Locate the Blender binary: FORGE_BLENDER_DIR first (tests and explicit
/// installs; set-but-empty means not installed), then PATH, then the usual
/// install locations per platform.
fn find_blender() -> Option<PathBuf> {
    let names = ["blender", "blender.exe"];
    if let Ok(dir) = std::env::var("FORGE_BLENDER_DIR") {
        for name in names {
            let candidate = PathBuf::from(&dir).join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        return None;
    }
    if let Some(found) = crate::platform::find_on_path("blender") {
        return Some(found);
    }
    let mut candidates = vec![
        "/usr/bin/blender".to_string(),
        "/usr/local/bin/blender".to_string(),
        "/snap/bin/blender".to_string(),
        "/Applications/Blender.app/Contents/MacOS/Blender".to_string(),
    ];
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(format!("{home}/.local/bin/blender"));
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(pf) = std::env::var(var) {
            candidates.push(format!("{pf}\\Blender Foundation\\Blender\\blender.exe"));
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(format!(
            "{local}\\Programs\\Blender Foundation\\Blender\\blender.exe"
        ));
    }
    candidates
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

/// Headless argv: blender -b [file.blend] (--python script | --python-expr code).
fn plan_blender_run(
    bin: &Path,
    blend: Option<&str>,
    script: Option<&str>,
    code: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut argv = vec![bin.to_string_lossy().into_owned(), "-b".to_string()];
    if let Some(blend) = blend {
        if !Path::new(blend).is_file() {
            return Err(format!("blender: blend file {blend} does not exist"));
        }
        argv.push(blend.to_string());
    }
    match (script, code) {
        (Some(script), _) => {
            if !Path::new(script).is_file() {
                return Err(format!("blender: script {script} does not exist"));
            }
            argv.push("--python".to_string());
            argv.push(script.to_string());
        }
        (None, Some(code)) => {
            argv.push("--python-expr".to_string());
            argv.push(code.to_string());
        }
        (None, None) => {
            return Err(
                "blender: op run needs script (a .py file) or code (Python expression)".to_string(),
            );
        }
    }
    Ok(argv)
}

/// One call to the MCP-for-Blender addon socket: raw JSON
/// {"type": command, "params": {...}} over TCP, JSON reply
/// {"status": ..., "result": ...}. Returns the reply text.
fn blender_socket_call(
    host: &str,
    port: u16,
    command: &str,
    code: Option<&str>,
    timeout_secs: u64,
) -> Result<String, String> {
    use std::net::TcpStream;
    let addr = format!("{host}:{port}");
    let socket_addr: std::net::SocketAddr = addr
        .parse()
        .map_err(|e| format!("bad address {addr}: {e}"))?;
    let mut stream = TcpStream::connect_timeout(
        &socket_addr,
        std::time::Duration::from_secs(timeout_secs.min(10)),
    )
    .map_err(|e| e.to_string())?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(timeout_secs)));
    let params = match code {
        Some(code) => json::obj(vec![("code", Json::Str(code.to_string()))]),
        None => json::obj(vec![]),
    };
    let payload = json::obj(vec![
        ("type", Json::Str(command.to_string())),
        ("params", params),
    ])
    .to_string_compact();
    stream
        .write_all(payload.as_bytes())
        .map_err(|e| e.to_string())?;
    // The addon replies with one JSON object and keeps the socket open;
    // read until the buffer parses as JSON or the peer closes/times out.
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            if buf.is_empty() {
                return Err(format!("timed out after {timeout_secs}s"));
            }
            break;
        }
        let _ = stream.set_read_timeout(Some(remaining));
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                // Only attempt a parse once the reply can be a
                // complete object; parsing the growing buffer after
                // every chunk is quadratic on a large scene reply.
                if matches!(
                    buf.iter().rev().find(|b| !b.is_ascii_whitespace()),
                    Some(b'}') | Some(b']')
                ) {
                    if let Ok(text) = std::str::from_utf8(&buf) {
                        if json::parse(text).is_ok() {
                            return Ok(text.to_string());
                        }
                    }
                }
            }
            Err(e) => {
                if buf.is_empty() {
                    return Err(e.to_string());
                }
                break;
            }
        }
    }
    if buf.is_empty() {
        return Err("empty reply".to_string());
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// The exact colab-mcp client config (official README) + free-tier limits.
fn colab_client_config() -> String {
    "Add Google Colab to your MCP client (official googlecolab/colab-mcp; needs uv, a local client with notifications/tools/list_changed, and your Google sign-in in the browser session it opens):\n\n{\n  \"mcpServers\": {\n    \"colab-mcp\": {\n      \"command\": \"uvx\",\n      \"args\": [\"git+https://github.com/googlecolab/colab-mcp\"],\n      \"timeout\": 30000\n    }\n  }\n}\n\nFree-tier honesty: GPU is typically an NVIDIA T4 when available and is never guaranteed (quota and availability vary; Google publishes no fixed limits). Sessions run at most 12 hours, idle runtimes time out and are deleted, closing the browser stops free execution, and local files are wiped with the VM — checkpoint to Drive. Prohibited on managed runtimes: crypto mining, torrents, multiple accounts to dodge limits, deepfakes; on free runtimes also SSH/remote control and bypassing the notebook UI. Route heavy renders here only as an opportunistic offload, never a deadline promise.".to_string()
}

/// Locate the cua-driver binary: FORGE_CUA_DRIVER_DIR first (tests and
/// explicit installs), then PATH, then the usual install locations per
/// platform (~/.local/bin, /usr/local/bin, %LOCALAPPDATA%\\Programs\\Cua).
/// True on a Linux Wayland session, where screen capture goes
/// through the xdg-desktop-portal screencast path.
fn is_wayland_session() -> bool {
    cfg!(target_os = "linux") && crate::desktop::wayland_session()
}

/// Environment for the cua-driver child: (set, remove). On
/// GNOME Wayland the driver must be Wayland-only — an X11
/// DISPLAY makes it inject via XTest, Xwayland then opens its
/// own liboeffis RemoteDesktop portal session for that input,
/// and that session (owned by Xwayland, alive for the whole
/// login, not closable by anyone else) keeps GNOME's remote
/// indicator on long after end_session. No DISPLAY means the
/// driver's own libei/portal session, which closes with it.
fn computer_driver_env(
    gnome_wayland: bool,
    fresh: Vec<(String, String)>,
) -> (Vec<(String, String)>, Vec<&'static str>) {
    if !gnome_wayland {
        return (fresh, Vec::new());
    }
    let mut env: Vec<(String, String)> = fresh
        .into_iter()
        .filter(|(k, _)| {
            matches!(
                k.as_str(),
                "WAYLAND_DISPLAY"
                    | "XDG_RUNTIME_DIR"
                    | "DBUS_SESSION_BUS_ADDRESS"
                    | "XDG_CURRENT_DESKTOP"
                    | "XDG_SESSION_TYPE"
            )
        })
        .collect();
    env.push(("CUA_DRIVER_RS_ENABLE_WAYLAND".to_string(), "1".to_string()));
    (env, vec!["DISPLAY", "XAUTHORITY"])
}

/// Cursor position from a cua-driver get_cursor_position result:
/// structuredContent carries {"x":..,"y":..}; the text form may
/// too. Best effort — priming falls back to screen centre.
fn parse_cursor_position(text: &str) -> Option<(f64, f64)> {
    fn num(text: &str, key: &str) -> Option<f64> {
        let marker = format!("\"{key}\":");
        let start = text.find(&marker)? + marker.len();
        let rest = text[start..].trim_start();
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-')))
            .unwrap_or(rest.len());
        rest[..end].parse().ok()
    }
    Some((num(text, "x")?, num(text, "y")?))
}

/// Screen size from a cua-driver get_screen_size result, for
/// the priming move when no cursor position is readable.
fn parse_screen_size(text: &str) -> Option<(f64, f64)> {
    fn num(text: &str, key: &str) -> Option<f64> {
        let marker = format!("\"{key}\":");
        let start = text.find(&marker)? + marker.len();
        let rest = text[start..].trim_start();
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-')))
            .unwrap_or(rest.len());
        rest[..end].parse().ok()
    }
    let w = num(text, "width")?;
    let h = num(text, "height")?;
    (w > 0.0 && h > 0.0).then_some((w, h))
}

/// AT-SPI probe for the GNOME keyboard fallback: prints
/// `active <pid>` for the app whose window is active,
/// `entry <x> <y> <w> <h>` (screen extents) for the first
/// entry of the app with the given pid, `frame <x> <y> <w> <h>`
/// for that app's top-level window extents, and the entry's
/// current value. Extents are NOT reliably logical pixels:
/// an Xwayland app (BitChord) reports physical pixels at
/// twice the logical desktop size, while a native Wayland
/// app reports logical ones. The frame extents are the
/// yardstick: frame width over logical screen width is the
/// divisor that maps entry extents back to desktop
/// coordinates. Dividing by the compositor scale factor
/// (1.25) or by 1 both missed the BitChord entry live, the
/// click stole focus, and the typed text went to app
/// shortcuts instead of the search field.
const ATSPI_PROBE: &str = r#"
import sys
import gi
gi.require_version('Atspi', '2.0')
from gi.repository import Atspi
Atspi.init()
target = int(sys.argv[1])
desktop = Atspi.get_desktop(0)
def states(o):
    return [s.value_nick for s in o.get_state_set().get_states()]
def extents(o):
    c = o.get_component_iface()
    if not c:
        return None
    r = c.get_extents(Atspi.CoordType.SCREEN)
    if r.width > 0 and r.height > 0:
        return (r.x, r.y, r.width, r.height)
    return None
def walk(o, depth=0):
    if depth > 14:
        return None
    try:
        if o.get_role_name() in ('entry', 'text', 'password text'):
            r = extents(o)
            if r:
                value = ''
                try:
                    # Atspi.Text.get_text explicitly: the
                    # PyGObject Accessible.get_text() override
                    # shadows the Text interface method and
                    # takes no range, so iface.get_text(0, -1)
                    # raised TypeError and the probe value was
                    # always empty. Verification then never
                    # matched and the whole fallback reported
                    # failure even when typing had landed.
                    value = Atspi.Text.get_text(o.get_text_iface(), 0, -1) or ''
                except Exception:
                    pass
                return (r[0], r[1], r[2], r[3], value)
        for i in range(o.get_child_count()):
            found = walk(o.get_child_at_index(i), depth + 1)
            if found:
                return found
    except Exception:
        pass
    return None
for i in range(desktop.get_child_count()):
    app = desktop.get_child_at_index(i)
    try:
        pid = app.get_process_id()
    except Exception:
        continue
    for j in range(app.get_child_count()):
        try:
            if 'active' in states(app.get_child_at_index(j)):
                print('active', pid)
        except Exception:
            pass
    if pid == target:
        entry = walk(app)
        if entry:
            print('entry', *entry[:4])
            print('entryvalue\t' + entry[4].replace('\n', ' '))
            for j in range(app.get_child_count()):
                try:
                    r = extents(app.get_child_at_index(j))
                except Exception:
                    r = None
                if r:
                    print('frame', *r)
                    break
"#;

/// (target window active, entry extents, entry value, frame extents)
type AtspiProbe = (
    bool,
    Option<(f64, f64, f64, f64)>,
    String,
    Option<(f64, f64, f64, f64)>,
);

/// Focus the target app's first entry through AT-SPI
/// `grab_focus`. This is the reliable focus proof: entry
/// extents mix coordinate spaces (maximized Xwayland reports
/// 2x logical, windowed reports physical pixels, and neither
/// divisor clicked the entry in both states live — the miss
/// typed into app shortcuts, opening now-playing and pausing
/// playback). grab_focus needs no coordinates at all and
/// landed the text in the BitChord search entry live.
const ATSPI_FOCUS: &str = r#"
import sys
import gi
gi.require_version('Atspi', '2.0')
from gi.repository import Atspi
Atspi.init()
target = int(sys.argv[1])
desktop = Atspi.get_desktop(0)
def walk(o, depth=0):
    if depth > 14:
        return None
    try:
        if o.get_role_name() in ('entry', 'text', 'password text'):
            return o
        for i in range(o.get_child_count()):
            found = walk(o.get_child_at_index(i), depth + 1)
            if found:
                return found
    except Exception:
        pass
    return None
for i in range(desktop.get_child_count()):
    app = desktop.get_child_at_index(i)
    try:
        if app.get_process_id() != target:
            continue
    except Exception:
        continue
    entry = walk(app)
    if entry:
        try:
            print('focused' if entry.grab_focus() else 'refused')
        except Exception:
            print('refused')
        break
"#;

fn atspi_run(script: &str, pid: i64) -> Option<String> {
    let mut cmd = Command::new("python3");
    cmd.arg("-c").arg(script).arg(pid.to_string());
    for (k, v) in fresh_display_env() {
        cmd.env(k, v);
    }
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
            let uid = std::fs::read_to_string("/proc/self/status")
                .ok()
                .and_then(|t| {
                    t.lines()
                        .find(|l| l.starts_with("Uid:"))
                        .and_then(|l| l.split_whitespace().nth(1).map(str::to_string))
                })
                .unwrap_or_else(|| "1000".to_string());
            format!("/run/user/{uid}")
        });
        cmd.env("XDG_RUNTIME_DIR", &runtime);
        cmd.env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={runtime}/bus"),
        );
    }
    // Bounded: a wedged AT-SPI bus must not hang the call.
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let out = loop {
        match child.try_wait() {
            Ok(Some(_)) => break child.wait_with_output().ok()?,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn atspi_grab_focus(pid: i64) -> bool {
    atspi_run(ATSPI_FOCUS, pid).is_some_and(|t| t.trim() == "focused")
}

fn atspi_probe(pid: i64) -> Option<AtspiProbe> {
    let text = atspi_run(ATSPI_PROBE, pid)?;
    let mut active = false;
    let mut entry = None;
    let mut entry_value = String::new();
    let mut frame = None;
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["active", p] if p.parse::<i64>().ok() == Some(pid) => active = true,
            ["entry", x, y, w, h] => {
                entry = Some((
                    x.parse().ok()?,
                    y.parse().ok()?,
                    w.parse().ok()?,
                    h.parse().ok()?,
                ));
            }
            ["frame", x, y, w, h] => {
                frame = Some((
                    x.parse().ok()?,
                    y.parse().ok()?,
                    w.parse().ok()?,
                    h.parse().ok()?,
                ));
            }
            _ => {
                if let Some(v) = line.strip_prefix("entryvalue\t") {
                    entry_value = v.to_string();
                }
            }
        }
    }
    Some((active, entry, entry_value, frame))
}

/// Whether a driver refusal is the GNOME no-trusted-adapter
/// keyboard refusal the desktop-scope fallback can cover.
fn gnome_keyboard_refusal(tool: &str, error: &str) -> bool {
    matches!(tool, "type_text" | "press_key" | "hotkey")
        && (error.contains("trusted Wayland")
            || error.contains("foreground_unavailable")
            || error.contains("background_unavailable")
            || error.contains("uinput")
            || error.contains("EditableText")
            || error.contains("NotSupported")
            || error.contains("not supported"))
}

fn gnome_keyboard_fallback(
    session: &mut ArtcraftSession,
    tool: &str,
    arguments: &Json,
    error: &str,
    timeout: u64,
) -> Option<ArtcraftCall> {
    if !crate::desktop::portal_applies() || !gnome_keyboard_refusal(tool, error) {
        return None;
    }
    let pid = arg_i64(arguments, "pid")
        .or_else(|| arguments.get("target").and_then(|t| arg_i64(t, "pid")))?;
    let (active, entry, before_value, frame) = atspi_probe(pid)?;
    let label = arguments
        .get("session")
        .and_then(Json::as_str)
        .map(str::to_string);
    // Same call at desktop scope: the driver's libei session
    // types into the focus Forge proves, no X11 involved.
    let desktop_call = |session: &mut ArtcraftSession| -> Option<ArtcraftCall> {
        let mut pairs: Vec<(String, Json)> = match arguments {
            Json::Obj(pairs) => pairs
                .iter()
                .filter(|(k, _)| {
                    !matches!(
                        k.as_str(),
                        "pid"
                            | "window_id"
                            | "element_token"
                            | "target"
                            | "scope"
                            | "delivery_mode"
                    )
                })
                .cloned()
                .collect(),
            _ => return None,
        };
        pairs.push(("scope".to_string(), Json::Str("desktop".to_string())));
        pairs.push((
            "delivery_mode".to_string(),
            Json::Str("foreground".to_string()),
        ));
        let call = session.call(tool, &Json::Obj(pairs), timeout).ok()?;
        (!call.is_error).then_some(call)
    };
    let click_entry = |session: &mut ArtcraftSession, divisor: f64| -> bool {
        let Some((x, y, w, h)) = entry else {
            return false;
        };
        let mut args = vec![
            ("scope", Json::Str("desktop".to_string())),
            ("x", Json::Num((x + w / 2.0) / divisor)),
            ("y", Json::Num((y + h / 2.0) / divisor)),
            ("delivery_mode", Json::Str("foreground".to_string())),
        ];
        if let Some(label) = &label {
            args.push(("session", Json::Str(label.clone())));
        }
        matches!(session.call("click", &json::obj(args), timeout), Ok(c) if !c.is_error)
    };
    let (scale, screen_w) = {
        let mut args = vec![];
        if let Some(label) = &label {
            args.push(("session", Json::Str(label.clone())));
        }
        let text = session
            .call("get_screen_size", &json::obj(args), timeout)
            .ok()
            .map(|c| c.text)
            .unwrap_or_default();
        // Last match: per-monitor widths precede the desktop
        // frame's own width in the structured content.
        let num = |marker: &str| -> Option<f64> {
            let start = text.rfind(marker)? + marker.len();
            let rest = text[start..].trim_start();
            let end = rest
                .find(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
                .unwrap_or(rest.len());
            rest[..end].parse::<f64>().ok().filter(|s| *s > 0.0)
        };
        (
            num("\"scale_factor\":").unwrap_or(1.0),
            num("\"width\":").unwrap_or(0.0),
        )
    };
    // Focus proof: a real pointer click on the target app's
    // entry (extents from AT-SPI), then verify the entry value
    // through AT-SPI before claiming success. The divisor
    // mapping extents to logical desktop coordinates comes
    // from the app's own frame: frame width over logical
    // screen width. BitChord (Xwayland) reports a 3072-wide
    // frame on a 1536-wide logical desktop, so the divisor
    // is 2; the compositor scale factor (1.25) and raw
    // coordinates both clicked below the entry live, focus
    // never landed, and the text fired app shortcuts. When
    // the frame is known it is the only candidate tried: a
    // wrong-coordinate retry types into whatever the miss
    // focused. Without a frame, scaled then raw remains.
    // A bare key clicks the entry when there is one, else
    // needs the target already owning the active window.
    let divisors: Vec<f64> = match frame {
        Some((_, _, frame_w, _)) if screen_w > 0.0 && frame_w > 0.0 => {
            vec![frame_w / screen_w]
        }
        _ if scale != 1.0 => vec![scale, 1.0],
        _ => vec![1.0],
    };
    let mut verified = false;
    let call = if tool == "type_text" {
        entry?;
        let text = arguments
            .get("text")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string();
        let mut last = None;
        // grab_focus first: no coordinates, no guessing which
        // pixel space the extents are in. Coordinate clicks
        // remain only as a retry when grab_focus typing left
        // the value completely unchanged (a partial landing
        // must not be typed over).
        let mut attempts: Vec<Option<f64>> = Vec::new();
        if atspi_grab_focus(pid) {
            attempts.push(None);
        }
        attempts.extend(divisors.iter().map(|d| Some(*d)));
        for attempt in attempts {
            if let Some(divisor) = attempt {
                if !click_entry(session, divisor) {
                    continue;
                }
            }
            std::thread::sleep(Duration::from_millis(300));
            last = desktop_call(session);
            if last.is_none() {
                continue;
            }
            std::thread::sleep(Duration::from_millis(300));
            if let Some((_, _, value, _)) = atspi_probe(pid) {
                // Changed AND contains: a value that already
                // held the text before typing must not verify
                // a typing that never landed.
                if !text.is_empty() && value != before_value && value.contains(&text) {
                    verified = true;
                    break;
                }
                if value != before_value {
                    break;
                }
            }
        }
        // Success is gated on verification: a mis-targeted click
        // must not report success when the entry value never
        // matched (or is unreadable). Returning None lets the
        // caller surface the driver's own error instead.
        if !text.is_empty() && !verified {
            return None;
        }
        last?
    } else {
        if entry.is_some() {
            if !atspi_grab_focus(pid) && !click_entry(session, divisors[0]) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(300));
        } else if !active {
            return None;
        }
        desktop_call(session)?
    };
    Some(ArtcraftCall {
        text: format!(
            "{}\ncomputer-call: GNOME keyboard fallback used (driver has no trusted Wayland adapter here; Forge proved focus via AT-SPI{} and typed through the driver's own portal session, no Xwayland).",
            call.text,
            if verified {
                " and verified the entry value"
            } else {
                ""
            }
        ),
        image_png: call.image_png,
        is_error: false,
    })
}

fn find_cua_driver() -> Option<PathBuf> {
    let names = [
        "cua-driver",
        "cua-driver.exe",
        "cua-driver.cmd",
        "cua-driver.bat",
    ];
    if let Ok(dir) = std::env::var("FORGE_CUA_DRIVER_DIR") {
        for name in names {
            let candidate = PathBuf::from(&dir).join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        return None;
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    let mut candidates = vec![
        "/usr/local/bin/cua-driver".to_string(),
        "/usr/bin/cua-driver".to_string(),
    ];
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(format!("{home}/.local/bin/cua-driver"));
        candidates.push(format!("{home}/.cargo/bin/cua-driver"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(format!(
            "{local}\\Programs\\Cua\\cua-driver\\bin\\cua-driver.exe"
        ));
        candidates.push(format!("{local}\\Programs\\Cua\\cua-driver.exe"));
    }
    for candidate in candidates {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn find_artcraft_binary(name: &str, mac_app: &str) -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("FORGE_ARTCRAFT_CLI_DIR") {
        for candidate in [
            PathBuf::from(&dir).join(name),
            PathBuf::from(&dir).join(format!("{name}.exe")),
            PathBuf::from(&dir).join(format!("{name}.cmd")),
            PathBuf::from(&dir).join(format!("{name}.bat")),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let mut candidates = vec![
        format!("/Applications/{mac_app}.app/Contents/MacOS/{name}"),
        format!("/usr/bin/{name}"),
        format!("/usr/local/bin/{name}"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(format!("{home}/.cargo/bin/{name}"));
        candidates.push(format!("{home}/.local/bin/{name}"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(format!(
            "{local}\\Programs\\ArtCraft\\{mac_app}\\{name}.exe"
        ));
    }
    if let Ok(pf) = std::env::var("ProgramFiles") {
        candidates.push(format!("{pf}\\ArtCraft\\{mac_app}\\{name}.exe"));
    }
    for candidate in candidates {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

/// What one upstream `tools/call` returns: the joined text parts,
/// a base64 PNG when the result had an image part, and whether the
/// upstream marked the result an error (a tool-level error, not a
/// transport failure — the session stays alive).
struct ArtcraftCall {
    text: String,
    image_png: Option<String>,
    is_error: bool,
}

/// Resolve the live graphical session's display environment.
/// The Forge service outlives logout (linger), so inherited
/// XAUTHORITY (a per-login mutter file) and WAYLAND_DISPLAY go
/// stale at every relogin; a driver spawned with them dies
/// before asking for remote interaction. Pick the newest
/// mutter Xwayland auth file and a live wayland socket from
/// the runtime dir instead. Empty on non-Linux / no session.
pub(crate) fn fresh_display_env() -> Vec<(String, String)> {
    #[cfg(not(target_os = "linux"))]
    {
        Vec::new()
    }
    #[cfg(target_os = "linux")]
    {
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
            let uid = fs::read_to_string("/proc/self/status")
                .ok()
                .and_then(|t| {
                    t.lines()
                        .find(|l| l.starts_with("Uid:"))
                        .and_then(|l| l.split_whitespace().nth(1).map(str::to_string))
                })
                .unwrap_or_else(|| "1000".to_string());
            format!("/run/user/{uid}")
        });
        let dir = Path::new(&runtime);
        let mut env = Vec::new();
        if let Some(auth) = newest_matching(dir, ".mutter-Xwaylandauth.") {
            env.push(("XAUTHORITY".to_string(), auth.display().to_string()));
        }
        // Wayland socket: keep the inherited name only while
        // its socket file exists; otherwise take a live one.
        let inherited = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
        if inherited.is_empty() || !dir.join(&inherited).exists() {
            if let Some(sock) = newest_matching(dir, "wayland-") {
                if let Some(name) = sock.file_name().and_then(|n| n.to_str()) {
                    if !name.ends_with(".lock") {
                        env.push(("WAYLAND_DISPLAY".to_string(), name.to_string()));
                    }
                }
            }
        }
        if std::env::var("DISPLAY").is_err() && Path::new("/tmp/.X11-unix/X0").exists() {
            env.push(("DISPLAY".to_string(), ":0".to_string()));
        }
        // Session bus + runtime dir: a linger service may inherit
        // neither, and the driver's portal client needs the bus to
        // ask for remote interaction at all.
        env.push(("XDG_RUNTIME_DIR".to_string(), runtime.clone()));
        if Path::new(&runtime).join("bus").exists() {
            env.push((
                "DBUS_SESSION_BUS_ADDRESS".to_string(),
                format!("unix:path={runtime}/bus"),
            ));
        }
        if crate::desktop::portal_applies() {
            env.push(("XDG_CURRENT_DESKTOP".to_string(), "GNOME".to_string()));
            env.push(("XDG_SESSION_TYPE".to_string(), "wayland".to_string()));
        }
        env
    }
}

/// Newest file in `dir` whose name starts with `prefix`.
#[cfg(target_os = "linux")]
fn newest_matching(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with(prefix) || name.ends_with(".lock") {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(t, _)| modified > *t) {
            best = Some((modified, entry.path()));
        }
    }
    best.map(|(_, p)| p)
}

/// Leaf portal session object paths currently registered on
/// the session bus, e.g.
/// `/org/freedesktop/portal/desktop/session/1_1439/ashpd_...`.
/// Empty when busctl or the portal is unavailable. Bounded:
/// a wedged bus must not hang end_session.
fn portal_session_paths() -> Vec<String> {
    if !crate::desktop::portal_applies() {
        return Vec::new();
    }
    let mut cmd = Command::new("busctl");
    cmd.args(["--user", "tree", "org.freedesktop.portal.Desktop"]);
    for (k, v) in fresh_display_env() {
        cmd.env(k, v);
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return Vec::new();
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    let out = loop {
        match child.try_wait() {
            Ok(Some(_)) => match child.wait_with_output() {
                Ok(out) => break out,
                Err(_) => return Vec::new(),
            },
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Vec::new();
            }
        }
    };
    parse_portal_session_paths(&String::from_utf8_lossy(&out.stdout))
}

/// Leaf session paths from `busctl tree` output: a session
/// node `/session/<sender>` and its child
/// `/session/<sender>/<token>` both appear; only the child
/// (the actual session object) counts.
fn parse_portal_session_paths(text: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for line in text.lines() {
        let Some(start) = line.find("/org/freedesktop/portal/desktop/session/") else {
            continue;
        };
        let path = line[start..].trim();
        let rest = &path["/org/freedesktop/portal/desktop/session/".len()..];
        if rest.contains('/') && !paths.iter().any(|p: &String| p == path) {
            paths.push(path.to_string());
        }
    }
    paths
}

/// Stop a cua-driver daemon (the non---direct proxy target) so
/// no process keeps the portal RemoteDesktop session, and its
/// GNOME indicator, alive after end_session. Bounded: a hung
/// stop is killed after a few seconds.
fn stop_cua_daemon(driver: &Path) {
    let Ok(mut child) = Command::new(driver)
        .arg("stop")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
        }
    }
}

/// Gracefully stop a child MCP server, staged so each step gets
/// its chance before the next, harsher one: close its stdin (stdio
/// EOF is the MCP shutdown signal) and wait, then SIGTERM it on
/// unix and wait out the rest of `grace`, then SIGKILL whatever is
/// left. cua-driver needs one of those windows to Close its portal
/// RemoteDesktop/ScreenCast session, or GNOME's remote-desktop
/// indicator stays stuck on; SIGTERM sent immediately would race
/// (and, with no TERM handler, pre-empt) its EOF cleanup. Windows
/// has no SIGTERM; there it keeps the plain kill.
fn terminate_child(
    child: &mut Child,
    stdin: Option<ChildStdin>,
    grace: Duration,
) -> Option<std::process::ExitStatus> {
    #[cfg(unix)]
    fn wait_until(child: &mut Child, deadline: Instant) -> Option<std::process::ExitStatus> {
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => return None,
            }
        }
    }
    drop(stdin);
    #[cfg(unix)]
    {
        let eof_wait = (grace / 2).min(Duration::from_secs(2));
        if let Some(status) = wait_until(child, Instant::now() + eof_wait) {
            return Some(status);
        }
        // No libc dependency in this crate; the system kill(1) is
        // part of every unix base install. Best-effort.
        // Negative pid: the whole process group (setsid spawn),
        // so daemon children holding the portal session get the
        // TERM too. Falls back to the single pid.
        // Only a setsid spawn leads its own group; a plain
        // child's pid is not a pgid and `-pid` would signal an
        // unrelated group or fail.
        let is_leader = Command::new("ps")
            .args(["-o", "pgid=", "-p", &child.id().to_string()])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|t| t.trim().parse::<u32>().ok())
            .is_some_and(|pgid| pgid == child.id());
        let group = format!("-{}", child.id());
        let termed = is_leader
            && Command::new("kill")
                .args(["-TERM", &group])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|st| st.success());
        if !termed {
            let _ = Command::new("kill")
                .args(["-TERM", &child.id().to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        if let Some(status) = wait_until(child, Instant::now() + (grace - eof_wait)) {
            return Some(status);
        }
    }
    #[cfg(not(unix))]
    let _ = grace;
    let _ = child.kill();
    child.wait().ok()
}

/// One live connection to an app's MCP server: the child process, its
/// stdin for requests, the next request id, and the channel the reader
/// thread feeds parsed messages into. One call per app runs at a time
/// (the per-app mutex serializes them); the `State` lock is never held
/// while waiting on the child.
struct ArtcraftSession {
    child: Child,
    stdin: Option<ChildStdin>,
    next_id: u64,
    incoming: mpsc::Receiver<Result<Json, String>>,
}

impl ArtcraftSession {
    /// Spawn the app's MCP server and run the initialize handshake.
    /// `argv` is the full argument list after the CLI binary (starting
    /// with "mcp"). The child's stderr is inherited: its diagnostics
    /// land in the server log, where the operator can see them.
    fn spawn(cli: &Path, argv: &[String], timeout_secs: u64) -> Result<Self, String> {
        Self::spawn_with_env(cli, argv, timeout_secs, &[], &[])
    }

    fn spawn_with_env(
        cli: &Path,
        argv: &[String],
        timeout_secs: u64,
        env: &[(String, String)],
        remove_env: &[&str],
    ) -> Result<Self, String> {
        // Own process group on unix (setsid): a driver that
        // spawns a daemon/helper holding the portal session must
        // die as a group on shutdown, or GNOME's remote
        // indicator stays on after end_session.
        #[cfg(unix)]
        let mut cmd = if Path::new("/usr/bin/setsid").exists() {
            let mut c = Command::new("/usr/bin/setsid");
            c.arg(cli);
            c
        } else {
            Command::new(cli)
        };
        #[cfg(not(unix))]
        let mut cmd = Command::new(cli);
        for key in remove_env {
            cmd.env_remove(key);
        }
        let mut child = cmd
            .args(argv)
            .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| {
                format!(
                    "cannot start the app's MCP server ('{} {}'): {e}",
                    cli.display(),
                    argv.join(" ")
                )
            })?;
        let stdin = child
            .stdin
            .take()
            .ok_or("cannot open the app's MCP server stdin")?;
        let stdout = child
            .stdout
            .take()
            .ok_or("cannot open the app's MCP server stdout")?;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(text) => {
                        if tx.send(json::parse(&text)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ =
                            tx.send(Err(format!("cannot read the app's MCP server output: {e}")));
                        break;
                    }
                }
            }
        });
        let mut session = ArtcraftSession {
            child,
            stdin: Some(stdin),
            next_id: 1,
            incoming: rx,
        };
        let init = json::obj(vec![
            ("jsonrpc", Json::Str("2.0".to_string())),
            ("id", Json::Num(1.0)),
            ("method", Json::Str("initialize".to_string())),
            (
                "params",
                json::obj(vec![
                    ("protocolVersion", Json::Str(PROTOCOL_VERSION.to_string())),
                    ("capabilities", json::obj(vec![])),
                    (
                        "clientInfo",
                        json::obj(vec![
                            ("name", Json::Str(SERVER_NAME.to_string())),
                            ("version", Json::Str(crate::version::version())),
                        ]),
                    ),
                ]),
            ),
        ]);
        session.send(&init)?;
        session.next_id = 2;
        let response = session.wait_for(1, timeout_secs, "initialize")?;
        if response.get("error").is_some() {
            let msg = response
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(Json::as_str)
                .unwrap_or("unknown error");
            return Err(format!("the app's MCP server refused initialize: {msg}"));
        }
        if response.get("result").is_none() {
            return Err("the app's MCP server answered initialize without a result".to_string());
        }
        let initialized = json::obj(vec![
            ("jsonrpc", Json::Str("2.0".to_string())),
            ("method", Json::Str("notifications/initialized".to_string())),
        ]);
        session.send(&initialized)?;
        Ok(session)
    }

    /// Whether the server child is still running.
    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Stop and reap the child gracefully. For cua-driver this is
    /// the real session cleanup: its portal screencast/RemoteDesktop
    /// session and agent-cursor overlay only die with the process; a
    /// logical end_session alone left a stuck screencast behind on
    /// GNOME (panel/dock stopped drawing until the driver was
    /// killed). But a bare SIGKILL skips the driver's own portal
    /// Session.Close, leaving GNOME's remote-desktop indicator
    /// stuck on after end_session — so close stdin (MCP stdio EOF),
    /// SIGTERM on unix, give it a grace period to close its portal
    /// session, and only then SIGKILL.
    fn shutdown(&mut self) {
        let _ = terminate_child(&mut self.child, self.stdin.take(), Duration::from_secs(5));
    }

    /// Send one JSON-RPC message (one line) to the server.
    fn send(&mut self, msg: &Json) -> Result<(), String> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or("the app's MCP server is shut down")?;
        writeln!(stdin, "{}", msg.to_string_compact())
            .map_err(|e| format!("cannot write to the app's MCP server: {e}"))
    }

    /// Wait for the response with `id`, answering server-initiated
    /// requests with "method not found" and dropping notifications
    /// and late responses to older calls.
    fn wait_for(&mut self, id: u64, timeout_secs: u64, what: &str) -> Result<Json, String> {
        let deadline = Instant::now() + Duration::from_secs(timeout_secs);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self.incoming.recv_timeout(remaining) {
                Ok(Ok(msg)) => {
                    if let Some(method) = msg.get("method").and_then(Json::as_str) {
                        // A request or notification from the server.
                        if let Some(req_id) = msg.get("id") {
                            let reply = json::obj(vec![
                                ("jsonrpc", Json::Str("2.0".to_string())),
                                ("id", req_id.clone()),
                                (
                                    "error",
                                    json::obj(vec![
                                        ("code", Json::Num(-32601.0)),
                                        (
                                            "message",
                                            Json::Str(format!("method not found: {method}")),
                                        ),
                                    ]),
                                ),
                            ]);
                            if let Some(stdin) = self.stdin.as_mut() {
                                let _ = writeln!(stdin, "{}", reply.to_string_compact());
                            }
                        }
                        continue;
                    }
                    let msg_id = msg.get("id").and_then(|v| match v {
                        Json::Num(n) => Some(*n as u64),
                        _ => None,
                    });
                    if msg_id == Some(id) {
                        return Ok(msg);
                    }
                    // A late response to an older call; drop it.
                }
                Ok(Err(e)) => return Err(e),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(format!(
                        "timed out after {timeout_secs}s waiting for the app's MCP server ({what})"
                    ));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("the app's MCP server exited".to_string());
                }
            }
        }
    }

    /// One `tools/call` round trip. A JSON-RPC error or a transport
    /// failure is a session failure (Err); an upstream tool error
    /// (`isError`) comes back in the result with `is_error` set.
    fn call(
        &mut self,
        tool: &str,
        arguments: &Json,
        timeout_secs: u64,
    ) -> Result<ArtcraftCall, String> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json::obj(vec![
            ("jsonrpc", Json::Str("2.0".to_string())),
            ("id", Json::Num(id as f64)),
            ("method", Json::Str("tools/call".to_string())),
            (
                "params",
                json::obj(vec![
                    ("name", Json::Str(tool.to_string())),
                    ("arguments", arguments.clone()),
                ]),
            ),
        ]);
        self.send(&req)?;
        let resp = self.wait_for(id, timeout_secs, &format!("tools/call {tool}"))?;
        if let Some(err) = resp.get("error") {
            let msg = err
                .get("message")
                .and_then(Json::as_str)
                .unwrap_or("unknown error");
            return Err(format!("the app's MCP server failed the call: {msg}"));
        }
        let result = resp
            .get("result")
            .ok_or("the app's MCP server answered without a result")?;
        let is_error = result
            .get("isError")
            .and_then(Json::as_bool)
            .unwrap_or(false);
        let mut text_parts = Vec::new();
        let mut image_png = None;
        if let Some(Json::Arr(parts)) = result.get("content") {
            for part in parts {
                let ptype = part.get("type").and_then(Json::as_str).unwrap_or("");
                match ptype {
                    "text" => {
                        if let Some(t) = part.get("text").and_then(Json::as_str) {
                            text_parts.push(t.to_string());
                        }
                    }
                    "image"
                        if image_png.is_none()
                            && part.get("mimeType").and_then(Json::as_str) == Some("image/png") =>
                    {
                        image_png = part.get("data").and_then(Json::as_str).map(str::to_string);
                    }
                    _ => {}
                }
            }
        }
        let mut text = text_parts.join("\n");
        // Upstream structuredContent carries what the text part cannot:
        // cua-driver puts snapshot_id, element_token/frame per element,
        // and the screenshot size there, and click rejects a bare
        // element_index without them. Dropping it (the old behavior)
        // made computer-call unusable end to end. Forward it as JSON
        // after the text, minus tree_markdown, which only duplicates
        // the text part.
        if let Some(Json::Obj(fields)) = result.get("structuredContent") {
            let kept: Vec<(String, Json)> = fields
                .iter()
                .filter(|(k, _)| k != "tree_markdown")
                .cloned()
                .collect();
            if !kept.is_empty() {
                if !text.is_empty() {
                    text.push_str("\n\nstructuredContent: ");
                }
                text.push_str(&Json::Obj(kept).to_string_compact());
            }
        }
        if text.is_empty() {
            if image_png.is_some() {
                text = "the tool returned an image".to_string();
            } else {
                text = result.to_string_compact();
            }
        }
        Ok(ArtcraftCall {
            text,
            image_png,
            is_error,
        })
    }
}

/// Find the element matching `selector`, polling until it appears or
/// `timeout` runs out: a plain CSS selector, or `text=...` for the
/// deepest element whose visible text contains the text (XPath, so the
/// match is the element itself, not `html` or `body` which contain
/// every text on the page).
async fn find_element_wait(
    page: &Page,
    selector: &str,
    timeout: Duration,
) -> Result<chromiumoxide::element::Element, String> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let found = if let Some(text) = selector.strip_prefix("text=") {
            let xpath = format!(
                "//*[contains(normalize-space(), {}) and not(descendant::*[contains(normalize-space(), {})])]",
                xpath_literal(text),
                xpath_literal(text)
            );
            page.find_xpath(xpath).await
        } else {
            page.find_element(selector).await
        };
        match found {
            Ok(element) => return Ok(element),
            Err(e) => {
                if tokio::time::Instant::now() >= deadline {
                    return Err(format!("element not found: {selector} ({e})"));
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    }
}

/// One string as an XPath literal: single quotes normally, double
/// quotes when the text holds a single quote, `concat(...)` when it
/// holds both.
fn xpath_literal(text: &str) -> String {
    if !text.contains('\'') {
        format!("'{text}'")
    } else if !text.contains('"') {
        format!("\"{text}\"")
    } else {
        // Both quote kinds: concat('before', "'", 'after', ...).
        let parts: Vec<String> = text.split('\'').map(|p| format!("'{p}'")).collect();
        format!("concat({})", parts.join(", \"'\", "))
    }
}

/// Encode bytes as standard base64 (with padding).
fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(ALPHABET[(b[0] >> 2) as usize] as char);
        out.push(ALPHABET[(((b[0] & 0x03) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(((b[1] & 0x0F) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(b[2] & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Decode standard base64 (with or without padding) to bytes.
fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut values = Vec::new();
    for c in input.chars() {
        if c.is_whitespace() || c == '=' {
            continue;
        }
        let v = match c {
            'A'..='Z' => c as u8 - b'A',
            'a'..='z' => c as u8 - b'a' + 26,
            '0'..='9' => c as u8 - b'0' + 52,
            '+' => 62,
            '/' => 63,
            _ => return Err(format!("invalid base64 character '{c}'")),
        };
        values.push(v);
    }
    let mut out = Vec::new();
    for chunk in values.chunks(4) {
        let n = chunk.len();
        if n < 2 {
            break;
        }
        out.push((chunk[0] << 2) | (chunk[1] >> 4));
        if n > 2 {
            out.push(((chunk[1] & 0x0F) << 4) | (chunk[2] >> 2));
        }
        if n > 3 {
            out.push(((chunk[2] & 0x03) << 6) | chunk[3]);
        }
    }
    Ok(out)
}

/// Drain a child's stdout/stderr pipes to strings (after it exits).
/// Most bytes kept from one child pipe. The reader keeps draining
/// past the cap (discarding) so the child never blocks on a full
/// pipe, but a command spewing unbounded output cannot grow the
/// server's memory without bound either.
const MAX_PIPE_BYTES: usize = 16 * 1024 * 1024;

/// Drain one child pipe on its own thread, starting now. Reading
/// only after the child exits deadlocks any command whose output
/// passes the pipe buffer (~64 KB): the child blocks writing, the
/// parent blocks waiting, and the call burns its whole timeout.
fn spawn_pipe_reader<R: std::io::Read + Send + 'static>(
    pipe: Option<R>,
) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut kept: Vec<u8> = Vec::new();
        let mut truncated = false;
        if let Some(mut pipe) = pipe {
            let mut chunk = [0u8; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if kept.len() < MAX_PIPE_BYTES {
                            let take = (MAX_PIPE_BYTES - kept.len()).min(n);
                            kept.extend_from_slice(&chunk[..take]);
                            truncated = truncated || take < n;
                        } else {
                            truncated = true;
                        }
                    }
                }
            }
        }
        let mut text = String::from_utf8_lossy(&kept).into_owned();
        if truncated {
            text.push_str("\n[output truncated at 16 MB]");
        }
        text
    })
}

/// One shell result as text: exit code, stdout, stderr. Large
/// output is shaped (error and stack lines plus the tail) and the
/// full log is saved under the workdir `logs/` folder, named in the
/// result, so nothing is lost to a blind truncation and no log file
/// scatters outside the workdir layout.
fn format_shell_result(logs_dir: &Path, code: Option<i32>, stdout: &str, stderr: &str) -> String {
    let shaped_out = shape_output(stdout);
    let shaped_err = shape_output(stderr);
    let mut note = String::new();
    if shaped_out.is_some() || shaped_err.is_some() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = logs_dir.to_path_buf();
        let path = dir.join(format!(
            "shell-{}-{}.log",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        if fs::create_dir_all(&dir).is_ok()
            && fs::write(&path, format!("stdout:\n{stdout}\nstderr:\n{stderr}")).is_ok()
        {
            note = format!("\nfull log: {}", path.display());
        }
    }
    format!(
        "exit {}:\nstdout:\n{}\nstderr:\n{}{}",
        code.map(|c| c.to_string())
            .unwrap_or_else(|| "signal".to_string()),
        shaped_out.as_deref().unwrap_or(stdout),
        shaped_err.as_deref().unwrap_or(stderr),
        note
    )
}

/// Most entries one glob/grep walk visits before it stops. A walk
/// rooted at a home directory or `/` otherwise runs for minutes
/// pinning a core; the cap keeps the tool responsive and the
/// caller still gets the matches found so far.
const MAX_GLOB_ENTRIES: usize = 200_000;

/// Recursively collect paths under `dir` whose path relative to `base`
/// matches the glob pattern. Version-control, build, and dependency
/// directories are never walked, and neither are symlinked
/// directories: following them lets a symlink cycle (common in home
/// directories) recurse effectively forever.
fn collect_glob(dir: &Path, base: &Path, pattern: &str, out: &mut Vec<String>) {
    collect_glob_capped(dir, base, pattern, out, &mut 0);
}

fn collect_glob_capped(
    dir: &Path,
    base: &Path,
    pattern: &str,
    out: &mut Vec<String>,
    visited: &mut usize,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        *visited += 1;
        if *visited > MAX_GLOB_ENTRIES {
            return;
        }
        let name = entry.file_name();
        // `file_type` does not follow symlinks: a symlinked
        // directory is never descended into, so a symlink cycle
        // cannot recurse. Skip such entries outright rather than
        // listing them as files grep would try to read as text.
        let file_type = entry.file_type().ok();
        if file_type.is_some_and(|t| t.is_symlink()) && entry.path().is_dir() {
            continue;
        }
        let is_dir = file_type.map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            if name == ".git" || name == "target" || name == "node_modules" {
                continue;
            }
            collect_glob_capped(&entry.path(), base, pattern, out, visited);
            if *visited > MAX_GLOB_ENTRIES {
                return;
            }
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(base)
            .unwrap_or(&entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        if glob_match(pattern, &rel) {
            out.push(rel);
        }
    }
}

/// Match a glob pattern against a slash-separated path. `**` crosses
/// segments; `*` and `?` stay inside one segment.
fn glob_match(pattern: &str, path: &str) -> bool {
    let p: Vec<&str> = pattern.split('/').collect();
    let s: Vec<&str> = path.split('/').collect();
    glob_segments(&p, &s)
}

fn glob_segments(p: &[&str], s: &[&str]) -> bool {
    // Memoized on (pattern index, path index): the naive recursion
    // re-tries every `**` split exponentially on patterns with
    // several `**` segments.
    fn go(
        p: &[&str],
        s: &[&str],
        pi: usize,
        si: usize,
        memo: &mut std::collections::HashMap<(usize, usize), bool>,
    ) -> bool {
        if let Some(hit) = memo.get(&(pi, si)) {
            return *hit;
        }
        let result = if pi == p.len() {
            si == s.len()
        } else if p[pi] == "**" {
            // `**` matches zero or more segments.
            (si..=s.len()).any(|skip| go(p, s, pi + 1, skip, memo))
        } else if si == s.len() {
            false
        } else {
            glob_segment(p[pi], s[si]) && go(p, s, pi + 1, si + 1, memo)
        };
        memo.insert((pi, si), result);
        result
    }
    go(p, s, 0, 0, &mut std::collections::HashMap::new())
}

/// Match one path segment against a pattern with `*` and `?`.
fn glob_segment(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    glob_chars(&p, &t)
}

fn glob_chars(p: &[char], t: &[char]) -> bool {
    // Classic two-pointer wildcard match with one remembered `*`
    // backtrack point: linear-ish instead of the exponential
    // recursion a pattern like `*a*a*a*a*b` triggers naively.
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut star_ti) = (usize::MAX, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = pi;
            star_ti = ti;
            pi += 1;
        } else if star != usize::MAX {
            pi = star + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// A line diff between two slices, as unified-style `-`/`+`/` ` lines.
/// Longest-common-subsequence DP; the caller caps the input size.
fn diff_lines(a: &[&str], b: &[&str]) -> String {
    let n = a.len();
    let m = b.len();
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = String::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push_str(&format!("  {}\n", a[i]));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push_str(&format!("- {}\n", a[i]));
            i += 1;
        } else {
            out.push_str(&format!("+ {}\n", b[j]));
            j += 1;
        }
    }
    while i < n {
        out.push_str(&format!("- {}\n", a[i]));
        i += 1;
    }
    while j < m {
        out.push_str(&format!("+ {}\n", b[j]));
        j += 1;
    }
    out
}

/// Every tool name, in the order `tools/list` returns them.
const TOOL_NAMES: &[&str] = &[
    "list_skills",
    "read_skill",
    "read_command",
    "scaffold",
    "company_import",
    "list_companies",
    "read_company",
    "read",
    "write",
    "edit",
    "patch",
    "glob",
    "grep",
    "file-diff",
    "shell",
    "session-interrupt",
    "task-status",
    "start-job",
    "get-job-output",
    "list-jobs",
    "stop-job",
    "webfetch",
    "websearch",
    "image-generate",
    "video-generate",
    "browser-open",
    "browser-click",
    "browser-type",
    "browser-read",
    "browser-screenshot",
    "browser-close",
    "skill",
    "subagent",
    "todo",
    "question",
    "session-search",
    "memory-search",
    "memory-snapshot",
    "memory-reflect",
    "memory",
    "binary-overview",
    "list-strings",
    "analyze-javascript-application",
    "issue",
    "skills-search",
    "forge",
    "mcp-events",
    "mcp-resource",
    "artifact",
    "automation",
    "machine",
    "lsp",
    "plan",
    "execute",
    "security",
    "artcraft-open",
    "artcraft-call",
    "artcraft-list",
    "computer-call",
    "computer-list",
    "video-render",
    "blender",
    "mobbin",
    "colab",
    "notchfolk-call",
    "notify",
    "clipboard",
    "desktop-screenshot",
    "packages",
    "skill-create",
    "skill-patch",
    "schedule",
];

/// Whether a name is a tool this server carries (`TOOL_NAMES`), for
/// the policy file's unknown-name warnings.
pub(crate) fn is_known_tool(name: &str) -> bool {
    TOOL_NAMES.contains(&name)
}

/// MCP tool annotations for one tool, so clients can categorize
/// permissions themselves (read-only tools auto-allow, mutations and
/// destructive tools ask) instead of treating every tool as a write.
/// Permission UX belongs to the client; the server's job is to label
/// honestly. Anything unlisted is labelled destructive and open-world,
/// so a future tool asks until it is classified here.
fn tool_annotations(name: &str) -> Json {
    // (read_only, destructive, idempotent, open_world)
    let (read_only, destructive, idempotent, open_world) = match name {
        // Reads: local state only.
        "list_skills"
        | "read_skill"
        | "read_command"
        | "list_companies"
        | "read_company"
        | "read"
        | "glob"
        | "grep"
        | "file-diff"
        | "task-status"
        | "session-search"
        | "memory-search"
        | "memory-snapshot"
        | "forge"
        | "mcp-events"
        | "mcp-resource"
        | "machine"
        | "skill"
        | "subagent"
        | "lsp"
        | "question"
        | "skills-search"
        | "binary-overview"
        | "list-strings"
        | "analyze-javascript-application"
        | "list-jobs"
        | "get-job-output"
        | "artcraft-list"
        | "computer-list" => (true, false, true, false),
        // Reads that reach outside this machine.
        "websearch" | "browser-read" | "browser-screenshot" | "desktop-screenshot" | "mobbin"
        | "colab" => (true, false, true, true),
        // Mutations: change files or server state, undoable or bounded.
        "write" | "edit" | "patch" | "artifact" | "plan" | "memory" | "memory-reflect" | "todo"
        | "scaffold" | "company_import" | "issue" | "notify" | "clipboard" | "packages"
        | "skill-create" | "skill-patch" => (false, false, false, false),
        // Mutations that only stop something: repeating them is harmless.
        "session-interrupt" | "stop-job" => (false, false, true, false),
        // Any Notchfolk tool may be forwarded, including writes and
        // open URLs; the downstream server is the authority.
        "notchfolk-call" => (false, true, false, true),
        // Destructive or arbitrary: code execution, money, arbitrary
        // URLs, driving a browser or a GUI app as the operator, and
        // the security control plane itself (approve/deny/undo).
        _ => (false, true, false, true),
    };
    json::obj(vec![
        ("readOnlyHint", Json::Bool(read_only)),
        ("destructiveHint", Json::Bool(destructive)),
        ("idempotentHint", Json::Bool(idempotent)),
        ("openWorldHint", Json::Bool(open_world)),
    ])
}

/// The `tools/list` payload with every tool's input schema.
fn tools_list() -> Json {
    let tool =
        |name: &str, description: &str, properties: Vec<(&str, Json)>, required: Vec<&str>| {
            json::obj(vec![
                ("name", Json::Str(name.to_string())),
                ("description", Json::Str(description.to_string())),
                ("annotations", tool_annotations(name)),
                (
                    "inputSchema",
                    json::obj(vec![
                        ("type", Json::Str("object".to_string())),
                        (
                            "properties",
                            Json::Obj(
                                properties
                                    .into_iter()
                                    .map(|(k, v)| (k.to_string(), v))
                                    .collect(),
                            ),
                        ),
                        (
                            "required",
                            Json::Arr(
                                required
                                    .into_iter()
                                    .map(|r| Json::Str(r.to_string()))
                                    .collect(),
                            ),
                        ),
                    ]),
                ),
            ])
        };
    let str_prop = |desc: &str| {
        json::obj(vec![
            ("type", Json::Str("string".to_string())),
            ("description", Json::Str(desc.to_string())),
        ])
    };
    let int_prop = |desc: &str| {
        json::obj(vec![
            ("type", Json::Str("integer".to_string())),
            ("description", Json::Str(desc.to_string())),
        ])
    };
    // An id that accepts an integer or a string that parses as one
    // (the `issue` tool's `id`: `1` or `"001"`).
    let int_or_str_prop = |desc: &str| {
        json::obj(vec![
            (
                "type",
                Json::Arr(vec![
                    Json::Str("integer".to_string()),
                    Json::Str("string".to_string()),
                ]),
            ),
            ("description", Json::Str(desc.to_string())),
        ])
    };
    let bool_prop = |desc: &str| {
        json::obj(vec![
            ("type", Json::Str("boolean".to_string())),
            ("description", Json::Str(desc.to_string())),
        ])
    };
    let arr_prop = |desc: &str, item_type: &str| {
        json::obj(vec![
            ("type", Json::Str("array".to_string())),
            ("description", Json::Str(desc.to_string())),
            (
                "items",
                json::obj(vec![("type", Json::Str(item_type.to_string()))]),
            ),
        ])
    };
    let obj_prop = |desc: &str| {
        json::obj(vec![
            ("type", Json::Str("object".to_string())),
            ("description", Json::Str(desc.to_string())),
        ])
    };
    Json::Arr(vec![
        tool(
            "list_skills",
            "List all Forge Anything skills (name + description). Read a skill with read_skill.",
            vec![],
            vec![],
        ),
        tool(
            "read_skill",
            "Read a Forge Anything skill by name. Returns its SKILL.md content, plus the files in its references/ directory when it has one.",
            vec![(
                "name",
                str_prop("The skill name, e.g. \"using-forge-anything\" or \"brainstorming\"."),
            )],
            vec!["name"],
        ),
        tool(
            "read_command",
            "Read a Forge Anything slash command by name. Returns the command's .md file content.",
            vec![(
                "name",
                str_prop("The command name, e.g. \"plan\" (with or without the .md suffix)."),
            )],
            vec!["name"],
        ),
        tool(
            "scaffold",
            "Scaffold a new Forge Anything project into a target directory (the curated skills, agents, commands, docs structure, and department folders).",
            vec![
                (
                    "target",
                    str_prop(
                        "The directory to scaffold into (created when missing). Relative paths resolve against the server's working directory.",
                    ),
                ),
                (
                    "name",
                    str_prop(
                        "Project name for the generated README (default: the target directory's name).",
                    ),
                ),
                (
                    "force",
                    json::obj(vec![
                        ("type", Json::Str("boolean".to_string())),
                        (
                            "description",
                            Json::Str(
                                "Scaffold into a non-empty directory (default false).".to_string(),
                            ),
                        ),
                    ]),
                ),
            ],
            vec!["target"],
        ),
        tool(
            "company_import",
            "Import an agent-company package into a project (copies it under company/<slug>/, self-contained). The package must have COMPANY.md with schema agentcompanies/v1.",
            vec![
                ("from", str_prop("The company package directory to import.")),
                (
                    "dir",
                    str_prop(
                        "The target project directory (default: the server's working directory).",
                    ),
                ),
                (
                    "force",
                    bool_prop("Overwrite the company if it is already imported (default false)."),
                ),
            ],
            vec!["from"],
        ),
        tool(
            "list_companies",
            "List the agent-company packages imported in a project (one line per company: name, slug, description, manifest counts).",
            vec![(
                "dir",
                str_prop("The project directory (default: the server's working directory)."),
            )],
            vec![],
        ),
        tool(
            "read_company",
            "Read one imported agent-company package: its full COMPANY.md body, then one line per manifest in the package.",
            vec![
                ("slug", str_prop("The slug of the imported company.")),
                (
                    "dir",
                    str_prop("The project directory (default: the server's working directory)."),
                ),
            ],
            vec!["slug"],
        ),
        tool(
            "read",
            "Read a file's text, optionally a line range (1-based offset, up to limit lines). A partial read of a large file appends an outline of the headings and declarations outside the returned range.",
            vec![
                (
                    "path",
                    str_prop("The file path (relative to the working directory, or absolute)."),
                ),
                (
                    "offset",
                    int_prop("First line to return (1-based; default 1)."),
                ),
                (
                    "limit",
                    int_prop("How many lines to return (0 = to the end)."),
                ),
            ],
            vec!["path"],
        ),
        tool(
            "write",
            "Create or replace a file with the given text (parent directories are created). After writing a source file, the project checker runs (cargo check, tsc --noEmit, go vet, ruff) and its summary is appended; diagnostics:false turns that off.",
            vec![
                ("path", str_prop("The file path.")),
                ("content", str_prop("The file text.")),
                (
                    "diagnostics",
                    bool_prop("Run the project checker after writing (default true)."),
                ),
            ],
            vec!["path", "content"],
        ),
        tool(
            "edit",
            "Replace one exact string in a file (the old text must match exactly once). Post-write diagnostics run as with write; diagnostics:false turns them off.",
            vec![
                ("path", str_prop("The file path.")),
                ("old", str_prop("The exact text to replace.")),
                ("new", str_prop("The replacement text.")),
                (
                    "diagnostics",
                    bool_prop("Run the project checker after editing (default true)."),
                ),
            ],
            vec!["path", "old", "new"],
        ),
        tool(
            "patch",
            "Apply several exact-string edits at once (validated first; nothing is written if any fails). Post-write diagnostics run once per touched project; diagnostics:false turns them off.",
            vec![
                (
                    "edits",
                    arr_prop("Edits as {path, old, new} objects.", "object"),
                ),
                (
                    "diagnostics",
                    bool_prop("Run the project checker after patching (default true)."),
                ),
            ],
            vec!["edits"],
        ),
        tool(
            "glob",
            "Find paths matching a glob pattern (*, ?, **), relative to dir.",
            vec![
                ("pattern", str_prop("The glob pattern, e.g. 'src/**/*.rs'.")),
                (
                    "dir",
                    str_prop("The directory to search (default: the working directory)."),
                ),
            ],
            vec!["pattern"],
        ),
        tool(
            "grep",
            "Search files for a literal string (substring), or a regular expression with regex:true. At most 200 matches.",
            vec![
                (
                    "pattern",
                    str_prop(
                        "The literal string to find, or the regular expression when regex is true.",
                    ),
                ),
                (
                    "regex",
                    bool_prop("Treat the pattern as a regular expression (default false)."),
                ),
                (
                    "dir",
                    str_prop("The directory to search (default: the working directory)."),
                ),
                (
                    "glob",
                    str_prop("Limit the files, e.g. '**/*.rs' (default '**/*')."),
                ),
                (
                    "case_insensitive",
                    bool_prop("Match without case (default false)."),
                ),
            ],
            vec!["pattern"],
        ),
        tool(
            "file-diff",
            "A line diff between two files (unified-style -/+ lines). Files over 1000 lines are refused.",
            vec![
                ("a", str_prop("The first file path.")),
                ("b", str_prop("The second file path.")),
            ],
            vec!["a", "b"],
        ),
        tool(
            "shell",
            "Run a command through the local shell (sh -c on Unix, PowerShell on Windows). Sync by default; async returns a task id. Workdir layout rule: files a command creates go in their folder under the Forge workdir, never scattered in the workdir root or the user home: redirected logs to logs/, scripts to scripts/, render or build projects to projects/ (output stays inside the project), images to images/, videos to videos/.",
            vec![
                ("command", str_prop("The command to run.")),
                (
                    "timeout",
                    int_prop("Seconds to wait (default 30, max 300)."),
                ),
                (
                    "async",
                    bool_prop("Run in the background and return a task id (default false)."),
                ),
            ],
            vec!["command"],
        ),
        tool(
            "session-interrupt",
            "Stop a running async shell task by id.",
            vec![("task_id", int_prop("The task id from an async shell call."))],
            vec!["task_id"],
        ),
        tool(
            "task-status",
            "The state of an async shell task (running, or done with its exit code, stdout, and stderr).",
            vec![("task_id", int_prop("The task id from an async shell call."))],
            vec!["task_id"],
        ),
        tool(
            "start-job",
            "Start a long-running shell command in the background and return a job id (the unified process runner). The command runs as <shell> -c <command> (default shell sh) with stdout and stderr written to a log file under logs/jobs/ in the Forge workdir; read the log with get-job-output, list jobs with list-jobs, stop one with stop-job. Optional readiness wait: wait_for_regex (pattern in the log), wait_for_port (TCP port open on localhost), and settle_ms must all hold before the call returns ready, bounded by wait_timeout seconds; a process that exits first fails fast. Jobs live in memory only and do not survive a server restart. For a command that must finish before you continue, use shell instead.",
            vec![
                ("command", str_prop("The command to run.")),
                (
                    "shell",
                    str_prop("The shell to run it through (default sh). Invoked with -c."),
                ),
                (
                    "cwd",
                    str_prop("The directory to run in (default: the server's working directory)."),
                ),
                (
                    "label",
                    str_prop("A display name for the job (default: the command)."),
                ),
                (
                    "wait_for_regex",
                    str_prop("Block until this regular expression matches the job log."),
                ),
                (
                    "wait_for_port",
                    int_prop("Block until this TCP port accepts connections on 127.0.0.1."),
                ),
                (
                    "settle_ms",
                    int_prop(
                        "Milliseconds to wait after the conditions hold (default 0, max 60000).",
                    ),
                ),
                (
                    "wait_timeout",
                    int_prop("Seconds to wait for readiness (default 30, max 300)."),
                ),
            ],
            vec!["command"],
        ),
        tool(
            "get-job-output",
            "The status and recent output of a background job (read-only): its log tail while it runs and after it finishes. Needs job_id.",
            vec![
                ("job_id", int_prop("The job id from a start-job call.")),
                (
                    "tail",
                    int_prop("How many of the last log lines to return (default 50, max 500)."),
                ),
            ],
            vec!["job_id"],
        ),
        tool(
            "list-jobs",
            "List the background jobs (recent and running): one line per job with its id, status, label, command, elapsed seconds, and log path. Read-only.",
            vec![],
            vec![],
        ),
        tool(
            "stop-job",
            "Stop a running background job by id (kills the shell process; its log stays readable with get-job-output). Needs job_id.",
            vec![("job_id", int_prop("The job id from a start-job call."))],
            vec!["job_id"],
        ),
        tool(
            "webfetch",
            "Fetch one http(s) URL as text. With a web endpoint configured (--web-api-base / FORGE_WEB_API_BASE), posts {base}/web/fetch first and falls back to a direct fetch.",
            vec![
                ("url", str_prop("The URL to fetch.")),
                (
                    "max_chars",
                    int_prop("Truncate the body to this many characters (default 20000)."),
                ),
            ],
            vec!["url"],
        ),
        tool(
            "websearch",
            "Search the web. With a web endpoint configured (--web-api-base / FORGE_WEB_API_BASE), posts {base}/search first; otherwise DuckDuckGo, Brave, then Bing. Up to 10 results.",
            vec![("query", str_prop("The search query."))],
            vec!["query"],
        ),
        tool(
            "image-generate",
            "Generate an image from a prompt (OpenAI-compatible images endpoint). Default output is images/ in the Forge workdir. Needs an API key: --image-api-key, FORGE_IMAGE_API_KEY, or the saved config (optional --image-api-base / FORGE_IMAGE_API_BASE, default https://api.openai.com/v1, and --image-model / FORGE_IMAGE_MODEL, default dall-e-3).",
            vec![
                ("prompt", str_prop("The image prompt.")),
                ("size", str_prop("Image size, e.g. '1024x1024' (default).")),
                (
                    "output",
                    str_prop("Where to save the image (default: a temp file)."),
                ),
            ],
            vec!["prompt"],
        ),
        tool(
            "video-generate",
            "Generate a video from a prompt (OpenAI-compatible videos endpoint). Default output is videos/ in the Forge workdir. Needs an API key: --video-api-key, FORGE_VIDEO_API_KEY, or the saved config (optional --video-api-base / FORGE_VIDEO_API_BASE, default https://api.openai.com/v1, and --video-model / FORGE_VIDEO_MODEL, default sora-2).",
            vec![
                ("prompt", str_prop("The video prompt.")),
                ("size", str_prop("Video size, e.g. '1280x720' (default).")),
                (
                    "output",
                    str_prop("Where to save the video (default: a temp file)."),
                ),
            ],
            vec!["prompt"],
        ),
        tool(
            "browser-open",
            "Open a URL in the browser (a system Chrome/Chromium over CDP, or Firefox over BiDi with browser=firefox; headed when the machine has a display, headless on a server). One browser session per server process, one page; a new call reuses the page when the headless setting matches. Destructive, open-world: it loads a page outside the repo. Needs a Chrome/Chromium/Brave or Firefox-family binary installed; without one it errors in plain words.",
            vec![
                ("url", str_prop("The http(s) URL to open.")),
                (
                    "headless",
                    bool_prop(
                        "Headless (default: false when a display exists, true on a server). The window is visible so the operator can watch and take over.",
                    ),
                ),
                (
                    "wait_until",
                    str_prop(
                        "domcontentloaded, load, or networkidle (default domcontentloaded). networkidle waits for load complete, not true request quiescence.",
                    ),
                ),
                ("timeout", int_prop("Seconds to wait (default 30, max 60).")),
                (
                    "browser",
                    str_prop(
                        "chrome (default when installed) or firefox (Firefox/LibreWolf/Waterfox over BiDi).",
                    ),
                ),
            ],
            vec!["url"],
        ),
        tool(
            "browser-click",
            "Click the element matching a CSS selector (or text=... for the deepest element whose visible text contains it). Destructive, open-world: it changes the page. Errors when no page is open, or the element does not appear within the timeout.",
            vec![
                (
                    "selector",
                    str_prop("CSS selector, or text=... to match by visible text."),
                ),
                (
                    "timeout",
                    int_prop("Seconds to wait for the element (default 10, max 30)."),
                ),
            ],
            vec!["selector"],
        ),
        tool(
            "browser-type",
            "Type text into the element matching a CSS selector (or text=...). Clears the field first unless clear is false; presses Enter after typing when press_enter is true. Destructive, open-world: it changes the page. Errors when no page is open, or the element does not appear within the timeout.",
            vec![
                (
                    "selector",
                    str_prop("CSS selector, or text=... to match by visible text."),
                ),
                ("text", str_prop("The text to type.")),
                (
                    "press_enter",
                    bool_prop("Press Enter after typing (default false)."),
                ),
                ("clear", bool_prop("Clear the field first (default true).")),
                (
                    "timeout",
                    int_prop("Seconds to wait for the element (default 10, max 30)."),
                ),
            ],
            vec!["selector", "text"],
        ),
        tool(
            "browser-read",
            "Read the open page's visible text (not raw HTML), with its title and URL. Read-only; it never writes.",
            vec![
                (
                    "selector",
                    str_prop("The element to read (CSS selector, default body)."),
                ),
                (
                    "max_chars",
                    int_prop(
                        "Truncate the text to this many characters (default 20000, max 50000).",
                    ),
                ),
            ],
            vec![],
        ),
        tool(
            "browser-screenshot",
            "Screenshot the open page as a PNG (image content plus the saved file path in text). Read-only; it never writes to the page.",
            vec![(
                "full_page",
                bool_prop("Capture beyond the viewport (default false)."),
            )],
            vec![],
        ),
        tool(
            "browser-close",
            "Close the browser (and its page). Destructive, open-world: it ends the session.",
            vec![],
            vec![],
        ),
        tool(
            "skill",
            "Read a skill by name (name, description, and full SKILL.md text).",
            vec![("name", str_prop("The skill name."))],
            vec!["name"],
        ),
        tool(
            "subagent",
            "Resolve an agent to delegate to (returns its SOUL.md + MEMORY.md + the goal).",
            vec![
                (
                    "agent",
                    str_prop("The agent slug, e.g. 'software-engineer'."),
                ),
                ("goal", str_prop("The goal for the agent.")),
            ],
            vec!["agent", "goal"],
        ),
        tool(
            "todo",
            "The server's todo list (add, list, complete, clear).",
            vec![
                ("op", str_prop("add, list, complete, or clear.")),
                ("text", str_prop("The todo text (for add).")),
                ("id", int_prop("The todo id (for complete).")),
            ],
            vec!["op"],
        ),
        tool(
            "question",
            "Ask the operator a clarifying question (returns the question + options for the client to present).",
            vec![
                ("question", str_prop("The question.")),
                (
                    "options",
                    arr_prop(
                        "Answer options (strings, or {label, description} objects).",
                        "object",
                    ),
                ),
            ],
            vec!["question"],
        ),
        tool(
            "session-search",
            "Search persisted session records (every tool call: name, arguments, result, timestamp, session id) with SQLite FTS5, ranked by bm25. Records survive restarts. Raw records, no summarization.",
            vec![
                ("query", str_prop("The FTS5 query.")),
                ("session", str_prop("Restrict to one session id.")),
                (
                    "max_results",
                    int_prop("Maximum records (default 10, max 50)."),
                ),
            ],
            vec!["query"],
        ),
        tool(
            "memory-search",
            "Search the Forge memory corpus for a literal string (substring, not regex): the project MEMORY.md, the agent MEMORY.md files (repo scope first, then the user scope, then the built-in bundle; an agent slug in an earlier layer wins), the department READMEs, and the user-scope MEMORY.md. One matching line per result, as path:line: text. Read-only; it never writes.",
            vec![
                ("query", str_prop("The literal string to find.")),
                (
                    "case_insensitive",
                    bool_prop("Match without case (default false)."),
                ),
                (
                    "max_results",
                    int_prop("Maximum matches to return (default 50, max 200)."),
                ),
            ],
            vec!["query"],
        ),
        tool(
            "memory-snapshot",
            "The frozen curated memory for this session: project MEMORY.md, user USER.md, and one agent's MEMORY.md when agent names it. Rendered once, then identical all session. Read it at session start; mid-session writes appear next session.",
            vec![("agent", str_prop("The agent slug to include."))],
            vec![],
        ),
        tool(
            "memory-reflect",
            "Reflect a source into memory proposals, deterministically, no model call. Source is \"session\" (persisted records) or a file path. Dry run by default: new, merge, and conflict proposals. With apply true, new and merge write through the memory tool semantics; conflicts never apply. Never scheduled, never automatic.",
            vec![
                ("source", str_prop("\"session\" or a file path.")),
                (
                    "apply",
                    bool_prop("Write new and merge proposals (default false)."),
                ),
                ("target", str_prop("\"memory\" (default) or \"user\".")),
                (
                    "file",
                    str_prop("For target memory: \"project\" (default) or an agent slug."),
                ),
            ],
            vec!["source"],
        ),
        tool(
            "memory",
            "The only write path for curated memory: add, patch, or remove one entry in the project MEMORY.md (target memory, default), an agent's MEMORY.md (target memory with file <slug>), or the user-scope USER.md (target user). An entry is one bullet line. Add rejects an exact duplicate and errors when the file budget is exceeded (project 8,000 chars, agent 4,000, user 2,000); patch and remove match one entry by a unique substring. Every write is snapshotted first and written atomically. Never retain secrets (tokens, passwords, keys, bearer values).",
            vec![
                (
                    "target",
                    str_prop(
                        "Where the entry lives: \"memory\" (the project or an agent) or \"user\" (the user-scope USER.md).",
                    ),
                ),
                (
                    "action",
                    str_prop("What to do: \"add\", \"patch\", or \"remove\"."),
                ),
                (
                    "content",
                    str_prop("The entry text for add, or the replacement text for patch."),
                ),
                (
                    "old_text",
                    str_prop("The substring identifying the entry for patch or remove."),
                ),
                (
                    "file",
                    str_prop("For target memory: \"project\" (default) or an agent slug."),
                ),
            ],
            vec!["target", "action"],
        ),
        tool(
            "binary-overview",
            "Identify a binary (format, architecture, headers) and report its sections, imports, and exports. ELF, PE, and Mach-O get full detail; fat Mach-O gets the same detail per slice; Unix archives list their members; anything else is an error naming its magic bytes. Read-only; the binary is never executed.",
            vec![("path", str_prop("The binary file path."))],
            vec!["path"],
        ),
        tool(
            "list-strings",
            "List the printable ASCII strings in a binary, one per line as offset: string (offset in decimal and hex). Read-only.",
            vec![
                ("path", str_prop("The binary file path.")),
                (
                    "min_length",
                    int_prop("Minimum string length (default 4, min 2, max 32)."),
                ),
                (
                    "max_results",
                    int_prop("Maximum strings to return (default 200, max 1000)."),
                ),
            ],
            vec!["path"],
        ),
        tool(
            "analyze-javascript-application",
            "Structural analysis of a JavaScript application: a file gets its module kind, imports, and exports with line numbers; a directory gets a file inventory, entry points (package.json main/module/bin/exports, index files, shebangs), and aggregate imports/exports. The directory walk skips node_modules, .git, and .hg. No full parse: dynamic imports with computed specifiers and TypeScript-only syntax are reported heuristically. Read-only.",
            vec![(
                "path",
                str_prop(
                    "The JavaScript file (.js, .mjs, .cjs, .jsx, .ts, .tsx) or app directory.",
                ),
            )],
            vec!["path"],
        ),
        tool(
            "issue",
            "File-based issues in .agents/issues/<id>.md (git syncs them). Ops: create needs title; list filters by status; get/update/status/comment need id; update changes title and/or body; status is one of open, in-progress, blocked, closed; comment appends a dated bullet under ## Comments.",
            vec![
                (
                    "op",
                    str_prop("create, list, get, update, status, or comment."),
                ),
                (
                    "id",
                    int_or_str_prop(
                        "The issue id (for get, update, status, comment); an integer, or a zero-padded string like \"001\".",
                    ),
                ),
                (
                    "title",
                    str_prop("The issue title (for create; the new title for update)."),
                ),
                (
                    "body",
                    str_prop("The issue body, markdown (for create; the new body for update)."),
                ),
                (
                    "status",
                    str_prop(
                        "The issue status: open, in-progress, blocked, or closed (for the list filter and status).",
                    ),
                ),
                ("text", str_prop("The comment text (for comment).")),
            ],
            vec!["op"],
        ),
        tool(
            "skills-search",
            "Search Forge Anything skills by a word or phrase (literal substring, not regex) over the skill name, description, and SKILL.md body. Name matches rank first, then description, then body. Returns a JSON array of {name, description, matched_in, excerpt}. Read-only; it never writes.",
            vec![
                ("query", str_prop("The word or phrase to find.")),
                (
                    "case_insensitive",
                    bool_prop("Match without case (default true)."),
                ),
                (
                    "max_results",
                    int_prop("Maximum skills to return (default 20, max 100)."),
                ),
            ],
            vec!["query"],
        ),
        tool(
            "forge",
            "This server's session info (name, version, working directory, source, tool count, uptime).",
            vec![],
            vec![],
        ),
        tool(
            "mcp-events",
            "This server's event log (one line per tool call).",
            vec![],
            vec![],
        ),
        tool(
            "mcp-resource",
            "Read a Forge resource by URI: forge://skills/<name>, forge://commands/<name>, forge://agents/<slug>.",
            vec![("uri", str_prop("The resource URI."))],
            vec!["uri"],
        ),
        tool(
            "artifact",
            "Write a durable output file (a report, a note, a generated doc) and return its path.",
            vec![
                ("path", str_prop("The file path.")),
                ("content", str_prop("The file text.")),
            ],
            vec!["path", "content"],
        ),
        tool(
            "automation",
            "Run a script file through the local shell (same timeout as shell).",
            vec![
                ("script", str_prop("The script path.")),
                (
                    "timeout",
                    int_prop("Seconds to wait (default 30, max 300)."),
                ),
            ],
            vec!["script"],
        ),
        tool(
            "machine",
            "This machine's facts (OS, architecture, working directory, CPU count, forge-anything version).",
            vec![],
            vec![],
        ),
        tool(
            "lsp",
            "Text-based symbol lookup (definition, references, symbols). No language server; grep over the code.",
            vec![
                ("op", str_prop("definition, references, or symbols.")),
                (
                    "symbol",
                    str_prop("The symbol name (for definition/references)."),
                ),
                (
                    "path",
                    str_prop("The file (symbols) or directory (definition/references)."),
                ),
            ],
            vec!["op"],
        ),
        tool(
            "plan",
            "Write a plan file from a goal (docs/plans/<name>.md under the source checkout, or path when given).",
            vec![
                ("goal", str_prop("The goal.")),
                ("name", str_prop("The plan name (default 'plan').")),
                (
                    "path",
                    str_prop("Where to write the plan (overrides the default location)."),
                ),
                ("phases", arr_prop("Phase names.", "string")),
                ("tasks", arr_prop("Task lines.", "string")),
            ],
            vec!["goal"],
        ),
        tool(
            "execute",
            "Run several tool calls in one request, in order (a nested execute is rejected).",
            vec![(
                "calls",
                arr_prop("Calls as {tool, arguments} objects.", "object"),
            )],
            vec!["calls"],
        ),
        tool(
            "security",
            "The operator control plane for the security layer. Ops: list (pending approvals, then the last 10 decided), approve (replay a queued call, needs id), deny (needs id), snapshots (list undo snapshots), undo (restore a file's snapshotted bytes, needs id), policy (the effective policy). Always allowed, never queued, exempt from the rate limit.",
            vec![
                (
                    "op",
                    str_prop("list, approve, deny, snapshots, undo, or policy."),
                ),
                (
                    "id",
                    int_prop("The approval id (approve, deny) or snapshot id (undo)."),
                ),
            ],
            vec!["op"],
        ),
        tool(
            "artcraft-open",
            "Open an ArtCraft app on the screen (FigCraft, WordCraft, and the other Crafting Apps): checks the app is installed, then spawns its GUI. Only works when the server runs on the same machine as the screen. Needs app (one of the 17 slugs).",
            vec![
                (
                    "app",
                    str_prop(
                        "The app to open: photocraft, vectorcraft, filmcraft, lightcraft, pdfcraft, effectcraft, anicraft, designcraft, figcraft, texturecraft, materialcraft, soundcraft, wordcraft, deckcraft, cadcraft, gridcraft, or craft-anything.",
                    ),
                ),
                (
                    "file",
                    str_prop("A document to open in the app (optional)."),
                ),
                (
                    "args",
                    arr_prop(
                        "Extra CLI arguments passed to the app binary (optional), e.g. --control 7979 for CADCraft attach.",
                        "string",
                    ),
                ),
            ],
            vec!["app"],
        ),
        tool(
            "artcraft-call",
            "Call one tool on an ArtCraft app's own MCP server (FigCraft, WordCraft, and the other Crafting Apps) to work in the user's own design documents: create and edit frames, text, shapes, and colors. Forwards the call to <app>-cli mcp over stdio and returns its result. The server is spawned on first use per app and reused. attach connects to the running app instead of a headless server (only FigCraft, LightCraft, CADCraft, DesignCraft, and GridCraft have an attach mode). Needs app and tool; call with tool=list_commands first to see what the app offers.",
            vec![
                (
                    "app",
                    str_prop(
                        "The app: photocraft, vectorcraft, filmcraft, lightcraft, pdfcraft, effectcraft, anicraft, designcraft, figcraft, texturecraft, materialcraft, soundcraft, wordcraft, deckcraft, cadcraft, gridcraft, or craft-anything.",
                    ),
                ),
                (
                    "tool",
                    str_prop("The upstream tool name (e.g. list_commands, type_text)."),
                ),
                (
                    "arguments",
                    obj_prop("The upstream tool's arguments object (optional, default {})."),
                ),
                (
                    "attach",
                    bool_prop(
                        "Work in the running app window instead of a headless server (default false).",
                    ),
                ),
                (
                    "root",
                    str_prop(
                        "The directory the headless agent works in (optional, default: ~/forge-anything, the Forge workdir).",
                    ),
                ),
                (
                    "timeout",
                    int_prop("Seconds to wait for the app's server (default 30, max 60)."),
                ),
            ],
            vec!["app", "tool"],
        ),
        tool(
            "artcraft-list",
            "List the 17 ArtCraft apps (FigCraft, WordCraft, and the other Crafting Apps) with installed or not, one line each: which ones artcraft-call can reach. No arguments. Installed means the app's CLI binary was found (PATH, FORGE_ARTCRAFT_CLI_DIR, or the usual install locations); AppImage installs are not auto-detected. Spawns nothing.",
            vec![],
            vec![],
        ),
        tool(
            "computer-call",
            "Drive the operator's real desktop through cua-driver, the cross-platform computer-use driver (macOS, Windows, Linux): list apps and windows, snapshot a window's accessibility tree (get_window_state, element-only: Forge forces include_screenshot=false and blocks get_desktop_state/zoom capture on Wayland unless allow_capture=true, because portal capture can wedge the GNOME panel/dock), click, type_text, press_key, hotkey, scroll, drag, launch_app. Forwards one call to `cua-driver mcp` over stdio and returns its result, image included. The driver is spawned on first use and reused; on GNOME Wayland start_session primes the driver's own remote-interaction portal session upfront, so the operator approves one dialog at the start and later clicks/keys reuse it, and end_session closes the driver process so the remote indicator turns off, and the next call respawns it. Always end_session when the run is done. Needs tool; call computer-list first to see what the driver offers. Optional narration: one short spoken line for this step, played on the machine when voice narration is configured (config voice-api-base/voice-model); without it a narrator model or template speaks, and unset or muted means silent. Only works when the server runs on the machine with the screen; on Linux Wayland, native windows need the driver's Wayland path and input may need ydotool.",
            vec![
                (
                    "tool",
                    str_prop(
                        "The cua-driver tool name (e.g. list_windows, get_window_state, click, type_text).",
                    ),
                ),
                (
                    "arguments",
                    obj_prop("The driver tool's arguments object (optional, default {})."),
                ),
                (
                    "timeout",
                    int_prop("Seconds to wait for the driver (default 30, max 60)."),
                ),
                (
                    "allow_capture",
                    bool_prop(
                        "Allow screen capture for this call (get_window_state screenshot, get_desktop_state, zoom). Default false: element-only, which keeps GNOME/Wayland portal capture from wedging the shell panel and dock.",
                    ),
                ),
                (
                    "narration",
                    str_prop(
                        "Optional one short spoken line for this step (voice narration; silent when unconfigured or muted).",
                    ),
                ),
            ],
            vec!["tool"],
        ),
        tool(
            "computer-list",
            "List what cua-driver offers on this machine: whether the driver binary is installed and, when it is, its tools (one line each, from `cua-driver list-tools`). No arguments. Installed means the binary was found on PATH, in FORGE_CUA_DRIVER_DIR, or in the usual install locations. Read-only.",
            vec![],
            vec![],
        ),
        tool(
            "video-render",
            "Render programmatic video to an mp4 through Remotion, HyperFrames, or bloodmotion installed on this machine (bridge: Forge carries no renderer). Workdir layout rule: a new render project lives under projects/ in the Forge workdir, never the workdir root or the user home, and the output stays inside the project. Detection: a declared package.json dependency wins; an HTML composition folder (index.html with data-composition-id) with no declared Node engine uses bloodmotion (native binary, no browser) when installed; Node engines resolve via the project's node_modules/.bin, then PATH, then npx when declared; bloodmotion resolves via PATH or ~/.local/bin; no engine available is a plain-words error with install guidance. Needs project (the composition project directory); composition is the Remotion composition id or the HyperFrames composition file (bloodmotion takes neither composition nor entry); entry is the Remotion entry point (optional, auto-detected); output defaults to out/video.mp4 in the project; engine forces remotion, hyperframes, or bloodmotion; timeout defaults to 900s, max 3600. Runs the project's own code, like shell.",
            vec![
                (
                    "project",
                    str_prop("The video project directory (default: current directory)."),
                ),
                (
                    "composition",
                    str_prop(
                        "Remotion composition id (required for Remotion), or HyperFrames composition file (optional).",
                    ),
                ),
                (
                    "entry",
                    str_prop("Remotion entry point file (optional, auto-detected)."),
                ),
                (
                    "output",
                    str_prop("Output mp4 path (optional; relative paths resolve in the project)."),
                ),
                (
                    "engine",
                    str_prop("remotion, hyperframes, or bloodmotion (optional; auto-detected)."),
                ),
                (
                    "timeout",
                    int_prop("Seconds to wait for the render (default 900, max 3600)."),
                ),
            ],
            vec!["project"],
        ),
        tool(
            "blender",
            "Drive Blender installed on this machine (bridge: Forge carries no 3D engine, never downloads Blender). Op status reports the binary (FORGE_BLENDER_DIR, PATH, usual locations) and whether the community MCP-for-Blender addon socket answers (default 127.0.0.1:9876, no auth, localhost only). Op run executes Python headless: blender -b [blend] --python script or --python-expr code. Op socket calls the live session through the addon: command get_scene_info (default), execute_code (needs code), or ping; host/port override the socket. Missing Blender or addon is a plain-words error with install guidance. Runs arbitrary Python in Blender, like shell; save work first.",
            vec![
                ("op", str_prop("status (default), run, or socket.")),
                ("script", str_prop("Python script file for op run.")),
                (
                    "code",
                    str_prop(
                        "Python code: --python-expr for op run, execute_code body for op socket.",
                    ),
                ),
                (
                    "blend",
                    str_prop("Optional .blend file to open for op run."),
                ),
                (
                    "command",
                    str_prop(
                        "Addon command for op socket: get_scene_info (default), execute_code, ping.",
                    ),
                ),
                ("host", str_prop("Addon socket host (default 127.0.0.1).")),
                ("port", int_prop("Addon socket port (default 9876).")),
                (
                    "timeout",
                    int_prop("Seconds to wait (default 300, max 3600)."),
                ),
            ],
            vec!["op"],
        ),
        tool(
            "mobbin",
            "Mobbin design-reference access state and setup. Mobbin's official MCP server is hosted at https://api.mobbin.com/mcp (Streamable HTTP, OAuth sign-in in the browser on first use, no API key, included in Mobbin Pro/Team/Enterprise, not free): search_screens, search_flows, search_sections, and collections over shipped product screens. Forge does not proxy it or hold your token; your harness connects directly. Op status probes the endpoint; op config returns the exact client config to paste. Read-only.",
            vec![("op", str_prop("status (default) or config."))],
            vec!["op"],
        ),
        tool(
            "colab",
            "Google Colab GPU offload state and setup. The official googlecolab/colab-mcp server bridges a local agent to a Colab session in the browser (uvx over stdio, Google sign-in, client must support notifications/tools/list_changed); there is no official Colab CLI. Forge does not proxy it or hold Google credentials. Op status reports uvx readiness; op config returns the exact client config plus honest free-tier limits (typically T4 when available, never guaranteed, 12h max session, idle reclaim, no background execution, mining/torrents/multi-account prohibited). Use to offload heavy renders (Blender Cycles, video) when the local GPU is absent or weak. Read-only.",
            vec![("op", str_prop("status (default) or config."))],
            vec!["op"],
        ),
        tool(
            "notchfolk-call",
            "Call one tool on the Notchfolk MCP server and return its result, the same generic shape as artcraft-call/computer-call. Same machine needs no configuration: defaults to Notchfolk's loopback endpoint http://127.0.0.1:8765/mcp (NOTCHFOLK_MCP_PORT honored) with no token, since Notchfolk allows keyless loopback reads and gates keyless writes by its own NOTCHFOLK_MCP_WRITE_TOOLS. NOTCHFOLK_MCP_URL/NOTCHFOLK_MCP_TOKEN optionally override the endpoint and add a bearer token for a remote or token-protected peer. tool is the exact existing Notchfolk MCP tool name (e.g. list_tasks, add_task) and arguments is that tool's existing argument object. Any Notchfolk tool forwards; the downstream server is the authority. An absent peer returns a plain unreachable error and other tools are unaffected. Conservatively destructive and open-world because the forwarded tool may write. Refuses forge_call/forge_* so a call cannot loop back into Forge.",
            vec![
                (
                    "tool",
                    str_prop(
                        "The exact existing Notchfolk MCP tool name (e.g. list_tasks, add_task).",
                    ),
                ),
                (
                    "arguments",
                    obj_prop("The Notchfolk tool's arguments object (optional, default {})."),
                ),
            ],
            vec!["tool"],
        ),
        tool(
            "notify",
            "Show a desktop notification on the operator's screen (notify-send on Linux, osascript on macOS, PowerShell toast on Windows). Needs title; body optional. Only works when the server runs on the machine with the screen.",
            vec![
                ("title", str_prop("The notification title.")),
                ("body", str_prop("The notification body (optional).")),
            ],
            vec!["title"],
        ),
        tool(
            "clipboard",
            "Read or write the operator's clipboard text (wl-copy/xclip/xsel on Linux, pbcopy/pbpaste on macOS, PowerShell on Windows). Op read returns the text; op write needs text. Only works when the server runs on the machine with the screen.",
            vec![
                ("op", str_prop("read or write.")),
                (
                    "text",
                    str_prop("The text to put on the clipboard (for write)."),
                ),
            ],
            vec!["op"],
        ),
        tool(
            "desktop-screenshot",
            "Screenshot the operator's whole desktop screen as a PNG image (grim/scrot/import/gnome-screenshot on Linux, screencapture on macOS, PowerShell on Windows), saved under the workdir images/ folder and returned as image content. Optional output path. Only works when the server runs on the machine with the screen. Read-only.",
            vec![(
                "output",
                str_prop("Where to save the PNG (optional; default workdir images/)."),
            )],
            vec![],
        ),
        tool(
            "packages",
            "System and language package updates for the machine the server runs on. Op outdated lists pending updates per detected manager (pacman/yay/paru, apt, dnf, brew, winget, flatpak, snap, fwupd, npm global). Op update applies them: user-level managers (yay, paru, flatpak, npm, brew, winget) run directly; system managers (pacman, apt, dnf, snap, fwupd) run through sudo: with a stored sudo password (forge-anything config set sudo-password) it is served through a SUDO_ASKPASS helper via sudo -A and never returned; otherwise passwordless sudo when available, else the exact command is reported for the operator. The operator's own update-* scripts in ~/.local/bin and ~/bin are listed by outdated and run by update. Optional manager argument limits the work to one manager, to scripts, or to one script by name.",
            vec![
                ("op", str_prop("outdated or update.")),
                (
                    "manager",
                    str_prop(
                        "Optional: pacman, yay, paru, apt, dnf, brew, winget, flatpak, snap, fwupd, npm, scripts, or one update-* script name.",
                    ),
                ),
            ],
            vec!["op"],
        ),
        tool(
            "skill-create",
            "Create a new skill: writes .agents/skills/<name>/SKILL.md in the project scope (or the Forge workdir when no project scope exists) with validated frontmatter. Needs name (lowercase slug: letters, digits, hyphens), description, and body (the workflow text). Refuses to overwrite an existing skill; use skill-patch to change one.",
            vec![
                ("name", str_prop("Skill slug, e.g. deploy-checklist.")),
                (
                    "description",
                    str_prop("One line: what the skill does and when to use it."),
                ),
                ("body", str_prop("The workflow text after the frontmatter.")),
            ],
            vec!["name", "description", "body"],
        ),
        tool(
            "skill-patch",
            "Patch an existing skill's SKILL.md by exact-text replacement: old must match exactly once, same safety as edit. The frontmatter must still carry a name and description after the patch, or nothing is written. Searches the skill layers in priority order and patches the copy that wins.",
            vec![
                ("name", str_prop("Skill slug.")),
                ("old", str_prop("Exact text to replace (must match once).")),
                ("new", str_prop("Replacement text.")),
            ],
            vec!["name", "old", "new"],
        ),
        tool(
            "schedule",
            "Local scheduled jobs, stored in the Forge workdir (schedules.json) and run by a background thread while this server process runs; results append to logs/schedules.log in the workdir. Op create needs name plus cron (5 fields, matched in UTC) or interval_minutes, and command (shell) or checklist (path to a HEARTBEAT.md-style file whose unchecked items are logged). Op list shows jobs. Op remove needs name. Creating a job that runs shell follows the shell policy at run time: denied or ask-gated shell means the run is skipped and logged.",
            vec![
                ("op", str_prop("create, list, or remove.")),
                ("name", str_prop("Job name (unique).")),
                (
                    "cron",
                    str_prop("5-field cron expression, matched in UTC, e.g. '0 7 * * *'."),
                ),
                (
                    "interval_minutes",
                    int_prop("Run every N minutes instead of cron."),
                ),
                ("command", str_prop("Shell command to run.")),
                (
                    "checklist",
                    str_prop("Path to a checklist file to log unchecked items from."),
                ),
            ],
            vec!["op"],
        ),
    ])
}

fn applescript_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn powershell_str(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Run the first command that exists and succeeds; return its stdout.
/// Screenshot through the xdg desktop portal (the only path
/// GNOME 51 still allows). Runs a small Gio script with python3,
/// which GNOME desktops ship; the portal may show the operator a
/// permission dialog, and the captured file is copied to `output`.
#[cfg(target_os = "linux")]
fn portal_screenshot(output: &str) -> Result<(), String> {
    const SCRIPT: &str = r#"
import gi, shutil, sys
gi.require_version('Gio', '2.0')
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
loop = GLib.MainLoop()
result = {}
def on_response(conn, sender, path, iface, signal, params):
    code, results = params.unpack()
    result['code'] = code
    result['uri'] = results.get('uri', '')
    loop.quit()
bus.signal_subscribe('org.freedesktop.portal.Desktop',
    'org.freedesktop.portal.Request', 'Response', None, None,
    Gio.DBusSignalFlags.NONE, on_response)
opts = {'handle_token': GLib.Variant('s', 'forge_shot'),
        'interactive': GLib.Variant('b', True)}
bus.call_sync('org.freedesktop.portal.Desktop',
    '/org/freedesktop/portal/desktop',
    'org.freedesktop.portal.Screenshot', 'Screenshot',
    GLib.Variant('(sa{sv})', ('', opts)), GLib.VariantType('(o)'),
    Gio.DBusCallFlags.NONE, -1, None)
GLib.timeout_add_seconds(25, loop.quit)
loop.run()
if result.get('code') != 0 or not result.get('uri'):
    sys.exit('portal screenshot denied or timed out')
src = GLib.filename_from_uri(result['uri'])[0]
shutil.copyfile(src, sys.argv[1])
"#;
    let output_run = std::process::Command::new("python3")
        .args(["-c", SCRIPT, output])
        .output()
        .map_err(|e| format!("python3: {e}"))?;
    if output_run.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output_run.stderr)
            .trim()
            .to_string())
    }
}

fn program_exists(program: &str) -> bool {
    // PATH lookup only: running --version can hang, and some
    // managers (winget) do not answer it cleanly.
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    let names: Vec<String> = if cfg!(target_os = "windows") {
        vec![
            format!("{program}.exe"),
            format!("{program}.cmd"),
            format!("{program}.bat"),
            program.to_string(),
        ]
    } else {
        vec![program.to_string()]
    };
    std::env::split_paths(&path_var).any(|dir| names.iter().any(|name| dir.join(name).is_file()))
}

/// Whether a path is a regular file the operator can execute.
fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Whether this machine has a screen a window can open on:
/// a non-empty DISPLAY/WAYLAND_DISPLAY on Linux, a desktop
/// session on macOS and Windows. SSH sessions count as
/// no screen.
fn has_display() -> bool {
    if std::env::var_os("SSH_CONNECTION").is_some() {
        return false;
    }
    let set = |name: &str| {
        std::env::var(name)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    };
    if set("DISPLAY") || set("WAYLAND_DISPLAY") {
        return true;
    }
    // macOS: a launchd daemon has no window server; a GUI session
    // carries __CFBundleIdentifier or a login session name.
    #[cfg(target_os = "macos")]
    {
        return set("__CFBundleIdentifier") || set("TERM_SESSION_ID");
    }
    // Windows: services run in the Services session, desktops in
    // Console or RDP sessions.
    #[cfg(target_os = "windows")]
    {
        return std::env::var("SESSIONNAME")
            .map(|v| !v.eq_ignore_ascii_case("Services"))
            .unwrap_or(false);
    }
    #[allow(unreachable_code)]
    false
}

/// The persistent browser profile under the Forge workdir, so a
/// login done once in the visible window survives later sessions.
/// Owner-only on Unix: it holds credentials.
fn browser_profile_dir(kind: &str) -> Result<PathBuf, String> {
    let base = match std::env::var_os("FORGE_BROWSER_PROFILE") {
        Some(dir) => PathBuf::from(dir),
        None => crate::service::workdir()?.join("browser-profile"),
    };
    let dir = base.join(kind);
    fs::create_dir_all(&dir)
        .map_err(|e| format!("browser-open: cannot create the browser profile: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    Ok(dir)
}

/// Executable `update-*` scripts the operator keeps in
/// `~/.local/bin` and `~/bin`, sorted by name.
fn update_scripts() -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    if let Ok(home) = crate::platform::home_dir() {
        for dir in [home.join(".local/bin"), home.join("bin")] {
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let backup = [".bak", ".old", ".orig", "~"]
                        .iter()
                        .any(|suffix| name.ends_with(suffix));
                    if name.starts_with("update-")
                        && name != "update-all"
                        && !backup
                        && is_executable_file(&entry.path())
                    {
                        found.push((name, entry.path()));
                    }
                }
            }
        }
    }
    found.sort();
    found.dedup_by(|a, b| a.0 == b.0);
    found
}

/// One post-write diagnostics command: what to run, where, and how
/// long it may take. Detected from marker files near the written
/// file; only source files of that toolchain trigger it, so editing
/// a README in a Rust repo does not run cargo.
struct Diagnostic {
    label: &'static str,
    program: PathBuf,
    args: Vec<String>,
    dir: PathBuf,
    timeout_secs: u64,
}

/// Find the diagnostics command for a written file, or None when no
/// toolchain marker sits near it or the checker is not installed.
/// Walks up from the file's directory (bounded); the nearest marker
/// for the file's language wins. Multiplatform: program lookup goes
/// through `find_on_path` (Windows .exe/.cmd/.bat included), and the
/// TypeScript checker prefers the project's own node_modules/.bin.
fn detect_diagnostics(file: &Path) -> Option<Diagnostic> {
    let ext = file.extension()?.to_str()?.to_ascii_lowercase();
    let (marker, label, program_name, args, timeout_secs): (
        &str,
        &'static str,
        &str,
        Vec<String>,
        u64,
    ) = match ext.as_str() {
        "rs" => (
            "Cargo.toml",
            "cargo check",
            "cargo",
            vec![
                "check".into(),
                "--quiet".into(),
                "--message-format".into(),
                "short".into(),
            ],
            60,
        ),
        "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => (
            "tsconfig.json",
            "tsc --noEmit",
            "tsc",
            vec!["--noEmit".into()],
            60,
        ),
        "go" => (
            "go.mod",
            "go vet",
            "go",
            vec!["vet".into(), "./...".into()],
            60,
        ),
        "py" => (
            "pyproject.toml",
            "ruff check",
            "ruff",
            vec!["check".into(), file.display().to_string()],
            30,
        ),
        _ => return None,
    };
    let mut dir = file.parent()?;
    for _ in 0..12 {
        if dir.join(marker).is_file() {
            let program = if program_name == "tsc" {
                let local = dir
                    .join("node_modules")
                    .join(".bin")
                    .join(if cfg!(windows) { "tsc.cmd" } else { "tsc" });
                if local.is_file() {
                    Some(local)
                } else {
                    crate::platform::find_on_path(program_name)
                }
            } else {
                crate::platform::find_on_path(program_name)
            }?;
            return Some(Diagnostic {
                label,
                program,
                args,
                dir: dir.to_path_buf(),
                timeout_secs,
            });
        }
        dir = dir.parent()?;
    }
    None
}

/// Short diagnostics text for a checker run: clean, or the first
/// error lines (capped), so the model sees the breakage in the same
/// round trip instead of discovering it turns later.
fn format_diagnostics(label: &str, success: bool, output: &str) -> String {
    if success {
        return format!("\ndiagnostics ({label}): 0 errors");
    }
    if output.contains("timed out after") {
        return format!("\ndiagnostics ({label}): {output} (the write itself succeeded)");
    }
    let lines: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
    let error_lines: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| {
            let lower = l.to_ascii_lowercase();
            // Ruff ends with a "Found N errors." summary; keeping it
            // would hide the violation lines above it.
            lower.contains("error") && !lower.starts_with("found ")
        })
        .collect();
    let shown: &[&str] = if error_lines.is_empty() {
        &lines
    } else {
        &error_lines
    };
    let mut text = format!("\ndiagnostics ({label}): errors found");
    for line in shown.iter().take(10) {
        let line: String = line.chars().take(300).collect();
        text.push_str(&format!("\n{line}"));
    }
    if shown.len() > 10 {
        text.push_str(&format!("\n... ({} more lines)", shown.len() - 10));
    }
    text
}

/// Run post-write diagnostics for the files a write/edit/patch just
/// touched and return the text to append (empty when disabled, no
/// toolchain is detected, or the checker is missing). One run per
/// project, at most three projects. Diagnostics never fail the
/// write: every failure here becomes summary text or silence.
fn diagnostics_summary(files: &[PathBuf], enabled: bool) -> String {
    if !enabled {
        return String::new();
    }
    // Collect one run per project; ruff is per-file, so its files
    // batch into a single run instead of linting only the first.
    let mut runs: Vec<Diagnostic> = Vec::new();
    for file in files {
        let Some(diag) = detect_diagnostics(file) else {
            continue;
        };
        if let Some(existing) = runs
            .iter_mut()
            .find(|r| r.label == diag.label && r.dir == diag.dir)
        {
            if diag.label == "ruff check" {
                existing.args.extend(diag.args.into_iter().skip(1));
            }
            continue;
        }
        if runs.len() >= 3 {
            break;
        }
        runs.push(diag);
    }
    // One overall budget across projects: the serve loop is
    // single-threaded, so three 60s checkers must not stack into a
    // three-minute tool call the client times out on.
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut out = String::new();
    for diag in runs {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining < Duration::from_secs(2) {
            out.push_str(&format!(
                "\ndiagnostics ({}): skipped, time budget spent (the write itself succeeded)",
                diag.label
            ));
            continue;
        }
        let timeout = diag.timeout_secs.min(remaining.as_secs().max(1));
        let mut argv: Vec<String> = vec![diag.program.display().to_string()];
        argv.extend(diag.args.iter().cloned());
        let argv_refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        let (success, output) = run_capture_in(&argv_refs, Some(&diag.dir), timeout);
        out.push_str(&format_diagnostics(diag.label, success, &output));
    }
    out
}

/// Run a command capturing combined output, capped at `secs`.
/// Returns (success, output). Package checks exit nonzero for
/// ordinary states (dnf check-update exits 100 when updates
/// exist), so callers read the output either way.
fn run_capture(argv: &[&str], secs: u64) -> (bool, String) {
    run_capture_in(argv, None, secs)
}

/// Like `run_capture`, but serves the stored sudo password to
/// `sudo -A` through the SUDO_ASKPASS helper at `script`, scrubbing
/// the password out of the captured output. The helper is invoked
/// for every password prompt, so a fingerprint-first PAM stack
/// (pam_fprintd, which consumes the line `sudo -S` buffers) still
/// leaves a password for pam_unix.
fn run_capture_askpass(argv: &[&str], secs: u64, password: &str, script: &Path) -> (bool, String) {
    let mut command = std::process::Command::new(argv[0]);
    command.args(&argv[1..]);
    command.env("SUDO_ASKPASS", script);
    run_capture_command(command, argv[0], secs, None, password)
}

/// Like `run_capture`, but writes `stdin_text` to the child's stdin
/// and scrubs it back out of the captured output. Fallback for
/// when the askpass helper cannot be created: the password line
/// is repeated, so a PAM module that consumes a line before
/// pam_unix (pam_fprintd) still leaves one to authenticate with.
/// Never in argv, and never echoed into a tool result or log even
/// if the command prints its own input.
fn run_capture_stdin(argv: &[&str], secs: u64, password: &str) -> (bool, String) {
    let mut command = std::process::Command::new(argv[0]);
    command.args(&argv[1..]);
    // Repeated lines: pam_fprintd can consume one (or more)
    // before pam_unix prompts, and sudo retries the PAM stack.
    let fed = format!("{password}\n").repeat(4);
    run_capture_command(command, argv[0], secs, Some(&fed), password)
}

/// Shared capture: optional stdin text, timeout kill of the whole
/// process group, and the secret scrubbed out of the output.
/// Plain replacement over-scrubs (a password that is also a
/// common substring masks innocent output); that direction is
/// safe, under-scrubbing would not be.
fn run_capture_command(
    mut command: std::process::Command,
    program: &str,
    secs: u64,
    stdin_text: Option<&str>,
    secret: &str,
) -> (bool, String) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = match command
        .stdin(if stdin_text.is_some() {
            std::process::Stdio::piped()
        } else {
            std::process::Stdio::null()
        })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return (false, format!("{program}: {e}")),
    };
    if let (Some(text), Some(mut stdin)) = (stdin_text, child.stdin.take()) {
        use std::io::Write;
        let _ = stdin.write_all(text.as_bytes());
    }
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    let scrub = |text: String| -> String {
        if secret.is_empty() {
            text
        } else {
            text.replace(secret, "****")
        }
    };
    match rx.recv_timeout(std::time::Duration::from_secs(secs)) {
        Ok(Ok(output)) => {
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            let err = String::from_utf8_lossy(&output.stderr);
            if !err.trim().is_empty() {
                text.push_str(&err);
            }
            (output.status.success(), scrub(text))
        }
        Ok(Err(e)) => (false, format!("{program}: {e}")),
        Err(_) => {
            #[cfg(unix)]
            {
                let _ = std::process::Command::new("kill")
                    .args(["-9", &format!("-{pid}")])
                    .status();
            }
            #[cfg(windows)]
            {
                let _ = std::process::Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .status();
            }
            let _ = rx.recv_timeout(std::time::Duration::from_secs(5));
            (false, format!("{program}: timed out after {secs}s"))
        }
    }
}

/// A temporary SUDO_ASKPASS helper: a 0700 script in a 0700 temp
/// directory that execs this binary's internal `askpass` command,
/// which prints the stored sudo password. The password itself is
/// never written to disk here — the script only names the binary.
/// Not removed on drop: a backgrounded sudo (`sudo pacman ... &`)
/// outlives the shell call that spawned it, and sudo only invokes
/// the helper when it authenticates — after the call returned.
/// Deleting on drop left it pointing at a missing script
/// ("unable to run .../askpass.sh: No such file or directory").
/// Instead drop schedules deletion after a grace period long
/// enough for the background job to authenticate; the script
/// holds no password, so the grace window leaks nothing.
struct SudoAskpass {
    dir: PathBuf,
    script: PathBuf,
    lifetime: std::time::Duration,
}

impl Drop for SudoAskpass {
    fn drop(&mut self) {
        // One shared cleanup thread for every helper, not a
        // thread per drop.
        static CLEANUP: std::sync::OnceLock<
            std::sync::mpsc::Sender<(PathBuf, std::time::Instant)>,
        > = std::sync::OnceLock::new();
        let tx = CLEANUP.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<(PathBuf, std::time::Instant)>();
            std::thread::spawn(move || {
                let mut pending: Vec<(PathBuf, std::time::Instant)> = Vec::new();
                loop {
                    let wait = pending
                        .iter()
                        .map(|(_, at)| at.saturating_duration_since(std::time::Instant::now()))
                        .min()
                        .unwrap_or(std::time::Duration::from_secs(3600));
                    if let Ok(item) = rx.recv_timeout(wait) {
                        pending.push(item);
                    }
                    let now = std::time::Instant::now();
                    // Retry a failed removal next pass instead of
                    // leaking the dir.
                    let mut retry = Vec::new();
                    pending.retain(|(dir, at)| {
                        if *at <= now {
                            if fs::remove_dir_all(dir).is_err() && dir.exists() {
                                retry.push((dir.clone(), now + std::time::Duration::from_secs(30)));
                            }
                            false
                        } else {
                            true
                        }
                    });
                    pending.extend(retry);
                }
            });
            tx
        });
        let _ = tx.send((self.dir.clone(), std::time::Instant::now() + self.lifetime));
    }
}

fn sudo_askpass() -> Option<SudoAskpass> {
    sudo_askpass_with_lifetime(std::time::Duration::from_secs(180))
}

fn sudo_askpass_with_lifetime(lifetime: std::time::Duration) -> Option<SudoAskpass> {
    #[cfg(not(unix))]
    {
        None
    }
    #[cfg(unix)]
    {
        let exe = std::env::current_exe().ok()?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "forge-askpass-{}-{nanos}-{seq}",
            std::process::id()
        ));
        // 0700 from creation, not tightened afterwards: no window
        // where another local user can reach the helper.
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        fs::DirBuilder::new().mode(0o700).create(&dir).ok()?;
        let helper = SudoAskpass {
            script: dir.join("askpass.sh"),
            dir,
            lifetime,
        };
        let quoted = exe.to_string_lossy().replace('\'', "'\\''");
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o700)
            .open(&helper.script)
            .ok()?;
        use std::io::Write;
        file.write_all(format!("#!/bin/sh\nexec '{quoted}' askpass\n").as_bytes())
            .ok()?;
        Some(helper)
    }
}

/// Rewrite a literal `sudo` at a command position (start of the
/// command, or right after `&&`, `||`, `;`, `|`, `(`) to
/// `sudo -A`, so sudo asks the SUDO_ASKPASS helper for the stored
/// password. Askpass, not `sudo -S` stdin: a PAM stack that runs
/// pam_fprintd before pam_unix consumes the one line `-S` buffers
/// and then times out on the fingerprint prompt, leaving
/// "no password was provided"; sudo invokes the askpass helper
/// for every password prompt, so the password is still there when
/// pam_unix asks. A `sudo` that already carries `-A`, `-S`, or
/// `-n`, or one inside a quoted string or mid-argument
/// (`echo sudo`), is left alone. Returns the rewritten command
/// and whether any sudo was fed.
fn rewrite_sudo(command: &str) -> (String, bool) {
    rewrite_sudo_as(command, "sudo -A")
}

fn rewrite_sudo_as(command: &str, replacement: &str) -> (String, bool) {
    let chars: Vec<char> = command.chars().collect();
    let mut out = String::with_capacity(command.len() + 16);
    let mut fed = false;
    let mut i = 0;
    let mut quote: Option<char> = None;
    // True when the next word starts a command.
    let mut at_command = true;
    while i < chars.len() {
        let b = chars[i];
        if let Some(q) = quote {
            out.push(b);
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            '\'' | '"' => {
                quote = Some(b);
                at_command = false;
                out.push(b);
                i += 1;
            }
            ';' | '|' | '(' | '{' | '}' | '\n' | '&' => {
                // `&&`, `||`, `;`, `|`, `(` and a newline all put
                // the next word at a command position.
                at_command = true;
                out.push(b);
                i += 1;
            }
            ')' => {
                // A closing paren ends a word but starts no command.
                // It must be consumed here: the word scan below stops
                // at `)`, so falling through to it with `i` unmoved
                // loops forever allocating an empty word, pinning a
                // core on any command containing `$(...)` or `(...)`.
                at_command = false;
                out.push(b);
                i += 1;
            }
            ' ' | '\t' => {
                out.push(b);
                i += 1;
            }
            _ => {
                let start = i;
                while i < chars.len()
                    && !matches!(
                        chars[i],
                        ' ' | '\t' | ';' | '|' | '&' | '(' | ')' | '{' | '}' | '\n'
                    )
                {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                if at_command && word == "sudo" {
                    // Peek at the next word: leave -S/-n alone.
                    // Scan it in place; collecting the whole rest of
                    // the command here is quadratic on long commands.
                    let next: String = chars[i..]
                        .iter()
                        .skip_while(|c| c.is_whitespace())
                        .take_while(|c| !c.is_whitespace())
                        .collect();
                    if next == "-A" || next == "-S" || next == "-n" || next.starts_with("-S") {
                        out.push_str(&word);
                    } else {
                        out.push_str(replacement);
                        fed = true;
                    }
                } else {
                    out.push_str(&word);
                }
                at_command = false;
            }
        }
    }
    (out, fed)
}

fn run_capture_in(argv: &[&str], dir: Option<&Path>, secs: u64) -> (bool, String) {
    let mut command = std::process::Command::new(argv[0]);
    command.args(&argv[1..]);
    // Own process group on Unix, so a timeout kills the whole tree
    // (cargo/go spawn children that inherit the pipes and would
    // otherwise outlive the timeout and block the waiter thread).
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();
    let child = match child {
        Ok(c) => c,
        Err(e) => return (false, format!("{}: {e}", argv[0])),
    };
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(std::time::Duration::from_secs(secs)) {
        Ok(Ok(output)) => {
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            let err = String::from_utf8_lossy(&output.stderr);
            if !err.trim().is_empty() {
                text.push_str(&err);
            }
            (output.status.success(), text)
        }
        Ok(Err(e)) => (false, format!("{}: {e}", argv[0])),
        Err(_) => {
            #[cfg(unix)]
            {
                // Negative pid: the whole process group.
                let _ = std::process::Command::new("kill")
                    .args(["-9", &format!("-{pid}")])
                    .status();
            }
            #[cfg(windows)]
            {
                let _ = std::process::Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .status();
            }
            // Reap the waiter thread so a timeout does not leak it.
            let _ = rx.recv_timeout(std::time::Duration::from_secs(5));
            (false, format!("{}: timed out after {secs}s", argv[0]))
        }
    }
}

fn tail_lines(text: &str, max: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= max {
        text.trim().to_string()
    } else {
        format!(
            "... ({} more lines)\n{}",
            lines.len() - max,
            lines[lines.len() - max..].join("\n")
        )
    }
}

fn run_first(attempts: &[(&str, Vec<String>)]) -> Result<String, String> {
    run_first_stdin(attempts, None)
}

/// Clipboard writers (wl-copy, xclip, xsel) stay running to serve
/// the selection; still running after a grace second means the
/// clipboard is set, so leave the helper detached instead of
/// waiting for an exit that only comes when something else copies.
fn run_first_detached(
    attempts: &[(&str, Vec<String>)],
    stdin: Option<&str>,
) -> Result<String, String> {
    let mut errors = Vec::new();
    for (program, args) in attempts {
        let mut command = std::process::Command::new(program);
        command
            .args(args)
            .stdin(if stdin.is_some() {
                std::process::Stdio::piped()
            } else {
                std::process::Stdio::null()
            })
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        match command.spawn() {
            Ok(mut child) => {
                if let Some(text) = stdin {
                    use std::io::Write;
                    if let Some(mut pipe) = child.stdin.take() {
                        let _ = pipe.write_all(text.as_bytes());
                    }
                }
                // Poll through the grace second so a helper that
                // already exited does not pay the full sleep.
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
                let mut waited = child.try_wait();
                while matches!(waited, Ok(None)) && std::time::Instant::now() < deadline {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    waited = child.try_wait();
                }
                match waited {
                    // Only Linux helpers are selection servers.
                    // pbcopy and PowerShell Set-Clipboard exit when
                    // done, so still running there means wait for
                    // the real exit instead of claiming success.
                    Ok(None) if cfg!(target_os = "linux") => return Ok(String::new()),
                    Ok(None) => {
                        // Bounded wait for the real exit, same 10s
                        // cap as the other desktop helpers, keeping
                        // stderr for the error message.
                        let pid = child.id();
                        let deadline =
                            std::time::Instant::now() + std::time::Duration::from_secs(10);
                        let mut waited = child.try_wait();
                        while matches!(waited, Ok(None)) && std::time::Instant::now() < deadline {
                            std::thread::sleep(std::time::Duration::from_millis(50));
                            waited = child.try_wait();
                        }
                        match waited {
                            Ok(Some(status)) if status.success() => return Ok(String::new()),
                            Ok(Some(_)) => {
                                let mut err = String::new();
                                if let Some(mut pipe) = child.stderr.take() {
                                    use std::io::Read;
                                    let _ = pipe.read_to_string(&mut err);
                                }
                                errors.push(format!("{program}: {}", err.trim()));
                            }
                            Ok(None) => {
                                #[cfg(unix)]
                                {
                                    let _ = std::process::Command::new("kill")
                                        .args(["-9", &pid.to_string()])
                                        .status();
                                }
                                #[cfg(windows)]
                                {
                                    let _ = std::process::Command::new("taskkill")
                                        .args(["/PID", &pid.to_string(), "/F"])
                                        .status();
                                }
                                errors.push(format!("{program}: timed out after 10s"));
                            }
                            Err(e) => errors.push(format!("{program}: {e}")),
                        }
                    }
                    Ok(Some(status)) if status.success() => return Ok(String::new()),
                    Ok(Some(_)) => {
                        let mut err = String::new();
                        if let Some(mut pipe) = child.stderr.take() {
                            use std::io::Read;
                            let _ = pipe.read_to_string(&mut err);
                        }
                        errors.push(format!("{program}: {}", err.trim()));
                    }
                    Err(e) => errors.push(format!("{program}: {e}")),
                }
            }
            Err(e) => errors.push(format!("{program}: {e}")),
        }
    }
    Err(format!(
        "no working desktop command on this machine ({})",
        errors.join("; ")
    ))
}

fn run_first_stdin(
    attempts: &[(&str, Vec<String>)],
    stdin: Option<&str>,
) -> Result<String, String> {
    let mut errors = Vec::new();
    for (program, args) in attempts {
        let mut command = std::process::Command::new(program);
        command
            .args(args)
            .stdin(if stdin.is_some() {
                std::process::Stdio::piped()
            } else {
                std::process::Stdio::null()
            })
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        match command.spawn() {
            Ok(mut child) => {
                if let Some(text) = stdin {
                    use std::io::Write;
                    if let Some(mut pipe) = child.stdin.take() {
                        let _ = pipe.write_all(text.as_bytes());
                    }
                }
                // Desktop helpers can hang forever (wl-paste on an
                // empty clipboard waits for an offer). Cap each
                // attempt at 10 seconds and kill the child.
                let pid = child.id();
                let (tx, rx) = std::sync::mpsc::channel();
                let waiter = std::thread::spawn(move || {
                    let _ = tx.send(child.wait_with_output());
                });
                let outcome = match rx.recv_timeout(std::time::Duration::from_secs(10)) {
                    Ok(result) => result,
                    Err(_) => {
                        #[cfg(unix)]
                        {
                            let _ = std::process::Command::new("kill")
                                .args(["-9", &pid.to_string()])
                                .status();
                        }
                        #[cfg(windows)]
                        {
                            let _ = std::process::Command::new("taskkill")
                                .args(["/PID", &pid.to_string(), "/F"])
                                .status();
                        }
                        errors.push(format!("{program}: timed out after 10s"));
                        continue;
                    }
                };
                let _ = waiter.join();
                match outcome {
                    Ok(output) if output.status.success() => {
                        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
                    }
                    Ok(output) => errors.push(format!(
                        "{program}: {}",
                        String::from_utf8_lossy(&output.stderr).trim()
                    )),
                    Err(e) => errors.push(format!("{program}: {e}")),
                }
            }
            Err(e) => errors.push(format!("{program}: {e}")),
        }
    }
    Err(format!(
        "no working desktop command on this machine ({})",
        errors.join("; ")
    ))
}

fn result_response(id: &Json, result: Json) -> Json {
    json::obj(vec![
        ("jsonrpc", Json::Str("2.0".to_string())),
        ("id", id.clone()),
        ("result", result),
    ])
}

fn error_response(id: &Json, code: i64, message: &str) -> Json {
    json::obj(vec![
        ("jsonrpc", Json::Str("2.0".to_string())),
        ("id", id.clone()),
        (
            "error",
            json::obj(vec![
                ("code", Json::Num(code as f64)),
                ("message", Json::Str(message.to_string())),
            ]),
        ),
    ])
}

/// The request id, preserved verbatim (`null` when absent).
fn id_of(request: &Json) -> Json {
    request.get("id").cloned().unwrap_or(Json::Null)
}

/// One string argument from a `tools/call` arguments object.
fn arg_str(args: &Json, key: &str) -> Option<String> {
    args.get(key).and_then(Json::as_str).map(str::to_string)
}

/// One boolean argument.
fn arg_bool(args: &Json, key: &str) -> Option<bool> {
    args.get(key).and_then(Json::as_bool)
}

/// One integer argument (a JSON number, truncated toward zero).
fn arg_i64(args: &Json, key: &str) -> Option<i64> {
    match args.get(key) {
        Some(Json::Num(n)) if n.is_finite() => Some(*n as i64),
        _ => None,
    }
}

/// One array argument, as a slice of values.
fn arg_arr<'a>(args: &'a Json, key: &str) -> Option<&'a [Json]> {
    match args.get(key) {
        Some(Json::Arr(items)) => Some(items),
        _ => None,
    }
}

/// Validate a skill/command name: a bare name, never a path, so a
/// tool call cannot escape the source directory. A trailing `.md` is
/// accepted for commands.
/// A skill slug: lowercase letters, digits, and hyphens, starting
/// with a letter or digit and not ending with a hyphen. Matches the
/// existing skill directory names.
fn validate_skill_slug(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "invalid skill name '{name}': expected a lowercase slug (letters, digits, hyphens)"
        ))
    }
}

/// One scheduled job, as stored in `schedules.json`.
#[derive(Debug, Clone, PartialEq)]
struct ScheduledJob {
    name: String,
    cron: Option<String>,
    interval_minutes: Option<i64>,
    command: Option<String>,
    checklist: Option<String>,
    last_run_epoch: Option<i64>,
}

fn load_schedules(store: &Path) -> Result<Vec<ScheduledJob>, String> {
    let text = match fs::read_to_string(store) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read '{}': {e}", store.display())),
    };
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let parsed =
        json::parse(&text).map_err(|e| format!("'{}' is not valid JSON: {e}", store.display()))?;
    let Json::Arr(items) = &parsed else {
        return Err(format!(
            "'{}' must hold a JSON array of jobs",
            store.display()
        ));
    };
    let mut jobs = Vec::new();
    for item in items {
        let name = item
            .get("name")
            .and_then(Json::as_str)
            .ok_or_else(|| format!("a job in '{}' has no name", store.display()))?
            .to_string();
        jobs.push(ScheduledJob {
            name,
            cron: item.get("cron").and_then(Json::as_str).map(str::to_string),
            interval_minutes: match item.get("interval_minutes") {
                Some(Json::Num(n)) => Some(*n as i64),
                _ => None,
            },
            command: item
                .get("command")
                .and_then(Json::as_str)
                .map(str::to_string),
            checklist: item
                .get("checklist")
                .and_then(Json::as_str)
                .map(str::to_string),
            last_run_epoch: match item.get("last_run_epoch") {
                Some(Json::Num(n)) => Some(*n as i64),
                _ => None,
            },
        });
    }
    Ok(jobs)
}

fn save_schedules(store: &Path, jobs: &[ScheduledJob]) -> Result<(), String> {
    if let Some(parent) = store.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
    }
    let items: Vec<Json> = jobs
        .iter()
        .map(|j| {
            let mut fields = vec![("name", Json::Str(j.name.clone()))];
            if let Some(c) = &j.cron {
                fields.push(("cron", Json::Str(c.clone())));
            }
            if let Some(m) = j.interval_minutes {
                fields.push(("interval_minutes", Json::Num(m as f64)));
            }
            if let Some(c) = &j.command {
                fields.push(("command", Json::Str(c.clone())));
            }
            if let Some(c) = &j.checklist {
                fields.push(("checklist", Json::Str(c.clone())));
            }
            if let Some(t) = j.last_run_epoch {
                fields.push(("last_run_epoch", Json::Num(t as f64)));
            }
            json::obj(fields)
        })
        .collect();
    fs::write(store, Json::Arr(items).to_string_compact())
        .map_err(|e| format!("cannot write '{}': {e}", store.display()))
}

/// One parsed 5-field cron expression (minute hour day month
/// weekday), each field the set of matching values.
#[derive(Debug, PartialEq)]
struct CronExpr {
    minute: Vec<u32>,
    hour: Vec<u32>,
    day: Vec<u32>,
    month: Vec<u32>,
    weekday: Vec<u32>,
}

fn parse_cron_field(field: &str, lo: u32, hi: u32, label: &str) -> Result<Vec<u32>, String> {
    let mut values = Vec::new();
    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => (
                r,
                s.parse::<u32>()
                    .map_err(|_| format!("cron {label} step '{s}' is not a number"))?,
            ),
            None => (part, 1),
        };
        if step == 0 {
            return Err(format!("cron {label} step must be at least 1"));
        }
        let (start, end) = if range == "*" {
            (lo, hi)
        } else if let Some((a, b)) = range.split_once('-') {
            (
                a.parse::<u32>()
                    .map_err(|_| format!("cron {label} value '{a}' is not a number"))?,
                b.parse::<u32>()
                    .map_err(|_| format!("cron {label} value '{b}' is not a number"))?,
            )
        } else {
            let v = range
                .parse::<u32>()
                .map_err(|_| format!("cron {label} value '{range}' is not a number"))?;
            (v, v)
        };
        if start < lo || end > hi || start > end {
            return Err(format!(
                "cron {label} range {start}-{end} is outside {lo}-{hi}"
            ));
        }
        let mut v = start;
        while v <= end {
            if !values.contains(&v) {
                values.push(v);
            }
            v += step;
        }
    }
    values.sort_unstable();
    Ok(values)
}

fn parse_cron(expr: &str) -> Result<CronExpr, String> {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return Err(format!(
            "cron expression needs 5 fields (minute hour day month weekday), got {}: '{expr}'",
            fields.len()
        ));
    }
    Ok(CronExpr {
        minute: parse_cron_field(fields[0], 0, 59, "minute")?,
        hour: parse_cron_field(fields[1], 0, 23, "hour")?,
        day: parse_cron_field(fields[2], 1, 31, "day")?,
        month: parse_cron_field(fields[3], 1, 12, "month")?,
        // Weekday 0 and 7 are both Sunday; normalize 7 to 0.
        weekday: parse_cron_field(fields[4], 0, 7, "weekday")?
            .into_iter()
            .map(|d| if d == 7 { 0 } else { d })
            .collect(),
    })
}

/// UTC calendar fields for an epoch second, computed without a date
/// library (civil-from-days algorithm). Returns
/// (minute, hour, day, month, weekday) with weekday 0 = Sunday.
fn utc_fields(epoch: i64) -> (u32, u32, u32, u32, u32) {
    let days = epoch.div_euclid(86_400);
    let secs = epoch.rem_euclid(86_400);
    let weekday = (days + 4).rem_euclid(7) as u32; // 1970-01-01 was Thursday.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let _year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (
        (secs / 60 % 60) as u32,
        (secs / 3600) as u32,
        day,
        month,
        weekday,
    )
}

/// Whether a job is due at `now` (epoch seconds). Interval jobs are
/// due when never run or when the interval has elapsed since the
/// last run. Cron jobs are due when the current UTC minute matches
/// and the job has not already run in that minute.
fn job_due(job: &ScheduledJob, now: i64) -> bool {
    if let Some(minutes) = job.interval_minutes {
        return match job.last_run_epoch {
            None => true,
            Some(last) => now - last >= minutes.saturating_mul(60),
        };
    }
    let Some(expr) = &job.cron else {
        return false;
    };
    let Ok(cron) = parse_cron(expr) else {
        return false;
    };
    if let Some(last) = job.last_run_epoch {
        if last / 60 == now / 60 {
            return false;
        }
    }
    let (minute, hour, day, month, weekday) = utc_fields(now);
    cron.minute.contains(&minute)
        && cron.hour.contains(&hour)
        && cron.day.contains(&day)
        && cron.month.contains(&month)
        && cron.weekday.contains(&weekday)
}

/// The unchecked checklist items (`- [ ] ...`) in a HEARTBEAT.md
/// style file, one per line.
fn unchecked_items(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let t = line.trim();
            t.strip_prefix("- [ ]")
                .or_else(|| t.strip_prefix("* [ ]"))
                .map(|rest| rest.trim().to_string())
        })
        .filter(|item| !item.is_empty())
        .collect()
}

/// Run one due job and return the log text. Shell jobs follow the
/// shell policy: anything but allow skips the run. Checklist jobs
/// log their unchecked items. Never panics; every failure is text.
fn run_scheduled_job(
    job: &ScheduledJob,
    policy: &crate::security::Policy,
    forge_home: &Path,
) -> String {
    if let Some(command) = &job.command {
        match policy.verdict("shell") {
            crate::security::Verdict::Allow => {}
            verdict => {
                let gate = match verdict {
                    crate::security::Verdict::Ask => "ask",
                    _ => "deny",
                };
                return format!("skipped: shell is {gate}-gated by policy");
            }
        }
        let spawned = crate::platform::shell_command(command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => return format!("cannot run shell: {e}"),
        };
        // Drain both pipes on threads while waiting, so output past
        // the pipe buffer cannot deadlock the job until the timeout.
        let out_thread = child.stdout.take().map(|mut pipe| {
            std::thread::spawn(move || {
                let mut buf = String::new();
                let _ = pipe.read_to_string(&mut buf);
                buf
            })
        });
        let err_thread = child.stderr.take().map(|mut pipe| {
            std::thread::spawn(move || {
                let mut buf = String::new();
                let _ = pipe.read_to_string(&mut buf);
                buf
            })
        });
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if start.elapsed().as_secs() >= 120 {
                        let _ = child.kill();
                        let _ = child.wait();
                        return "timed out after 120s".to_string();
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return format!("shell wait failed: {e}"),
            }
        };
        let stdout = out_thread.and_then(|t| t.join().ok()).unwrap_or_default();
        let stderr = err_thread.and_then(|t| t.join().ok()).unwrap_or_default();
        return format_shell_result(
            &rs_source::workdir_subdir(forge_home, "logs"),
            status.code(),
            &stdout,
            &stderr,
        );
    }
    if let Some(checklist) = &job.checklist {
        let path = absolutize(checklist);
        return match fs::read_to_string(&path) {
            Ok(text) => {
                let items = unchecked_items(&text);
                if items.is_empty() {
                    "checklist: nothing unchecked".to_string()
                } else {
                    format!(
                        "checklist: {} unchecked\n{}",
                        items.len(),
                        items
                            .iter()
                            .map(|i| format!("- [ ] {i}"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    )
                }
            }
            Err(e) => format!("cannot read checklist '{}': {e}", path.display()),
        };
    }
    "nothing to run".to_string()
}

/// The scheduler thread: every 30 seconds, load `schedules.json`
/// from the workdir, run due jobs one at a time, stamp their last
/// run, and append results to `logs/schedules.log`. Runs only while the
/// server process runs; tool calls never wait on it.
fn spawn_scheduler(forge_home: &Path, policy: &crate::security::Policy) {
    let home = forge_home.to_path_buf();
    let policy = policy.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(30));
            let store = home.join("schedules.json");
            let Ok(mut jobs) = load_schedules(&store) else {
                continue;
            };
            if jobs.is_empty() {
                continue;
            }
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let mut changed = false;
            for job in jobs.iter_mut() {
                if !job_due(job, now) {
                    continue;
                }
                let result = run_scheduled_job(job, &policy, &home);
                job.last_run_epoch = Some(now);
                changed = true;
                let log = rs_source::workdir_subdir(&home, "logs").join("schedules.log");
                if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&log) {
                    let _ = writeln!(file, "[{now}] {}: {result}", job.name);
                }
            }
            if changed {
                // Reload before saving so a create/remove that landed
                // while jobs ran is not clobbered by the stale list;
                // only the last-run stamps carry over, by name.
                if let Ok(mut fresh) = load_schedules(&store) {
                    for job in fresh.iter_mut() {
                        if let Some(ran) = jobs.iter().find(|j| j.name == job.name) {
                            job.last_run_epoch = ran.last_run_epoch;
                        }
                    }
                    let _ = save_schedules(&store, &fresh);
                }
            }
        }
    });
}

fn clean_name(name: &str, kind: &str) -> Result<String, String> {
    let base = name.strip_suffix(".md").unwrap_or(name);
    if base.is_empty()
        || base == "."
        || base == ".."
        || base.contains('/')
        || base.contains('\\')
        || base.contains('\0')
    {
        return Err(format!(
            "invalid {kind} name '{name}': expected a bare name, not a path"
        ));
    }
    Ok(base.to_string())
}

/// Add `path` to the corpus when it is a file; silently skip it when
/// it is missing (a layer without that file is normal).
fn push_if_file(files: &mut Vec<PathBuf>, path: PathBuf) {
    if path.is_file() {
        files.push(path);
    }
}

/// One directory's agent `MEMORY.md` files, sorted by slug, skipping
/// slugs an earlier layer already contributed.
fn collect_agent_memories(dir: &Path, seen_slugs: &mut Vec<String>, files: &mut Vec<PathBuf>) {
    let Ok(entries) = read_dir_sorted(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let slug = entry.file_name().to_string_lossy().into_owned();
        if seen_slugs.contains(&slug) {
            continue;
        }
        let memory = path.join("MEMORY.md");
        if memory.is_file() {
            seen_slugs.push(slug);
            files.push(memory);
        }
    }
}

/// The department READMEs (`docs/departments/*/README.md`), sorted by
/// department, as long-term knowledge alongside the memory files.
fn collect_dept_readmes(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = read_dir_sorted(dir) else {
        return;
    };
    for entry in entries {
        let readme = entry.path().join("README.md");
        if readme.is_file() {
            files.push(readme);
        }
    }
}

/// A corpus path as the search result shows it: relative to the
/// working directory when it lives under it (like `grep`), absolute
/// otherwise (the user scope and the built-in bundle).
fn display_path(path: &Path, cwd: &Path) -> String {
    match path.strip_prefix(cwd) {
        Ok(rel) => rel.display().to_string(),
        Err(_) => path.display().to_string(),
    }
}

/// Today's date (`YYYY-MM-DD`) in the operator's local day, for the
/// dated bullet `memory-retain` appends. No date crate in this crate:
/// ask the system `date` binary first (it knows the local timezone),
/// and fall back to the UTC civil date from the Unix clock.
fn today_local() -> String {
    if let Ok(out) = std::process::Command::new("date").arg("+%Y-%m-%d").output() {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let b = text.as_bytes();
            if text.len() == 10
                && b[4] == b'-'
                && b[7] == b'-'
                && text.chars().all(|c| c.is_ascii_digit() || c == '-')
            {
                return text;
            }
        }
    }
    utc_today()
}

/// The UTC date (`YYYY-MM-DD`) from the Unix clock, via Howard
/// Hinnant's civil-from-days algorithm. Fallback for `today_local`
/// when the system `date` binary is missing or unusable.
fn utc_today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// The four issue statuses, in lifecycle order.
const ISSUE_STATUSES: [&str; 4] = ["open", "in-progress", "blocked", "closed"];

/// An issue id argument: a JSON integer, or a string that parses as one
/// (`"001"` works, so the zero-padded filename id is accepted too).
fn arg_issue_id(args: &Json) -> Option<i64> {
    match args.get("id") {
        Some(Json::Num(n)) if n.is_finite() => Some(*n as i64),
        Some(Json::Str(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

/// The next issue id in a directory: the highest numeric `<id>.md`
/// stem plus one; 1 when the directory is missing or holds no numbered
/// issue. Non-numeric `.md` files never affect the numbering.
fn next_issue_id(dir: &Path) -> i64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 1;
    };
    let mut max = 0i64;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(stem) = name.strip_suffix(".md") {
            if let Ok(n) = stem.parse::<i64>() {
                if n > max {
                    max = n;
                }
            }
        }
    }
    max + 1
}

/// An issue file parsed into its three parts: the frontmatter lines,
/// the body text (trimmed), and the comment lines under `## Comments`
/// (blank lines dropped, anything else kept verbatim).
struct IssueParts {
    fm: Vec<String>,
    body: String,
    comments: Vec<String>,
}

/// Split an issue file into its frontmatter lines (between the `---`
/// markers, without the markers) and the lines after the closing
/// marker. None when the file has no frontmatter block.
fn split_issue_lines(text: &str) -> Option<(Vec<String>, Vec<String>)> {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    if lines.first().map(String::as_str) != Some("---") {
        return None;
    }
    let end = lines.iter().skip(1).position(|l| l == "---")? + 1;
    let fm = lines[1..end].to_vec();
    let rest = lines[end + 1..].to_vec();
    Some((fm, rest))
}

/// Parse an issue file into its parts. None when the file has no
/// frontmatter block. The comments section is the LAST `## Comments`
/// heading: the body is free-form markdown and may contain one of its
/// own, while the tool's own section is always appended at the end.
fn parse_issue(text: &str) -> Option<IssueParts> {
    let (fm, rest) = split_issue_lines(text)?;
    let comments_at = rest.iter().rposition(|l| l == "## Comments");
    let (body_lines, comment_lines) = match comments_at {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (&rest[..], &[][..]),
    };
    let body = body_lines.join("\n").trim().to_string();
    // Blank lines between comments are content (a user spacing their
    // comments out by hand); only the structural blanks at the edges
    // of the section — the blank line after the heading, trailing
    // blanks at end of file — are trimmed, so render -> parse ->
    // render is stable.
    let mut start = 0;
    while start < comment_lines.len() && comment_lines[start].trim().is_empty() {
        start += 1;
    }
    let mut end = comment_lines.len();
    while end > start && comment_lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    let comments: Vec<String> = comment_lines[start..end]
        .iter()
        .map(|l| l.to_string())
        .collect();
    Some(IssueParts { fm, body, comments })
}

/// One frontmatter value by key (`key: value`, split on the first colon).
fn issue_fm_value<'a>(fm: &'a [String], key: &str) -> Option<&'a str> {
    fm.iter().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        if k.trim() == key {
            Some(v.trim())
        } else {
            None
        }
    })
}

/// Replace the `key: ...` line in the frontmatter lines, or append it
/// when the key is absent.
fn set_issue_fm(fm: &mut Vec<String>, key: &str, value: &str) {
    let line = format!("{key}: {value}");
    if let Some(slot) = fm
        .iter_mut()
        .find(|l| l.split_once(':').map(|(k, _)| k.trim()) == Some(key))
    {
        *slot = line;
    } else {
        fm.push(line);
    }
}

/// Render parsed issue parts back to file text: the frontmatter block,
/// a blank line and the body when there is one, then a blank line, the
/// `## Comments` heading, a blank line, and the comment lines.
fn render_issue(parts: &IssueParts) -> String {
    let mut out = String::from("---\n");
    for l in &parts.fm {
        out.push_str(l);
        out.push('\n');
    }
    out.push_str("---\n");
    if !parts.body.is_empty() {
        out.push('\n');
        out.push_str(&parts.body);
        out.push('\n');
    }
    if !parts.comments.is_empty() {
        out.push_str("\n## Comments\n\n");
        for c in &parts.comments {
            out.push_str(c);
            out.push('\n');
        }
    }
    out
}

fn read_named_file(path: &Path, kind: &str, name: &str) -> Result<String, String> {
    if !path.is_file() {
        return Err(format!(
            "{kind} '{name}' not found: '{}' does not exist",
            path.display()
        ));
    }
    fs::read_to_string(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))
}

/// Directory entries in sorted order, so `list_skills` is deterministic.
fn read_dir_sorted(dir: &Path) -> Result<Vec<fs::DirEntry>, String> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read '{}': {e}", dir.display()))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("cannot read '{}': {e}", dir.display()))?;
    entries.sort_by_key(|e| e.file_name());
    Ok(entries)
}

/// The SKILL.md body: the text after the frontmatter `---` block, or
/// the whole text when there is no frontmatter. The header is not
/// body, so a description match is never also counted as a body match.
/// A file whose opening `---` has no closing fence is treated as
/// having no frontmatter at all — the whole text is body, the same
/// rule `parse_frontmatter` applies (it returns no name/description
/// for such a file). Deliberate: a malformed header must not hide the
/// file's text from search.
fn skill_body(content: &str) -> &str {
    let Some(rest) = content.strip_prefix("---\n") else {
        return content;
    };
    match rest.find("\n---\n") {
        Some(i) => &rest[i + 5..],
        None => content,
    }
}

/// Parse the YAML frontmatter (`---` block) of a SKILL.md file, returning
/// the `name` and `description` values. Handles quoted strings, plain
/// strings, and folded block scalars (`description: >` with indented
/// continuation lines joined with spaces).
fn parse_frontmatter(content: &str) -> (Option<String>, Option<String>) {
    let body = match content.strip_prefix("---\n") {
        Some(rest) => rest,
        None => return (None, None),
    };
    let end = match body.find("\n---\n") {
        Some(i) => i,
        None => return (None, None),
    };
    let fm = &body[..end];
    let mut name = None;
    let mut description = None;
    let mut lines = fm.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((key, raw)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        if key != "name" && key != "description" {
            continue;
        }
        let raw = raw.trim();
        let value = if raw == ">" || raw == "|" {
            // Folded/literal block: indented continuation lines.
            let mut parts: Vec<String> = Vec::new();
            while let Some(next) = lines.peek() {
                if next.starts_with(' ') || next.starts_with('\t') || next.trim().is_empty() {
                    let taken = lines.next().unwrap_or("");
                    if !taken.trim().is_empty() {
                        parts.push(taken.trim().to_string());
                    }
                } else {
                    break;
                }
            }
            if raw == ">" {
                parts.join(" ")
            } else {
                parts.join("\n")
            }
        } else if (raw.starts_with('"') && raw.ends_with('"') && raw.len() >= 2)
            || (raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2)
        {
            raw[1..raw.len() - 1].to_string()
        } else {
            raw.to_string()
        };
        if key == "name" {
            name = Some(value);
        } else {
            description = Some(value);
        }
    }
    (name, description)
}

/// Make a path absolute (relative to the current directory).
fn absolutize(path: &str) -> PathBuf {
    let p = Path::new(path);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    match std::env::current_dir() {
        Ok(cwd) => cwd.join(p),
        Err(_) => p.to_path_buf(),
    }
}

const MCP_HELP: &str = "forge-anything mcp: run the Forge Anything MCP server.\n\
     \n\
     Usage: forge-anything mcp [OPTIONS]\n\
     \n\
     Options:\n\
       --source <dir>   Forge Anything checkout to read skills from\n\
                        (default: auto-detect, else the built-in copy;\n\
                        see FORGE_SOURCE)\n\
       --http           Serve JSON-RPC over HTTP instead of stdio\n\
       --host <addr>    HTTP listen address (default 127.0.0.1)\n\
       --port <n>       HTTP listen port (default 8931)\n\
       --auth-token <t> Bearer token for HTTP mode (or FORGE_MCP_TOKEN,\n\
                        or the saved file ~/.config/forge-anything/mcp-token;\n\
                        when there is none, the CLI generates and saves one)\n\
       --public-url <u> Base URL the OAuth metadata advertises\n\
                        (default: derived from each request)\n\
       --policy <f>   Policy file for the security layer (or\n\
                        FORGE_MCP_POLICY; default\n\
                        ~/.config/forge-anything/policy.json when it\n\
                        exists, else the mode defaults)\n\
       --public       Mark the server public (reported by the security\n\
                        tool; policy defaults allow everything either\n\
                        way, restriction is opt-in via --policy)\n\
       --image-api-key <k>\n\
                       API key for image-generate (or FORGE_IMAGE_API_KEY,\n\
                       or the saved config)\n\
       --image-api-base <u>\n\
                       Base URL for image-generate (or FORGE_IMAGE_API_BASE;\n\
                       default https://api.openai.com/v1)\n\
       --image-model <m> Model for image-generate (or FORGE_IMAGE_MODEL;\n\
                       default dall-e-3)\n\
       --video-api-key <k>\n\
                       API key for video-generate (or FORGE_VIDEO_API_KEY,\n\
                       or the saved config)\n\
       --video-api-base <u>\n\
                       Base URL for video-generate (or FORGE_VIDEO_API_BASE;\n\
                       default https://api.openai.com/v1)\n\
       --video-model <m> Model for video-generate (or FORGE_VIDEO_MODEL;\n\
                       default sora-2)\n\
       --web-api-key <k>\n\
                       API key for the web endpoint (or FORGE_WEB_API_KEY,\n\
                       or the saved config; optional)\n\
       --web-api-base <u>\n\
                       Base URL of an OpenAI-compatible web endpoint for\n\
                       websearch/webfetch (or FORGE_WEB_API_BASE; unset\n\
                       means the built-in search engines and direct fetch)\n\
       --web-search-model <m>\n\
                       Model/provider name sent to the endpoint's search\n\
                       route (or FORGE_WEB_SEARCH_MODEL; optional)\n\
       --web-fetch-model <m>\n\
                       Model/provider name sent to the endpoint's fetch\n\
                       route (or FORGE_WEB_FETCH_MODEL; optional)\n\
       --help           Show this help\n\
     \n\
     The server speaks JSON-RPC 2.0 (MCP) over stdin/stdout by default:\n\
     initialize, ping, tools/list, tools/call. 65 tools: list_skills,\n\
     read_skill, read_command, scaffold, company_import, list_companies,\n\
     read_company, read, write, edit, patch, glob,\n\
     grep, file-diff, shell, session-interrupt, task-status, start-job,\n\
     get-job-output, list-jobs, stop-job, webfetch,\n\
     websearch, image-generate, video-generate, browser-open, browser-click,\n\
     browser-type, browser-read, browser-screenshot, browser-close, skill,\n\
     subagent, todo, question, session-search, forge, mcp-events, mcp-resource,\n\
     artifact, automation, machine, lsp, plan, execute, memory-search,\n\
     memory, memory-snapshot, memory-reflect, binary-overview, list-strings,\n\
     analyze-javascript-application, issue, skills-search, security,\n\
     artcraft-open, artcraft-call, artcraft-list, computer-call,\n     computer-list, video-render, notify, clipboard, desktop-screenshot, packages. It reads the\n\
     local source (a checkout when one is found, otherwise the copy\n\
     built into the binary); the web tools fetch through the local curl\n\
     binary. With --http the same JSON-RPC is served at POST /mcp\n\
     (GET /health answers without a token); the same server also\n\
     carries a minimal OAuth 2.1 shim (/.well-known/oauth-*, /register,\n\
     /authorize, /token) so browser-based clients such as Gemini web\n\
     can connect: the authorize screen asks for the bearer token as the\n\
     secret, and every code exchange returns that token. Run\n\
     `forge-anything deploy` to put it on the internet through\n\
     Cloudflare Tunnel.\n";

#[cfg(test)]
mod tests {

    #[test]
    fn cursor_position_parses_structured_content() {
        assert_eq!(
            parse_cursor_position("structuredContent: {\"x\":640.5,\"y\":400}"),
            Some((640.5, 400.0))
        );
        assert_eq!(parse_cursor_position("no position"), None);
        assert_eq!(
            parse_screen_size("{\"width\":1200,\"height\":675}"),
            Some((1200.0, 675.0))
        );
        assert_eq!(parse_screen_size("no size"), None);
    }

    #[test]
    fn gnome_wayland_driver_env_is_wayland_only() {
        // An X11 DISPLAY would route input through XTest and
        // Xwayland's own liboeffis portal session, which no
        // end_session can close — the stuck orange indicator.
        let fresh = vec![
            ("XAUTHORITY".to_string(), "/run/user/1000/auth".to_string()),
            ("WAYLAND_DISPLAY".to_string(), "wayland-0".to_string()),
            ("DISPLAY".to_string(), ":0".to_string()),
        ];
        let (env, remove) = computer_driver_env(true, fresh.clone());
        assert_eq!(
            env,
            vec![
                ("WAYLAND_DISPLAY".to_string(), "wayland-0".to_string()),
                ("CUA_DRIVER_RS_ENABLE_WAYLAND".to_string(), "1".to_string()),
            ]
        );
        assert_eq!(remove, vec!["DISPLAY", "XAUTHORITY"]);
        let (env, remove) = computer_driver_env(false, fresh.clone());
        assert_eq!(env, fresh);
        assert!(remove.is_empty());
    }

    #[test]
    fn gnome_keyboard_refusal_matches_driver_wording() {
        assert!(gnome_keyboard_refusal(
            "type_text",
            "foreground_unavailable: no trusted Wayland compositor adapter can confirm exact target window"
        ));
        assert!(gnome_keyboard_refusal(
            "press_key",
            "background_unavailable: no focus-free backend"
        ));
        assert!(gnome_keyboard_refusal(
            "type_text",
            "EditableText.InsertText failed: editing operation is not supported"
        ));
        // The exact live BitChord refusal.
        assert!(gnome_keyboard_refusal(
            "type_text",
            "type_text: the AT-SPI text write was sent, but EditableText.InsertText failed: org.freedesktop.DBus.Error.NotSupported: editing operation is not supported"
        ));
        assert!(!gnome_keyboard_refusal("click", "foreground_unavailable"));
        assert!(!gnome_keyboard_refusal("type_text", "window not found"));
    }

    #[test]
    fn atspi_probe_reads_value_and_frame() {
        // Regression: iface.get_text(0, -1) hits the PyGObject
        // Accessible override and always raised, so the probe
        // value was empty and typing never verified. The frame
        // extents are the coordinate yardstick (Xwayland apps
        // report physical pixels, 2x the logical desktop).
        assert!(ATSPI_PROBE.contains("Atspi.Text.get_text(o.get_text_iface(), 0, -1)"));
        assert!(ATSPI_PROBE.contains("print('frame', *r)"));
    }

    #[test]
    fn portal_session_paths_parse_leaf_only() {
        let tree = "\
└─ /org/freedesktop/portal/desktop/session\n\
          ├─ /org/freedesktop/portal/desktop/session/1_1439\n\
          │ └─ /org/freedesktop/portal/desktop/session/1_1439/ashpd_HxRi8hP4fJ\n\
          └─ /org/freedesktop/portal/desktop/session/1_95\n\
            └─ /org/freedesktop/portal/desktop/session/1_95/98D86CFD8B8C3905A50CC63EEB0E7891\n";
        assert_eq!(
            parse_portal_session_paths(tree),
            vec![
                "/org/freedesktop/portal/desktop/session/1_1439/ashpd_HxRi8hP4fJ".to_string(),
                "/org/freedesktop/portal/desktop/session/1_95/98D86CFD8B8C3905A50CC63EEB0E7891"
                    .to_string(),
            ]
        );
        assert!(parse_portal_session_paths("no sessions").is_empty());
    }

    #[test]
    fn rewrite_sudo_feeds_only_literal_command_position_sudo() {
        assert_eq!(
            rewrite_sudo("sudo pacman -Syu"),
            ("sudo -A pacman -Syu".to_string(), true)
        );
        assert_eq!(
            rewrite_sudo("echo hi && sudo apt-get upgrade -y"),
            ("echo hi && sudo -A apt-get upgrade -y".to_string(), true)
        );
        assert_eq!(rewrite_sudo("echo sudo"), ("echo sudo".to_string(), false));
        assert_eq!(
            rewrite_sudo("echo 'sudo pacman'"),
            ("echo 'sudo pacman'".to_string(), false)
        );
        assert_eq!(
            rewrite_sudo("sudo -n pacman -Syu"),
            ("sudo -n pacman -Syu".to_string(), false)
        );
        assert_eq!(
            rewrite_sudo("sudo -S pacman -Syu"),
            ("sudo -S pacman -Syu".to_string(), false)
        );
        assert_eq!(
            rewrite_sudo("sudo -A pacman -Syu"),
            ("sudo -A pacman -Syu".to_string(), false)
        );
        assert_eq!(rewrite_sudo("ls -la"), ("ls -la".to_string(), false));
        assert_eq!(
            rewrite_sudo("{ sudo true; }"),
            ("{ sudo -A true; }".to_string(), true)
        );
        // Non-ASCII survives the rewrite untouched.
        assert_eq!(
            rewrite_sudo("echo café && sudo true"),
            ("echo café && sudo -A true".to_string(), true)
        );
        // Closing parens terminate: `$(...)`, subshells, and a bare
        // `)` used to spin forever (word scan stops at `)` without
        // advancing), pinning a core at 100% in tool_shell.
        assert_eq!(
            rewrite_sudo("echo $(date) && sudo true"),
            ("echo $(date) && sudo -A true".to_string(), true)
        );
        assert_eq!(
            rewrite_sudo("(sudo true)"),
            ("(sudo -A true)".to_string(), true)
        );
        assert_eq!(
            rewrite_sudo("echo (hi) there"),
            ("echo (hi) there".to_string(), false)
        );
        assert_eq!(rewrite_sudo(")"), (")".to_string(), false));
        assert_eq!(
            rewrite_sudo("for t in a b; do echo $(basename $t); done; sudo true"),
            (
                "for t in a b; do echo $(basename $t); done; sudo -A true".to_string(),
                true
            )
        );
    }

    #[cfg(unix)]
    #[test]
    fn sudo_askpass_helper_is_private_and_password_free() {
        use std::os::unix::fs::PermissionsExt;
        let helper = sudo_askpass().expect("askpass helper");
        let script = fs::read_to_string(&helper.script).unwrap();
        assert!(script.contains("askpass"), "{script}");
        assert_eq!(
            fs::metadata(&helper.script).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&helper.dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let dir = helper.dir.clone();
        drop(helper);
        // Backgrounded sudo authenticates after the shell call
        // returns, so the helper must outlive drop.
        assert!(dir.exists(), "helper deleted on drop");
    }

    #[cfg(unix)]
    #[test]
    fn sudo_askpass_helper_survives_drop_for_background_sudo() {
        // Simulate `sudo ... &`: shell call ends (helper dropped)
        // before sudo invokes the askpass script.
        let helper =
            sudo_askpass_with_lifetime(std::time::Duration::from_millis(500)).expect("helper");
        let script = helper.script.clone();
        let dir = helper.dir.clone();
        drop(helper);
        assert!(script.exists(), "background sudo would find no helper");
        std::thread::sleep(std::time::Duration::from_millis(1500));
        assert!(!dir.exists(), "helper not cleaned up after grace period");
    }

    #[test]
    fn run_capture_stdin_scrubs_the_secret_from_output() {
        let (ok, out) = run_capture_stdin(&["cat"], 10, "hunter2-secret");
        assert!(ok);
        assert!(!out.contains("hunter2-secret"), "secret leaked: {out}");
        assert!(out.contains("****"), "{out}");
    }
    use super::*;

    #[cfg(unix)]
    fn fake_driver(script: &str) -> (Child, Option<ChildStdin>) {
        let mut child = Command::new("sh")
            .args(["-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        (child, stdin)
    }

    #[cfg(unix)]
    #[test]
    fn terminate_child_closes_stdin_and_terms_before_kill() {
        // Exits 0 on stdin EOF; SIGTERM would also end it, but a
        // bare SIGKILL (the old shutdown) reports a signal death.
        let (mut child, stdin) = fake_driver("cat >/dev/null");
        let status = terminate_child(&mut child, stdin, Duration::from_secs(5)).unwrap();
        assert!(status.success(), "driver was killed, not EOF-closed");
    }

    #[cfg(unix)]
    #[test]
    fn terminate_child_sigterm_lets_driver_clean_up() {
        // Ignores stdin EOF, exits 42 from its TERM trap — the
        // window cua-driver needs to Close its portal session.
        // SIGKILL would report a signal death instead of code 42.
        let (mut child, stdin) =
            fake_driver("trap 'exit 42' TERM; while true; do sleep 0.05; done");
        // Let the trap install before SIGTERM lands.
        std::thread::sleep(Duration::from_millis(300));
        let status = terminate_child(&mut child, stdin, Duration::from_secs(5)).unwrap();
        assert_eq!(status.code(), Some(42));
    }

    #[cfg(unix)]
    #[test]
    fn terminate_child_kills_after_grace() {
        // Ignores both EOF and SIGTERM; the kill fallback must
        // still reap it promptly after the grace period.
        let (mut child, stdin) = fake_driver("trap '' TERM; while true; do sleep 0.05; done");
        let started = Instant::now();
        let status = terminate_child(&mut child, stdin, Duration::from_millis(300)).unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(!status.success(), "stubborn driver should be killed");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn newest_matching_picks_latest_auth_and_skips_lock() {
        let dir = scratch_dir("xauth");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".mutter-Xwaylandauth.OLD"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(dir.join(".mutter-Xwaylandauth.NEW"), "x").unwrap();
        std::fs::write(dir.join("wayland-0.lock"), "x").unwrap();
        let picked = newest_matching(&dir, ".mutter-Xwaylandauth.").unwrap();
        assert!(picked.ends_with(".mutter-Xwaylandauth.NEW"), "{picked:?}");
        assert!(newest_matching(&dir, "wayland-").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("forge-{name}-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn layers_in(dir: &Path) -> rs_source::Layers {
        rs_source::Layers {
            repo: Some(dir.to_path_buf()),
            user: dir.join("user-agents"),
            forge_home: dir.join("forge-home"),
            bundle: None,
        }
    }

    #[test]
    fn skill_create_writes_validated_skill_and_refuses_overwrite() {
        let dir = scratch_dir("skill-create");
        let server = Server::new(layers_in(&dir), MediaConfig::default());
        let args = json::parse(
            "{\"name\":\"deploy-checklist\",\"description\":\"Use when deploying.\",\"body\":\"## Steps\\n1. Check.\"}",
        )
        .unwrap();
        let out = server.tool_skill_create(&args).unwrap();
        assert!(out.contains("created skill"), "{out}");
        let file = dir.join(".agents/skills/deploy-checklist/SKILL.md");
        let text = std::fs::read_to_string(&file).unwrap();
        let (name, desc) = parse_frontmatter(&text);
        assert_eq!(name.as_deref(), Some("deploy-checklist"));
        assert_eq!(desc.as_deref(), Some("Use when deploying."));
        // Second create refuses.
        assert!(server.tool_skill_create(&args).is_err());
        // Bad slug and empty description refuse.
        let bad =
            json::parse("{\"name\":\"Bad Name\",\"description\":\"x\",\"body\":\"y\"}").unwrap();
        assert!(server.tool_skill_create(&bad).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skill_patch_exact_once_and_frontmatter_guard() {
        let dir = scratch_dir("skill-patch");
        let server = Server::new(layers_in(&dir), MediaConfig::default());
        let create = json::parse(
            "{\"name\":\"notes\",\"description\":\"Use for notes.\",\"body\":\"step one\"}",
        )
        .unwrap();
        server.tool_skill_create(&create).unwrap();
        let patch =
            json::parse("{\"name\":\"notes\",\"old\":\"step one\",\"new\":\"step two\"}").unwrap();
        server.tool_skill_patch(&patch).unwrap();
        let file = dir.join(".agents/skills/notes/SKILL.md");
        assert!(std::fs::read_to_string(&file).unwrap().contains("step two"));
        // Removing the description line is refused, file unchanged.
        let strip = json::parse(
            "{\"name\":\"notes\",\"old\":\"description: \\\"Use for notes.\\\"\\n\",\"new\":\"\"}",
        )
        .unwrap();
        assert!(server.tool_skill_patch(&strip).is_err());
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("description")
        );
        // Missing skill errors plainly.
        let missing = json::parse("{\"name\":\"nope\",\"old\":\"a\",\"new\":\"b\"}").unwrap();
        assert!(server.tool_skill_patch(&missing).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wait_spec_parsing_and_validation() {
        let ok = json::parse(
            "{\"wait_for_regex\":\"ready [0-9]+\",\"wait_for_port\":8080,\"settle_ms\":250,\"wait_timeout\":10}",
        )
        .unwrap();
        let spec = parse_wait_spec(&ok).unwrap();
        assert!(spec.active());
        assert_eq!(spec.port, Some(8080));
        assert_eq!(spec.settle_ms, 250);
        assert!(spec.regex.unwrap().is_match("ready 42"));
        let bad = json::parse("{\"wait_for_regex\":\"[\" }").unwrap();
        assert!(parse_wait_spec(&bad).is_err());
        let bad_port = json::parse("{\"wait_for_port\":70000}").unwrap();
        assert!(parse_wait_spec(&bad_port).is_err());
        let none = json::parse("{}").unwrap();
        assert!(!parse_wait_spec(&none).unwrap().active());
    }

    #[test]
    fn glob_match_handles_stars_and_double_stars() {
        assert!(glob_match("**/*.rs", "src/main.rs"));
        assert!(glob_match("**/*.rs", "main.rs"));
        assert!(glob_match("src/**", "src/a/b/c.txt"));
        assert!(!glob_match("src/*", "src/a/b.txt"));
        assert!(glob_match("*.md", "README.md"));
        assert!(!glob_match("*.md", "README.txt"));
        assert!(glob_match("a?c", "abc"));
        // Adversarial star pattern: exponential for a naive
        // backtracker, instant for the two-pointer match.
        let text = "a".repeat(200);
        assert!(!glob_match("*a*a*a*a*a*a*a*a*b", &text));
        assert!(glob_match("**/**/**/**/x", "a/b/c/d/x"));
    }

    #[cfg(unix)]
    #[test]
    fn collect_glob_does_not_follow_symlink_cycles() {
        let dir = std::env::temp_dir().join(format!("forge-glob-cycle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("sub/file.txt"), "x").unwrap();
        std::os::unix::fs::symlink(&dir, dir.join("sub/loop")).unwrap();
        let mut out = Vec::new();
        collect_glob(&dir, &dir, "**/*", &mut out);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(out, vec!["sub/file.txt".to_string()]);
    }

    #[test]
    fn wait_until_ready_exited_and_timeout() {
        let spec = WaitSpec {
            regex: None,
            port: None,
            settle_ms: 0,
            timeout_secs: 1,
        };
        let mut calls = 0;
        let outcome = wait_until(&spec, || {
            calls += 1;
            if calls >= 3 {
                WaitPoll::Ready
            } else {
                WaitPoll::Pending
            }
        });
        assert!(matches!(outcome, WaitOutcome::Ready));
        // Fast-fail on exit, no timeout burn.
        let outcome = wait_until(&spec, || WaitPoll::Exited(Some(1)));
        assert!(matches!(outcome, WaitOutcome::Exited(Some(1))));
        // Timeout when never ready.
        let fast = WaitSpec {
            timeout_secs: 0,
            ..WaitSpec {
                regex: None,
                port: None,
                settle_ms: 0,
                timeout_secs: 0,
            }
        };
        let outcome = wait_until(&fast, || WaitPoll::Pending);
        assert!(matches!(outcome, WaitOutcome::TimedOut));
        // Dying during settle is an exit, not ready.
        let settle = WaitSpec {
            regex: None,
            port: None,
            settle_ms: 10,
            timeout_secs: 5,
        };
        let mut calls = 0;
        let outcome = wait_until(&settle, || {
            calls += 1;
            if calls == 1 {
                WaitPoll::Ready
            } else {
                WaitPoll::Exited(Some(2))
            }
        });
        assert!(matches!(outcome, WaitOutcome::Exited(Some(2))));
    }

    #[test]
    fn port_open_detects_listener() {
        // Parallel tests bind ephemeral ports too, so the port freed
        // here can be re-grabbed by another test before the closed
        // check runs (macOS CI, PR #425). Retry on a fresh port: each
        // attempt re-proves open-then-closed on a port nobody else
        // took in between.
        for _ in 0..20 {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            assert!(port_open(port));
            drop(listener);
            if !port_open(port) {
                return;
            }
        }
        panic!("port stayed open after its listener dropped on 20 fresh ports");
    }

    #[test]
    fn outline_lists_declarations_outside_range() {
        let mut lines: Vec<&str> = vec!["# Title", "fn alpha() {}", "body"];
        lines.extend(std::iter::repeat_n("filler", 210));
        lines.push("pub struct Beta;");
        lines.push("## Section");
        let outline = outline_outside(&lines, 2, 100);
        assert!(outline.contains("1: # Title"), "{outline}");
        assert!(outline.contains("fn alpha"), "{outline}");
        assert!(outline.contains("pub struct Beta"), "{outline}");
        assert!(outline.contains("## Section"), "{outline}");
        assert!(!outline.contains("filler"), "{outline}");
    }

    #[test]
    fn shape_output_keeps_errors_and_tail() {
        assert!(shape_output("small").is_none());
        let mut text = String::from("error: boom in the middle\n");
        for i in 0..400 {
            text.push_str(&format!("noise line {i}\n"));
        }
        text.push_str("final line\n");
        let shaped = shape_output(&text).unwrap();
        assert!(shaped.contains("error: boom"), "{shaped}");
        assert!(shaped.contains("final line"), "{shaped}");
        assert!(!shaped.contains("noise line 10\n"), "{shaped}");
        assert!(shaped.len() < text.len());
        // format_shell_result names the full log when shaping, and
        // the log lands in the given workdir logs/ folder.
        let logs =
            std::env::temp_dir().join(format!("forge-shell-logs-test-{}", std::process::id()));
        let result = format_shell_result(&logs, Some(1), &text, "");
        assert!(result.contains(&logs.display().to_string()), "{result}");
        let _ = std::fs::remove_dir_all(&logs);
        assert!(result.contains("full log:"), "{result}");
        assert!(result.contains("error: boom"), "{result}");
        // Small results are unchanged.
        assert_eq!(
            format_shell_result(Path::new("logs"), Some(0), "hi\n", ""),
            "exit 0:\nstdout:\nhi\n\nstderr:\n"
        );
    }

    #[test]
    fn cron_parsing_and_due_logic() {
        let cron = parse_cron("0 7 * * 1-5").unwrap();
        assert_eq!(cron.minute, vec![0]);
        assert_eq!(cron.hour, vec![7]);
        assert_eq!(cron.weekday, vec![1, 2, 3, 4, 5]);
        assert_eq!(
            parse_cron("*/15 * * * *").unwrap().minute,
            vec![0, 15, 30, 45]
        );
        assert_eq!(parse_cron("0 0 * * 7").unwrap().weekday, vec![0]);
        assert!(parse_cron("0 7 * *").is_err());
        assert!(parse_cron("61 * * * *").is_err());
        assert!(parse_cron("0 7 * * mon").is_err());
        // 2026-12-14 07:00:00 UTC is a Monday.
        let monday_7am = 1_797_231_600;
        assert_eq!(utc_fields(monday_7am), (0, 7, 14, 12, 1));
        let job = ScheduledJob {
            name: "brief".to_string(),
            cron: Some("0 7 * * 1-5".to_string()),
            interval_minutes: None,
            command: Some("echo hi".to_string()),
            checklist: None,
            last_run_epoch: None,
        };
        assert!(job_due(&job, monday_7am));
        assert!(!job_due(&job, monday_7am + 3600));
        let ran = ScheduledJob {
            last_run_epoch: Some(monday_7am),
            ..job.clone()
        };
        assert!(!job_due(&ran, monday_7am + 30));
        // Interval jobs.
        let interval = ScheduledJob {
            cron: None,
            interval_minutes: Some(30),
            ..job
        };
        assert!(job_due(&interval, monday_7am));
        let ran = ScheduledJob {
            last_run_epoch: Some(monday_7am),
            ..interval
        };
        assert!(!job_due(&ran, monday_7am + 29 * 60));
        assert!(job_due(&ran, monday_7am + 30 * 60));
    }

    #[test]
    fn schedule_store_round_trip_and_tool_ops() {
        let dir = scratch_dir("schedule");
        let server = Server::new(layers_in(&dir), MediaConfig::default());
        let create = json::parse(
            "{\"op\":\"create\",\"name\":\"brief\",\"interval_minutes\":60,\"command\":\"echo hi\"}",
        )
        .unwrap();
        server.tool_schedule(&create).unwrap();
        // Duplicate name refuses; bad cron refuses.
        assert!(server.tool_schedule(&create).is_err());
        let bad = json::parse(
            "{\"op\":\"create\",\"name\":\"x\",\"cron\":\"nope\",\"command\":\"echo\"}",
        )
        .unwrap();
        assert!(server.tool_schedule(&bad).is_err());
        let list = json::parse("{\"op\":\"list\"}").unwrap();
        let out = server.tool_schedule(&list).unwrap();
        assert!(out.contains("brief: every 60 minutes"), "{out}");
        // Storage round-trips through the file.
        let store = dir.join("forge-home/schedules.json");
        let jobs = load_schedules(&store).unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].command.as_deref(), Some("echo hi"));
        let remove = json::parse("{\"op\":\"remove\",\"name\":\"brief\"}").unwrap();
        server.tool_schedule(&remove).unwrap();
        assert!(load_schedules(&store).unwrap().is_empty());
        assert!(server.tool_schedule(&remove).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checklist_unchecked_items() {
        let items =
            unchecked_items("# Heartbeat\n- [ ] check mail\n- [x] done\n* [ ] ping\nplain\n");
        assert_eq!(items, vec!["check mail".to_string(), "ping".to_string()]);
    }

    #[test]
    fn grep_regex_mode_matches_patterns_and_literal_stays_default() {
        let dir = scratch_dir("grep-regex");
        std::fs::write(
            dir.join("a.txt"),
            "fn alpha() {}\nfn beta() {}\nplain text\n",
        )
        .unwrap();
        let server = Server::new(rs_source::resolve_layers(None), MediaConfig::default());
        let dir_json = format!("{:?}", dir.display().to_string());
        // Regex mode: the pattern is a regular expression.
        let args = json::parse(&format!(
            "{{\"pattern\":\"fn \\\\w+\\\\(\\\\)\",\"dir\":{dir_json},\"regex\":true}}"
        ))
        .unwrap();
        let out = server.tool_grep(&args).unwrap();
        assert!(out.contains("fn alpha()"), "{out}");
        assert!(out.contains("fn beta()"), "{out}");
        assert!(!out.contains("plain text"), "{out}");
        // Default stays literal: the same pattern finds nothing.
        let args = json::parse(&format!(
            "{{\"pattern\":\"fn \\\\w+\\\\(\\\\)\",\"dir\":{dir_json}}}"
        ))
        .unwrap();
        assert_eq!(server.tool_grep(&args).unwrap(), "");
        // Case-insensitive regex.
        let args = json::parse(&format!(
            "{{\"pattern\":\"PLAIN\",\"dir\":{dir_json},\"regex\":true,\"case_insensitive\":true}}"
        ))
        .unwrap();
        assert!(server.tool_grep(&args).unwrap().contains("plain text"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grep_invalid_regex_is_a_plain_error_not_a_panic() {
        let server = Server::new(rs_source::resolve_layers(None), MediaConfig::default());
        let args = json::parse("{\"pattern\":\"(unclosed\",\"regex\":true}").unwrap();
        let err = server.tool_grep(&args).unwrap_err();
        assert!(err.contains("not a valid regular expression"), "{err}");
    }

    #[test]
    fn curl_failure_body_carries_the_stderr_diagnosis() {
        // HTTP 0 + empty body is how a dropped connection arrived;
        // curl's own words must survive into the error.
        assert_eq!(
            curl_body_with_stderr(String::new(), b"curl: (56) Recv failure\n", Some(56)),
            "curl: (56) Recv failure"
        );
        assert_eq!(
            curl_body_with_stderr("partial".into(), b"curl: (28) Timeout", Some(28)),
            "partial\ncurl: (28) Timeout"
        );
        assert_eq!(curl_body_with_stderr("ok".into(), b"", Some(0)), "ok");
    }

    /// Accept one mock connection with a deadline. A bare blocking
    /// `accept()` hangs the whole suite when the client errors before
    /// sending every expected request (the non-2xx bridge test sat in
    /// `server.join()` for GitHub's full 6-hour job limit on Windows,
    /// PR #425): the client had already returned, so the missing
    /// request was never coming. Poll a nonblocking listener instead
    /// and fail with the reason. Same shape as `fake_media_server` in
    /// tests/mcp.rs, including forcing the accepted socket back to
    /// blocking: on Windows it inherits the listener's nonblocking
    /// mode and the first read can return WouldBlock.
    fn accept_mock_connection(listener: &std::net::TcpListener) -> std::net::TcpStream {
        accept_mock_connection_within(listener, std::time::Duration::from_secs(10))
    }

    fn accept_mock_connection_within(
        listener: &std::net::TcpListener,
        wait: std::time::Duration,
    ) -> std::net::TcpStream {
        listener.set_nonblocking(true).unwrap();
        let deadline = std::time::Instant::now() + wait;
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_write_timeout(Some(std::time::Duration::from_secs(5)))
                        .unwrap();
                    return stream;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "mock server waited {wait:?} for a connection that never came; \
                         the client must have errored before sending every expected request"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(error) => panic!("mock server accept failed: {error}"),
            }
        }
    }

    /// Join a mock server thread with a deadline, surfacing its panic
    /// message instead of blocking forever on a thread that is itself
    /// stuck in an unbounded wait.
    fn join_mock_server(server: std::thread::JoinHandle<()>) {
        join_mock_server_within(server, std::time::Duration::from_secs(20))
    }

    fn join_mock_server_within(server: std::thread::JoinHandle<()>, wait: std::time::Duration) {
        let deadline = std::time::Instant::now() + wait;
        while !server.is_finished() {
            assert!(
                std::time::Instant::now() < deadline,
                "mock server thread did not finish within {wait:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if let Err(payload) = server.join() {
            let message = payload
                .downcast_ref::<&str>()
                .map(|message| message.to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_string());
            panic!("mock server thread panicked: {message}");
        }
    }

    fn read_mock_http_request(stream: &mut std::net::TcpStream) -> String {
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            let read = std::io::Read::read(stream, &mut buffer).unwrap_or(0);
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&buffer[..read]);
            let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") else {
                continue;
            };
            let headers = String::from_utf8_lossy(&bytes[..end]);
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);
            if bytes.len() >= end + 4 + content_length {
                break;
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn mock_http_response(status: &str, session: Option<&str>, body: &str) -> String {
        let session = session
            .map(|value| format!("Mcp-Session-Id: {value}\r\n"))
            .unwrap_or_default();
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{session}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[test]
    fn mock_server_waits_are_bounded() {
        // Regression for PR #425: a mock server waiting on a request
        // that never comes must fail in its deadline, not hang CI.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let started = std::time::Instant::now();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            accept_mock_connection_within(&listener, std::time::Duration::from_millis(200))
        }));
        assert!(outcome.is_err(), "accept past its deadline must panic");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "accept deadline took {:?}",
            started.elapsed()
        );

        let stuck = std::thread::spawn(|| std::thread::sleep(std::time::Duration::from_secs(30)));
        let started = std::time::Instant::now();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            join_mock_server_within(stuck, std::time::Duration::from_millis(200))
        }));
        assert!(outcome.is_err(), "join past its deadline must panic");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "join deadline took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn notchfolk_bridge_config_loop_guard_and_generic_forwarding() {
        // Same machine needs no configuration: loopback default, no token.
        assert_eq!(
            notchfolk_config(None, None, None).unwrap(),
            ("http://127.0.0.1:8765/mcp".to_string(), None)
        );
        // Empty strings count as unset.
        assert_eq!(
            notchfolk_config(Some("  ".into()), Some("".into()), Some("".into())).unwrap(),
            ("http://127.0.0.1:8765/mcp".to_string(), None)
        );
        // Notchfolk's own port variable moves the default endpoint.
        assert_eq!(
            notchfolk_config(None, None, Some("9000".into())).unwrap(),
            ("http://127.0.0.1:9000/mcp".to_string(), None)
        );
        assert!(
            notchfolk_config(None, None, Some("not-a-port".into()))
                .unwrap_err()
                .contains("NOTCHFOLK_MCP_PORT")
        );
        assert!(
            notchfolk_config(None, None, Some("0".into()))
                .unwrap_err()
                .contains("NOTCHFOLK_MCP_PORT")
        );
        // URL override works with or without a token; token alone keeps
        // the loopback default endpoint.
        assert_eq!(
            notchfolk_config(Some("https://peer.example/mcp".into()), None, None).unwrap(),
            ("https://peer.example/mcp".to_string(), None)
        );
        assert_eq!(
            notchfolk_config(None, Some("fixture-token".into()), None).unwrap(),
            (
                "http://127.0.0.1:8765/mcp".to_string(),
                Some("fixture-token".to_string())
            )
        );
        assert!(
            notchfolk_config(
                Some("file:///tmp/x".into()),
                Some("fixture-token".into()),
                None
            )
            .unwrap_err()
            .contains("http or https")
        );
        // Generic forwarding: reads and writes alike pass validation;
        // the downstream server is the authority.
        assert!(validate_notchfolk_tool("list_tasks").is_ok());
        assert!(validate_notchfolk_tool("add_task").is_ok());
        assert!(
            validate_notchfolk_tool("forge_call")
                .unwrap_err()
                .contains("loop blocked")
        );
        assert!(
            validate_notchfolk_tool("forge_read_skill")
                .unwrap_err()
                .contains("loop blocked")
        );
    }

    #[test]
    fn notchfolk_bridge_mock_transport_success_and_handshake() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = requests.clone();
        let responses = vec![
            mock_http_response(
                "200 OK",
                Some("fixture-session"),
                "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n\n",
            ),
            mock_http_response("202 Accepted", None, ""),
            mock_http_response(
                "200 OK",
                None,
                "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"tasks ok\"}],\"isError\":false}}\n\n",
            ),
        ];
        let server = std::thread::spawn(move || {
            for response in responses {
                let mut stream = accept_mock_connection(&listener);
                let request = read_mock_http_request(&mut stream);
                seen.lock().unwrap().push(request);
                std::io::Write::write_all(&mut stream, response.as_bytes()).unwrap();
            }
        });
        let result = notchfolk_call(
            &format!("http://{address}/mcp"),
            Some("fixture-token"),
            "list_tasks",
            &json::obj(vec![]),
            5,
        )
        .unwrap();
        join_mock_server(server);
        assert_eq!(result, "tasks ok");
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests[0].contains("\"method\":\"initialize\""));
        assert!(requests[1].contains("\"method\":\"notifications/initialized\""));
        assert!(requests[2].contains("\"method\":\"tools/call\""));
        assert!(
            requests[2]
                .to_ascii_lowercase()
                .contains("mcp-session-id: fixture-session")
        );
        assert!(
            requests
                .iter()
                .all(|request| request.contains("Authorization: Bearer fixture-token")),
            "token must ride every request: {requests:?}"
        );
    }

    #[test]
    fn notchfolk_bridge_keyless_loopback_sends_no_authorization() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = requests.clone();
        let responses = vec![
            mock_http_response(
                "200 OK",
                Some("fixture-session"),
                "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n\n",
            ),
            mock_http_response("202 Accepted", None, ""),
            mock_http_response(
                "200 OK",
                None,
                "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"tasks ok\"}],\"isError\":false}}\n\n",
            ),
        ];
        let server = std::thread::spawn(move || {
            for response in responses {
                let mut stream = accept_mock_connection(&listener);
                let request = read_mock_http_request(&mut stream);
                seen.lock().unwrap().push(request);
                std::io::Write::write_all(&mut stream, response.as_bytes()).unwrap();
            }
        });
        let result = notchfolk_call(
            &format!("http://{address}/mcp"),
            None,
            "list_tasks",
            &json::obj(vec![]),
            5,
        )
        .unwrap();
        join_mock_server(server);
        assert_eq!(result, "tasks ok");
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(
            requests
                .iter()
                .all(|request| !request.to_ascii_lowercase().contains("authorization:")),
            "keyless loopback must send no Authorization header: {requests:?}"
        );
    }

    #[test]
    fn notchfolk_bridge_maps_upstream_error_and_unreachable_transport() {
        let response = json::parse(
            "{\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"permission denied\"}],\"isError\":true}}",
        )
        .unwrap();
        assert_eq!(
            notchfolk_tool_text(&response).unwrap_err(),
            "Notchfolk tool error: permission denied"
        );

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let error = notchfolk_call(
            &format!("http://{address}/mcp"),
            Some("fixture-token"),
            "list_tasks",
            &json::obj(vec![]),
            2,
        )
        .unwrap_err();
        assert!(error.contains("unreachable"), "{error}");
    }

    #[test]
    fn notchfolk_bridge_timeout_is_bounded_and_plain() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let mut stream = accept_mock_connection(&listener);
            let _ = read_mock_http_request(&mut stream);
            std::thread::sleep(std::time::Duration::from_secs(2));
        });
        let error = notchfolk_call(
            &format!("http://{address}/mcp"),
            Some("fixture-token"),
            "list_tasks",
            &json::obj(vec![]),
            1,
        )
        .unwrap_err();
        join_mock_server(server);
        assert!(error.contains("unreachable"), "{error}");
        assert!(error.to_ascii_lowercase().contains("timed out"), "{error}");
    }

    #[test]
    fn notchfolk_bridge_maps_non_2xx_peer_response() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let responses = vec![
            mock_http_response(
                "200 OK",
                Some("fixture-session"),
                "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n\n",
            ),
            mock_http_response("202 Accepted", None, ""),
            mock_http_response("500 Internal Server Error", None, "peer exploded"),
        ];
        let server = std::thread::spawn(move || {
            for response in responses {
                let mut stream = accept_mock_connection(&listener);
                let _ = read_mock_http_request(&mut stream);
                std::io::Write::write_all(&mut stream, response.as_bytes()).unwrap();
            }
        });
        let error = notchfolk_call(
            &format!("http://{address}/mcp"),
            Some("fixture-token"),
            "list_tasks",
            &json::obj(vec![]),
            5,
        )
        .unwrap_err();
        join_mock_server(server);
        assert!(error.contains("returned HTTP 500"), "{error}");
        assert!(error.contains("peer exploded"), "{error}");
        assert!(!error.contains("fixture-token"), "{error}");
    }

    #[test]
    fn notchfolk_bridge_rejects_oversized_peer_response() {
        // One byte over the 1 MiB cap, declared up front so curl's
        // --max-filesize refuses the body instead of buffering it.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let oversized = "x".repeat(1_048_577);
        let response = mock_http_response("200 OK", Some("fixture-session"), &oversized);
        let server = std::thread::spawn(move || {
            let mut stream = accept_mock_connection(&listener);
            let _ = read_mock_http_request(&mut stream);
            // curl may stop reading once the cap trips; a broken pipe
            // on the mock side is the cap working, not a test failure.
            let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
        });
        let error = notchfolk_call(
            &format!("http://{address}/mcp"),
            Some("fixture-token"),
            "list_tasks",
            &json::obj(vec![]),
            5,
        )
        .unwrap_err();
        join_mock_server(server);
        assert!(error.contains("response is larger than 1 MiB"), "{error}");
        assert!(!error.contains("fixture-token"), "{error}");
    }

    #[test]
    fn diagnostics_detection_follows_markers_and_extensions() {
        let dir = scratch_dir("diagnostics-detect");
        std::fs::write(dir.join("Cargo.toml"), "[package]\n").unwrap();
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        // A Rust file under a Cargo.toml detects cargo check, when
        // cargo is installed (it is wherever this test suite builds).
        if crate::platform::find_on_path("cargo").is_some() {
            let diag = detect_diagnostics(&src.join("lib.rs")).expect("cargo project");
            assert_eq!(diag.label, "cargo check");
            assert_eq!(diag.dir, dir);
        }
        // Non-source files never trigger a checker.
        assert!(detect_diagnostics(&dir.join("README.md")).is_none());
        // A Python file with no pyproject.toml nearby detects nothing.
        assert!(detect_diagnostics(&dir.join("tool.py")).is_none());
        // Disabled or undetected diagnostics append nothing.
        assert_eq!(diagnostics_summary(&[src.join("lib.rs")], false), "");
        assert_eq!(diagnostics_summary(&[dir.join("README.md")], true), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn diagnostics_format_is_short_and_capped() {
        assert_eq!(
            format_diagnostics("cargo check", true, ""),
            "\ndiagnostics (cargo check): 0 errors"
        );
        let mut many = String::new();
        for i in 0..15 {
            many.push_str(&format!("src/lib.rs:{i}:1: error[E0001]: broken {i}\n"));
        }
        let out = format_diagnostics("cargo check", false, &many);
        assert!(out.contains("errors found"), "{out}");
        assert!(out.contains("... (5 more lines)"), "{out}");
        assert_eq!(out.trim_start().lines().count(), 12, "{out}");
        // Ruff violations carry no "error" word; the summary line
        // must not hide the violation locations.
        let ruff = "tool.py:1:8: F401 `os` imported but unused\nFound 1 error.\n";
        let out = format_diagnostics("ruff check", false, ruff);
        assert!(out.contains("F401"), "{out}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn detached_write_treats_a_still_running_helper_as_success() {
        // `sleep` stands in for wl-copy serving the selection: it
        // does not exit, and on Linux that is success, not a hang.
        let attempts = vec![("sleep", vec!["5".to_string()])];
        assert!(run_first_detached(&attempts, None).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn detached_write_falls_through_a_failing_helper() {
        let attempts = vec![("false", vec![]), ("true", vec![])];
        assert!(run_first_detached(&attempts, None).is_ok());
        let attempts = vec![("false", vec![])];
        assert!(run_first_detached(&attempts, None).is_err());
    }

    #[test]
    fn strips_a_base_pasted_as_the_full_endpoint() {
        assert_eq!(
            strip_endpoint("https://host/v1/images/generations", "images/generations"),
            "https://host/v1"
        );
        assert_eq!(
            strip_endpoint("https://host/v1/images/generations/", "images/generations"),
            "https://host/v1"
        );
        assert_eq!(
            strip_endpoint("https://host/v1/videos", "videos"),
            "https://host/v1"
        );
        // A bare base, a base that only half-matches, and a base that is
        // nothing but the endpoint path all survive unchanged.
        assert_eq!(
            strip_endpoint("https://host/v1/", "images/generations"),
            "https://host/v1"
        );
        assert_eq!(
            strip_endpoint("https://host/v1/videos/other", "videos"),
            "https://host/v1/videos/other"
        );
        assert_eq!(
            strip_endpoint("/images/generations", "images/generations"),
            "/images/generations"
        );
    }

    #[test]
    fn parses_quoted_frontmatter() {
        let md = "---\nname: using-forge-anything\ndescription: \"Use when starting any conversation.\"\n---\n\n# Using Forge Anything\n";
        assert_eq!(
            parse_frontmatter(md),
            (
                Some("using-forge-anything".to_string()),
                Some("Use when starting any conversation.".to_string())
            )
        );
    }

    #[test]
    fn parses_folded_block_description() {
        let md = "---\nname: release\ndescription: >\n  Coordinate a full release across engineering,\n  npm, and GitHub.\n---\nbody\n";
        assert_eq!(
            parse_frontmatter(md),
            (
                Some("release".to_string()),
                Some("Coordinate a full release across engineering, npm, and GitHub.".to_string())
            )
        );
    }

    #[test]
    fn skill_body_skips_frontmatter() {
        let md = "---\nname: release\ndescription: Coordinate a release.\n---\n\n# Release\n\nBody line here.\n";
        assert_eq!(skill_body(md), "\n# Release\n\nBody line here.\n");
        assert_eq!(
            skill_body("no frontmatter\nbody\n"),
            "no frontmatter\nbody\n"
        );
        assert_eq!(
            skill_body("---\nname: x\nno closing fence\n"),
            "---\nname: x\nno closing fence\n"
        );
    }

    #[test]
    fn rejects_path_like_names() {
        assert!(clean_name("../forge", "skill").is_err());
        assert!(clean_name("a/b", "skill").is_err());
        assert!(clean_name("", "skill").is_err());
        assert_eq!(clean_name("plan.md", "command").unwrap(), "plan");
        assert_eq!(clean_name("plan", "command").unwrap(), "plan");
    }

    #[test]
    fn tools_list_has_all_tools() {
        let list = tools_list();
        let Json::Arr(tools) = &list else {
            panic!("tools/list must be an array");
        };
        assert_eq!(tools.len(), TOOL_NAMES.len());
        let names: Vec<&str> = tools
            .iter()
            .filter_map(|t| t.get("name"))
            .filter_map(Json::as_str)
            .collect();
        assert_eq!(names.as_slice(), TOOL_NAMES);
    }

    #[test]
    fn blender_plan_and_mobbin_config() {
        let bin = Path::new("/usr/bin/blender");
        let argv = plan_blender_run(bin, None, None, Some("import bpy")).unwrap();
        assert_eq!(
            argv,
            vec!["/usr/bin/blender", "-b", "--python-expr", "import bpy"]
        );
        assert!(plan_blender_run(bin, None, None, None).is_err());
        assert!(plan_blender_run(bin, Some("/nope.blend"), None, Some("x")).is_err());
        assert!(plan_blender_run(bin, None, Some("/nope.py"), None).is_err());
        let config = mobbin_client_config();
        assert!(config.contains("https://api.mobbin.com/mcp"));
        assert!(config.contains("claude mcp add --transport http mobbin"));
        let colab = colab_client_config();
        assert!(colab.contains("git+https://github.com/googlecolab/colab-mcp"));
        assert!(colab.contains("never guaranteed"));
        assert_eq!(
            tool_annotations("mobbin").get("readOnlyHint"),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            tool_annotations("blender").get("destructiveHint"),
            Some(&Json::Bool(true))
        );
    }

    #[test]
    fn blender_socket_roundtrip_against_fake_addon() {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut stream = accept_mock_connection(&listener);
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap();
            let request = String::from_utf8_lossy(&buf[..n]).into_owned();
            assert!(request.contains("\"type\":\"ping\""), "{request}");
            stream
                .write_all(br#"{"status":"success","result":{"pong":true}}"#)
                .unwrap();
        });
        let reply = blender_socket_call("127.0.0.1", port, "ping", None, 5).unwrap();
        assert!(reply.contains("pong"), "{reply}");
        join_mock_server(server);
    }

    #[test]
    fn search_parsers_read_each_engine() {
        let brave = r#"<div class="result-wrapper"><a href="/go/v1/token"><cite class="x"><!--[0-->https://<!--]-->github.com <span>› galyarderlabs  › forge-anything</span></cite><div class="title search-snippet-title line-clamp-1" title="GitHub - galyarderlabs/forge-anything">GitHub - galyarderlabs/forge-anything</div></a></div>"#;
        assert_eq!(
            parse_brave_results(brave),
            vec![
                "GitHub - galyarderlabs/forge-anything — https://github.com/galyarderlabs/forge-anything"
                    .to_string()
            ]
        );
        // u=a1 + base64("https://example.com/page")
        let bing = r#"<h2><a target="_blank" href="https://www.bing.com/ck/a?!&amp;&amp;p=abc&amp;u=a1aHR0cHM6Ly9leGFtcGxlLmNvbS9wYWdl&amp;ntb=1" h="ID=SERP,1">Example <strong>Page</strong></a></h2>"#;
        assert_eq!(
            parse_bing_results(bing),
            vec!["Example Page — https://example.com/page".to_string()]
        );
        assert!(parse_brave_results("<html>captcha</html>").is_empty());
        assert!(parse_bing_results("<html>nothing</html>").is_empty());
    }

    #[test]
    fn web_endpoint_responses_parse_tolerantly() {
        assert_eq!(
            parse_search_response(
                r#"{"results":[{"title":"A","url":"https://a.example"},{"name":"B","link":"https://b.example"}]}"#
            ),
            vec![
                "A — https://a.example".to_string(),
                "B — https://b.example".to_string()
            ]
        );
        assert_eq!(
            parse_search_response(r#"[{"title":"A","url":"https://a.example"}]"#),
            vec!["A — https://a.example".to_string()]
        );
        assert_eq!(
            parse_search_response("plain line one\nplain line two"),
            vec!["plain line one".to_string(), "plain line two".to_string()]
        );
        assert!(parse_search_response(r#"{"error":"nope"}"#).is_empty());
        assert_eq!(
            parse_fetch_response(r##"{"data":{"markdown":"# Hi"}}"##),
            Some("# Hi".to_string())
        );
        assert_eq!(
            parse_fetch_response(r#"{"content":"body"}"#),
            Some("body".to_string())
        );
        // Gateways that wrap the extraction, at the top level and
        // under `data`: {"content": {"format": "markdown", "text": ...}}.
        assert_eq!(
            parse_fetch_response(r##"{"content":{"format":"markdown","text":"# Wrapped"}}"##),
            Some("# Wrapped".to_string())
        );
        assert_eq!(
            parse_fetch_response(
                r##"{"data":{"content":{"format":"markdown","text":"# Nested"}}}"##
            ),
            Some("# Nested".to_string())
        );
        assert_eq!(
            parse_fetch_response("raw text"),
            Some("raw text".to_string())
        );
        assert_eq!(parse_fetch_response(r#"{"error":"nope"}"#), None);
    }

    #[test]
    fn tools_carry_permission_annotations() {
        // Clients categorize permissions from annotations: reads must
        // say read-only, mutations must not, destructive tools must
        // say so. Without these every client treats all 65 tools as
        // writes and asks on every call.
        let list = tools_list();
        let Json::Arr(tools) = &list else {
            panic!("tools/list must be an array");
        };
        let hint = |name: &str, key: &str| -> bool {
            tools
                .iter()
                .find(|t| t.get("name").and_then(Json::as_str) == Some(name))
                .and_then(|t| t.get("annotations"))
                .and_then(|a| a.get(key))
                .and_then(Json::as_bool)
                .unwrap_or_else(|| panic!("{name} carries {key}"))
        };
        for tool in tools {
            let name = tool.get("name").and_then(Json::as_str).unwrap_or("?");
            for key in [
                "readOnlyHint",
                "destructiveHint",
                "idempotentHint",
                "openWorldHint",
            ] {
                hint(name, key);
            }
        }
        assert!(hint("read", "readOnlyHint"));
        assert!(hint("list_skills", "readOnlyHint"));
        assert!(hint("artcraft-list", "readOnlyHint"));
        assert!(!hint("write", "readOnlyHint"));
        assert!(!hint("write", "destructiveHint"));
        assert!(!hint("memory", "readOnlyHint"));
        assert!(hint("shell", "destructiveHint"));
        assert!(hint("execute", "destructiveHint"));
        assert!(hint("artcraft-call", "destructiveHint"));
        assert!(hint("video-render", "destructiveHint"));
        assert!(!hint("video-render", "readOnlyHint"));
        assert!(hint("webfetch", "openWorldHint"));
        // browser-close ends the session; it must never ride the
        // read-only auto-allow mapping.
        assert!(!hint("browser-close", "readOnlyHint"));
        assert!(hint("browser-close", "destructiveHint"));
        assert!(!hint("read", "openWorldHint"));
    }

    #[test]
    fn video_render_plan_detects_engines_and_errors_plainly() {
        // Neither engine anywhere: plain-words install guidance.
        // (PATH may carry a real remotion/hyperframes on some
        // machines; only assert the error when neither is present.)
        let empty = scratch_dir("video-empty");
        if crate::platform::find_on_path("remotion").is_none()
            && crate::platform::find_on_path("hyperframes").is_none()
        {
            let err = plan_video_render(&empty, None, Some("Main"), None, None).unwrap_err();
            assert!(err.contains("no engine is available"), "{err}");
            assert!(err.contains("bloodmotion"), "{err}");
            assert!(err.contains("npm install"), "{err}");
        }
        // Unknown engine and missing project are plain errors.
        let err = plan_video_render(&empty, Some("ffmpeg"), None, None, None).unwrap_err();
        assert!(err.contains("unknown engine"), "{err}");
        let err = plan_video_render(
            Path::new("/nonexistent-forge-video-project"),
            None,
            None,
            None,
            None,
        )
        .unwrap_err();
        assert!(err.contains("not a directory"), "{err}");

        // Remotion project with a local CLI: argv shape and default
        // output under out/.
        let remotion = scratch_dir("video-remotion");
        std::fs::write(
            remotion.join("package.json"),
            "{\"dependencies\":{\"remotion\":\"4.0.0\",\"@remotion/cli\":\"4.0.0\"}}",
        )
        .unwrap();
        let bin = remotion.join("node_modules").join(".bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("remotion"), "#!/bin/sh\n").unwrap();
        let plan =
            plan_video_render(&remotion, None, Some("Main"), Some("src/index.ts"), None).unwrap();
        assert_eq!(plan.engine_name, "Remotion");
        assert_eq!(
            &plan.argv[1..],
            [
                "render",
                "src/index.ts",
                "Main",
                plan.output.to_str().unwrap()
            ]
        );
        assert!(plan.output.ends_with("out/video.mp4"));
        // Remotion without a composition id is a plain error.
        let err = plan_video_render(&remotion, None, None, None, None).unwrap_err();
        assert!(err.contains("composition id"), "{err}");

        // HyperFrames project: -c composition file, -o output.
        let hyper = scratch_dir("video-hyperframes");
        std::fs::write(
            hyper.join("package.json"),
            "{\"dependencies\":{\"hyperframes\":\"0.9.0\"}}",
        )
        .unwrap();
        let bin = hyper.join("node_modules").join(".bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("hyperframes"), "#!/bin/sh\n").unwrap();
        let plan = plan_video_render(
            &hyper,
            None,
            Some("intro.html"),
            None,
            Some("renders/final.mp4"),
        )
        .unwrap();
        assert_eq!(plan.engine_name, "HyperFrames");
        assert_eq!(
            &plan.argv[1..],
            [
                "render",
                "-c",
                "intro.html",
                "-o",
                plan.output.to_str().unwrap()
            ]
        );
        assert!(plan.output.ends_with("renders/final.mp4"));

        // Both declared: auto refuses, explicit engine chooses.
        std::fs::write(
            hyper.join("package.json"),
            "{\"dependencies\":{\"hyperframes\":\"0.9.0\",\"remotion\":\"4.0.0\"}}",
        )
        .unwrap();
        let err = plan_video_render(&hyper, None, None, None, None).unwrap_err();
        assert!(err.contains("both"), "{err}");
        let plan = plan_video_render(&hyper, Some("hyperframes"), None, None, None).unwrap();
        assert_eq!(plan.engine_name, "HyperFrames");

        // bloodmotion: an injected binary prefix and an HTML
        // composition folder with no declared Node engine picks the
        // native binary; argv is render <project> -o <output>.
        let bm = Some(vec!["/fake/bloodmotion".to_string()]);
        let film = scratch_dir("video-bloodmotion-film");
        std::fs::write(
            film.join("index.html"),
            "<div id=\"root\" data-composition-id=\"main\" data-duration=\"3\"></div>",
        )
        .unwrap();
        let plan = plan_video_render_with(&film, None, None, None, None, bm.clone()).unwrap();
        assert_eq!(plan.engine_name, "bloodmotion");
        assert_eq!(
            &plan.argv[1..],
            [
                "render",
                film.to_str().unwrap(),
                "-o",
                plan.output.to_str().unwrap(),
                "--quality",
                "high"
            ]
        );
        // composition/entry are plain misuse errors for bloodmotion.
        let err = plan_video_render_with(
            &film,
            Some("bloodmotion"),
            Some("main"),
            None,
            None,
            bm.clone(),
        )
        .unwrap_err();
        assert!(err.contains("neither composition nor entry"), "{err}");
        // A declared HyperFrames dependency still wins auto-detection
        // over the installed bloodmotion binary.
        std::fs::write(
            film.join("package.json"),
            "{\"dependencies\":{\"hyperframes\":\"0.9.0\"}}",
        )
        .unwrap();
        let bin = film.join("node_modules").join(".bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("hyperframes"), "#!/bin/sh\n").unwrap();
        let plan = plan_video_render_with(&film, None, None, None, None, bm).unwrap();
        assert_eq!(plan.engine_name, "HyperFrames");
    }

    #[test]
    fn firefox_ready_states_accept_loaded_pages() {
        assert!(firefox_ready("domcontentloaded", "interactive"));
        assert!(firefox_ready("domcontentloaded", "complete"));
        assert!(!firefox_ready("domcontentloaded", "loading"));
        assert!(!firefox_ready("load", "interactive"));
        assert!(firefox_ready("load", "complete"));
        assert!(firefox_ready("networkidle", "complete"));
        // The live defect: github.com visibly loaded, readyState
        // interactive, BiDi navigate never answered. That counts.
        assert!(firefox_loaded_enough(
            "interactive",
            "https://github.com/galyarderlabs/forge-anything"
        ));
        assert!(!firefox_loaded_enough("loading", "https://github.com/"));
        assert!(!firefox_loaded_enough("interactive", "about:blank"));
        assert!(!firefox_loaded_enough("", ""));
    }

    #[test]
    fn artcraft_registry_has_all_seventeen_apps() {
        // The map (`forge-artcraft-apps-map.md`) lists seventeen
        // Crafting Apps, all with a confirmed MCP server. The
        // registry is the code form of that map.
        assert_eq!(TOOL_NAMES.len(), 72);
        assert_eq!(ARTCRAFT_APPS.len(), 17);
        let mut slugs: Vec<&str> = ARTCRAFT_APPS.iter().map(|a| a.slug).collect();
        slugs.sort_unstable();
        assert_eq!(
            slugs,
            vec![
                "anicraft",
                "cadcraft",
                "craft-anything",
                "deckcraft",
                "designcraft",
                "effectcraft",
                "figcraft",
                "filmcraft",
                "gridcraft",
                "lightcraft",
                "materialcraft",
                "pdfcraft",
                "photocraft",
                "soundcraft",
                "texturecraft",
                "vectorcraft",
                "wordcraft",
            ]
        );
        assert!(artcraft_app("wordcraft").is_some());
        assert!(artcraft_app("figcraft").is_some());
        assert!(artcraft_app("not-an-app").is_none());
    }

    #[test]
    fn artcraft_server_argv_per_app() {
        let wordcraft = artcraft_app("wordcraft").unwrap();
        assert!(wordcraft.headless_args.is_empty());
        assert!(wordcraft.attach_args.is_none());
        // WordCraft needs both roots for a headless server.
        assert_eq!(
            artcraft_root_argv(wordcraft, "/work/project"),
            vec![
                "--automation-read-root",
                "/work/project",
                "--automation-write-root",
                "/work/project",
            ]
        );
        let figcraft = artcraft_app("figcraft").unwrap();
        assert_eq!(figcraft.attach_args, Some(&["--attach", "7979"][..]));
        let gridcraft = artcraft_app("gridcraft").unwrap();
        assert_eq!(gridcraft.headless_args, &["--headless"][..]);
        // Bare `mcp` drives the open window.
        assert_eq!(gridcraft.attach_args, Some(&[][..]));
        let designcraft = artcraft_app("designcraft").unwrap();
        assert_eq!(designcraft.headless_args, &["--headless"][..]);
        assert_eq!(designcraft.attach_args, Some(&[][..]));
        let lightcraft = artcraft_app("lightcraft").unwrap();
        assert_eq!(
            lightcraft.attach_args,
            Some(&["--connect", "127.0.0.1:7980"][..])
        );
        // LightCraft takes the directory as a positional argument.
        assert_eq!(
            artcraft_root_argv(lightcraft, "/work/shoot"),
            vec!["/work/shoot"]
        );
        let pdfcraft = artcraft_app("pdfcraft").unwrap();
        assert_eq!(
            artcraft_root_argv(pdfcraft, "/work/pdfs"),
            vec!["--root", "/work/pdfs"]
        );
        let texturecraft = artcraft_app("texturecraft").unwrap();
        assert_eq!(
            artcraft_root_argv(texturecraft, "/work/project"),
            vec![
                "--read-root",
                "/work/project",
                "--write-root",
                "/work/project",
            ]
        );
        let filmcraft = artcraft_app("filmcraft").unwrap();
        assert!(filmcraft.attach_args.is_none());
        assert!(artcraft_root_argv(filmcraft, "/work").is_empty());
        // FigCraft confines through the automation roots: this is the
        // exact argv the FigCraft export that landed in $HOME ran with.
        let figcraft = artcraft_app("figcraft").unwrap();
        assert_eq!(
            artcraft_root_argv(figcraft, "/work/fig"),
            vec![
                "--automation-read-root",
                "/work/fig",
                "--automation-write-root",
                "/work/fig",
            ]
        );
    }

    #[test]
    fn default_artcraft_root_is_the_forge_workdir() {
        // The production default reads $HOME, so the test drives the
        // split-out helper with a scratch dir instead of touching the
        // real home.
        let scratch =
            std::env::temp_dir().join(format!("forge-artcraft-root-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        let root = default_artcraft_root_for(&scratch.join("forge-anything"));
        assert!(root.ends_with("forge-anything"), "{root}");
        assert!(Path::new(&root).is_dir(), "{root}");
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn workdir_fallback_only_when_no_repo_scope() {
        // No repo: the server moves to the workdir instead of running
        // loose in the launch directory. The decision is tested
        // through the split-out helper with a scratch dir, so the test
        // never reads the real $HOME.
        let scratch = PathBuf::from("/work/forge-anything");
        assert_eq!(workdir_fallback_for(&None, &scratch), Some(scratch.clone()));
        // A found repo keeps its own directory.
        assert_eq!(
            workdir_fallback_for(&Some(PathBuf::from("/work/project")), &scratch),
            None
        );
    }

    #[test]
    fn base64_round_trips() {
        for bytes in [
            &b""[..],
            b"f",
            b"fo",
            b"foo",
            b"foobar",
            b"\x89PNG\r\n\x1a\n",
        ] {
            let encoded = base64_encode(bytes);
            assert_eq!(base64_decode(&encoded).unwrap(), bytes);
        }
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"f"), "Zg==");
    }

    #[test]
    fn xpath_literal_quotes_strings() {
        assert_eq!(xpath_literal("plain"), "'plain'");
        assert_eq!(xpath_literal("it's"), "\"it's\"");
        assert_eq!(xpath_literal("say \"hi\""), "'say \"hi\"'");
        assert_eq!(
            xpath_literal("it's \"quoted\""),
            "concat('it', \"'\", 's \"quoted\"')"
        );
    }

    #[test]
    fn issue_frontmatter_round_trip() {
        let text = "---\nid: 1\ntitle: Fix the hero video\nstatus: open\ncreated: 2026-12-03\nupdated: 2026-12-03\n---\n\nThe hero video downloads twice.\n\n## Comments\n\n- 2026-12-03: reproduced on mobile.\n";
        let parts = parse_issue(text).expect("parses an issue file");
        assert_eq!(issue_fm_value(&parts.fm, "id"), Some("1"));
        assert_eq!(
            issue_fm_value(&parts.fm, "title"),
            Some("Fix the hero video")
        );
        assert_eq!(issue_fm_value(&parts.fm, "status"), Some("open"));
        assert_eq!(parts.body, "The hero video downloads twice.");
        assert_eq!(
            parts.comments,
            vec!["- 2026-12-03: reproduced on mobile.".to_string()]
        );
        assert_eq!(render_issue(&parts), text);
    }

    #[test]
    fn issue_body_may_contain_a_comments_heading() {
        // The body is free-form markdown: a `## Comments` heading in
        // the body must stay body. The tool's own comments section is
        // the LAST such heading.
        let text = "---\nid: 2\ntitle: Notes\nstatus: open\ncreated: 2026-12-03\nupdated: 2026-12-03\n---\n\nSee the thread.\n\n## Comments\n\nThe old thread lives here.\n\n## Comments\n\n- 2026-12-03: tracked.\n";
        let parts = parse_issue(text).expect("parses an issue file");
        assert!(parts.body.contains("## Comments"), "{}", parts.body);
        assert!(
            parts.body.contains("The old thread lives here."),
            "{}",
            parts.body
        );
        assert_eq!(parts.comments, vec!["- 2026-12-03: tracked.".to_string()]);
        assert_eq!(render_issue(&parts), text);
    }

    #[test]
    fn issue_blank_lines_between_comments_survive_a_round_trip() {
        let text = "---\nid: 3\ntitle: Spaced\nstatus: open\ncreated: 2026-12-03\nupdated: 2026-12-03\n---\n\nBody.\n\n## Comments\n\n- 2026-12-03: first.\n\n- 2026-12-03: second.\n";
        let parts = parse_issue(text).expect("parses an issue file");
        assert_eq!(
            parts.comments,
            vec![
                "- 2026-12-03: first.".to_string(),
                "".to_string(),
                "- 2026-12-03: second.".to_string(),
            ]
        );
        assert_eq!(render_issue(&parts), text);
    }

    #[test]
    fn issue_file_without_comments_has_no_comment_lines() {
        let text = "---\nid: 2\ntitle: Second\nstatus: blocked\ncreated: 2026-12-03\nupdated: 2026-12-03\n---\n\nBody only.\n";
        let parts = parse_issue(text).expect("parses an issue without comments");
        assert!(parts.comments.is_empty());
        assert_eq!(parts.body, "Body only.");
        assert!(parse_issue("no frontmatter here").is_none());
        assert!(parse_issue("---\ntitle: x\n").is_none());
    }

    #[test]
    fn issue_id_accepts_integer_and_padded_string() {
        let from_int = json::obj(vec![("id", Json::Num(3.0))]);
        assert_eq!(arg_issue_id(&from_int), Some(3));
        let from_str = json::obj(vec![("id", Json::Str("001".to_string()))]);
        assert_eq!(arg_issue_id(&from_str), Some(1));
        let bad = json::obj(vec![("id", Json::Str("abc".to_string()))]);
        assert_eq!(arg_issue_id(&bad), None);
        let missing = json::obj(vec![]);
        assert_eq!(arg_issue_id(&missing), None);
    }

    #[test]
    fn issue_statuses_are_the_four_values() {
        assert_eq!(ISSUE_STATUSES, ["open", "in-progress", "blocked", "closed"]);
        assert!(ISSUE_STATUSES.contains(&"closed"));
        assert!(!ISSUE_STATUSES.contains(&"wontfix"));
    }

    #[test]
    fn parses_duckduckgo_results() {
        let html = r#"<div class="result"><a class="result__a" href="https://example.com/one">First &amp; result</a></div><div class="result"><a class="result__a" href="https://example.com/two">Second result</a></div>"#;
        assert_eq!(
            parse_ddg_results(html),
            vec![
                "First & result — https://example.com/one".to_string(),
                "Second result — https://example.com/two".to_string(),
            ]
        );
        assert!(parse_ddg_results("no results here").is_empty());
    }
}
