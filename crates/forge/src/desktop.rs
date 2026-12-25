//! `/desktop`: the machine's own desktop, live in a browser.
//!
//! Forge installed on a VPS (Xfce/X11 is the common case), a Windows
//! box, or a Mac serves its desktop at `/desktop` on the same HTTP
//! server and domain as `/mcp` — through the Cloudflare Tunnel that
//! already exists, no second domain. Opening it asks for the desktop
//! key, a secret separate from the MCP bearer token: the MCP token is
//! for agents, the desktop key is for the human, and either can be
//! revoked without breaking the other. No desktop key configured
//! means the endpoint is disabled entirely (404), never open.
//!
//! After login the browser polls `/desktop/frame` for JPEG/PNG frames
//! and posts mouse/keyboard events to `/desktop/input`. Capture and
//! input shell out to the platform's own tools, the same approach as
//! the `desktop-screenshot` MCP tool:
//!
//! - Linux X11 (Xfce, KDE/X11, Cinnamon, MATE, ...): capture via
//!   `import`/`scrot`/`ffmpeg -f x11grab`, input via `xdotool`.
//! - Linux Wayland: capture via `grim` (wlroots) or `spectacle`
//!   (KDE); input via `ydotool` when present. GNOME Wayland blocks
//!   both for other apps, so there Forge goes through the
//!   xdg-desktop-portal ScreenCast + RemoteDesktop interfaces: the
//!   user approves the portal dialog on the machine once, frames
//!   stream over PipeWire, and input goes through the portal's
//!   Notify* methods. A restore token is persisted (0600) so later
//!   sessions can skip the dialog where the portal supports it.
//! - macOS: capture via `screencapture`, input via `cliclick` when
//!   present, else AppleScript keystrokes for typing/keys.
//! - Windows: capture and input via PowerShell (System.Drawing /
//!   user32), no extra install.
//!
//! Security, because the tunnel domain is internet-reachable: the key
//! is compared in constant time, login attempts are rate-limited,
//! the session cookie is HttpOnly + SameSite=Strict, sessions expire,
//! and every login (ok or failed), logout, and input batch is written
//! to the audit log (`~/forge-anything/logs/desktop.log` and stderr).
//! The key itself is never logged.

use crate::config;
use crate::json::{self, Json};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Session lifetime after a successful login.
const SESSION_TTL: Duration = Duration::from_secs(12 * 60 * 60);
/// Failed logins allowed per peer inside the window before 429s.
const MAX_LOGIN_FAILURES: usize = 10;
const LOGIN_WINDOW: Duration = Duration::from_secs(5 * 60);

/// Live desktop sessions and login-failure bookkeeping. One instance
/// per HTTP server, shared across connection threads.
pub struct DesktopState {
    sessions: Mutex<HashMap<String, (Instant, Instant)>>,
    failures: Mutex<HashMap<String, Vec<Instant>>>,
    portal: Mutex<Option<PortalHelper>>,
    portal_error: Mutex<Option<(Instant, String)>>,
}

impl DesktopState {
    pub fn new() -> Self {
        DesktopState {
            sessions: Mutex::new(HashMap::new()),
            failures: Mutex::new(HashMap::new()),
            portal: Mutex::new(None),
            portal_error: Mutex::new(None),
        }
    }

    fn create_session(&self) -> String {
        let id = crate::token::random_hex(32);
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        sessions.retain(|_, (expiry, _)| *expiry > now);
        sessions.insert(id.clone(), (now + SESSION_TTL, now));
        id
    }

    fn session_valid(&self, id: &str) -> bool {
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        match sessions.get(id) {
            Some((expiry, _)) if *expiry > Instant::now() => true,
            Some(_) => {
                sessions.remove(id);
                false
            }
            None => false,
        }
    }

    #[cfg(test)]
    fn live_sessions(&self) -> usize {
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        sessions.retain(|_, (expiry, _)| *expiry > Instant::now());
        sessions.len()
    }

    /// Mark a session as actively viewing (frame poll or input).
    fn touch_session(&self, id: &str) {
        self.touch_session_at(id, Instant::now());
    }

    fn touch_session_at(&self, id: &str, at: Instant) {
        if let Some((_, seen)) = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(id)
        {
            *seen = at;
        }
    }

    /// Sessions that polled a frame or sent input recently. Logout
    /// gates the portal stop on this, not on live_sessions: every
    /// login mints a 12h session and old ones (other browsers,
    /// earlier tests) stayed "live" for hours, so one viewer's
    /// logout never stopped the GNOME remote session and the
    /// indicator stayed on. A viewer actually watching polls
    /// frames many times a second, so a short window separates
    /// watching from merely not-yet-expired.
    fn active_sessions(&self, window: Duration) -> usize {
        self.active_sessions_at(Instant::now(), window)
    }

    fn active_sessions_at(&self, now: Instant, window: Duration) -> usize {
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        sessions.retain(|_, (expiry, _)| *expiry > now);
        sessions
            .values()
            .filter(|(_, seen)| now.duration_since(*seen) < window)
            .count()
    }

    /// Stop the portal helper gracefully (stdin EOF ->
    /// Session.Close) so GNOME drops the remote-desktop session
    /// and its indicator. Logout must do this: dropping only the
    /// browser session left the GNOME session running.
    fn stop_portal(&self) {
        let helper = self.portal.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(helper) = helper {
            let _ = helper.stop(Duration::from_secs(3));
        }
        *self.portal_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn drop_session(&self, id: &str) {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
    }

    /// True when this peer has burned its login budget.
    fn rate_limited(&self, peer: &str) -> bool {
        let mut failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        let list = failures.entry(peer.to_string()).or_default();
        list.retain(|t| t.elapsed() < LOGIN_WINDOW);
        list.len() >= MAX_LOGIN_FAILURES
    }

    fn record_failure(&self, peer: &str) {
        let mut failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        failures
            .entry(peer.to_string())
            .or_default()
            .push(Instant::now());
    }

    fn clear_failures(&self, peer: &str) {
        self.failures
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(peer);
    }
}

/// The configured desktop key (env beats saved config, like every
/// setting), read fresh per request so `desktop-key rotate` and
/// `revoke` apply without a server restart. Revoking also kills the
/// endpoint for existing sessions on their next request, because
/// every route re-checks that a key is configured.
pub fn configured_key() -> Option<String> {
    config::resolve(&None, config::DESKTOP_KEY_ENV, &config::load())
        .filter(|k| !k.trim().is_empty())
}

/// Constant-time equality (length still leaks, contents do not).
fn keys_equal(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// One audit line: stderr (service log) plus the workdir log file
/// when a home directory exists. Never carries the key or typed text.
pub fn audit(peer: &str, event: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("desktop audit ts={secs} peer={peer} event={event}");
    eprintln!("forge-anything {line}");
    if let Some(home) = std::env::var_os("HOME") {
        let dir = std::path::PathBuf::from(home).join("forge-anything/logs");
        if std::fs::create_dir_all(&dir).is_ok() {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("desktop.log"))
            {
                let _ = writeln!(f, "{line}");
            }
        }
    }
}

/// What one desktop route answered. `body` is bytes so frames ride
/// the same path as HTML/JSON.
pub struct DesktopResponse {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

impl DesktopResponse {
    fn html(status: u16, body: String) -> Self {
        DesktopResponse {
            status,
            content_type: "text/html; charset=utf-8".to_string(),
            body: body.into_bytes(),
            headers: vec![("Cache-Control".to_string(), "no-store".to_string())],
        }
    }

    fn json(status: u16, body: String) -> Self {
        DesktopResponse {
            status,
            content_type: "application/json".to_string(),
            body: body.into_bytes(),
            headers: vec![("Cache-Control".to_string(), "no-store".to_string())],
        }
    }

    fn error(status: u16, message: &str) -> Self {
        Self::json(
            status,
            json::obj(vec![("error", Json::Str(message.to_string()))]).to_string_compact(),
        )
    }
}

/// Route one `/desktop*` request. `cookie` is the raw Cookie header,
/// `peer` the client address for rate limiting and audit.
pub fn handle(
    state: &DesktopState,
    method: &str,
    path: &str,
    cookie: Option<&str>,
    peer: &str,
    body: &[u8],
    if_none_match: Option<&str>,
) -> DesktopResponse {
    let Some(key) = configured_key() else {
        // No key: the endpoint does not exist. Never an open desktop.
        return DesktopResponse::error(
            404,
            "desktop is disabled: no desktop key is configured (run: forge-anything desktop-key create)",
        );
    };
    let session = cookie_session(cookie);
    let authed = session
        .as_deref()
        .map(|s| state.session_valid(s))
        .unwrap_or(false);

    match (method, path) {
        ("GET", "/desktop") | ("GET", "/desktop/") => {
            if authed {
                DesktopResponse::html(200, viewer_page())
            } else {
                DesktopResponse::html(200, login_page(None))
            }
        }
        ("POST", "/desktop/login") => {
            if state.rate_limited(peer) {
                audit(peer, "login_rate_limited");
                return DesktopResponse::html(
                    429,
                    login_page(Some("Too many failed attempts. Wait a few minutes.")),
                );
            }
            let params = crate::oauth::parse_form(&String::from_utf8_lossy(body));
            let given = params
                .iter()
                .find(|(k, _)| k == "key")
                .map(|(_, v)| v.as_str())
                .unwrap_or("");
            if keys_equal(given, &key) {
                state.clear_failures(peer);
                *state.portal_error.lock().unwrap_or_else(|e| e.into_inner()) = None;
                if portal_applies() {
                    let _ = ensure_portal(state);
                }
                let id = state.create_session();
                audit(peer, "login_ok");
                let mut res = DesktopResponse::html(200, viewer_page());
                res.headers.push((
                    "Set-Cookie".to_string(),
                    format!(
                        "forge_desktop={id}; HttpOnly; SameSite=Strict; Path=/desktop; Max-Age={}",
                        SESSION_TTL.as_secs()
                    ),
                ));
                res
            } else {
                state.record_failure(peer);
                audit(peer, "login_failed");
                DesktopResponse::html(401, login_page(Some("Wrong desktop key.")))
            }
        }
        ("POST", "/desktop/logout") => {
            if let Some(id) = &session {
                state.drop_session(id);
            }
            audit(peer, "logout");
            // Last active viewer out ends the GNOME remote
            // session too: logout that only drops the cookie
            // leaves screen sharing running with nobody watching
            // it. Gated on recent activity, not session count:
            // stale 12h sessions from earlier logins blocked the
            // stop and the indicator stayed on after logout.
            if state.active_sessions(Duration::from_secs(15)) == 0 {
                state.stop_portal();
                audit(peer, "portal_stopped_on_logout");
            }
            let mut res = DesktopResponse::html(200, login_page(None));
            res.headers.push((
                "Set-Cookie".to_string(),
                "forge_desktop=; HttpOnly; SameSite=Strict; Path=/desktop; Max-Age=0".to_string(),
            ));
            res
        }
        ("GET", "/desktop/frame") => {
            if !authed {
                return DesktopResponse::error(401, "login required");
            }
            if let Some(id) = &session {
                state.touch_session(id);
            }
            match capture_frame(state, if_none_match) {
                Ok(FrameOutcome::NotModified(etag)) => DesktopResponse {
                    status: 304,
                    content_type: "image/jpeg".to_string(),
                    body: Vec::new(),
                    headers: vec![
                        ("Cache-Control".to_string(), "no-store".to_string()),
                        ("ETag".to_string(), etag),
                    ],
                },
                Ok(FrameOutcome::Frame(bytes, content_type, etag)) => {
                    let mut headers = vec![("Cache-Control".to_string(), "no-store".to_string())];
                    if let Some(etag) = etag {
                        headers.push(("ETag".to_string(), etag));
                    }
                    DesktopResponse {
                        status: 200,
                        content_type: content_type.to_string(),
                        body: bytes,
                        headers,
                    }
                }
                Err(e) => DesktopResponse::error(503, &e),
            }
        }
        ("GET", "/desktop/status") => {
            if !authed {
                return DesktopResponse::error(401, "login required");
            }
            let s = platform_status();
            DesktopResponse::json(200, s.to_string_compact())
        }
        ("POST", "/desktop/input") => {
            if !authed {
                return DesktopResponse::error(401, "login required");
            }
            if let Some(id) = &session {
                state.touch_session(id);
            }
            let text = String::from_utf8_lossy(body);
            match json::parse(&text) {
                Ok(event) => match apply_input(state, &event) {
                    Ok(kind) => {
                        // Moves arrive several times a second;
                        // auditing each one (file open per event)
                        // was measurable input lag and log spam.
                        if kind != "move" {
                            audit(peer, &format!("input_{kind}"));
                        }
                        DesktopResponse::json(200, "{\"ok\":true}".to_string())
                    }
                    Err(e) if e.starts_with("input event needs") => DesktopResponse::error(400, &e),
                    Err(e) => DesktopResponse::error(503, &e),
                },
                Err(e) => DesktopResponse::error(400, &format!("bad input event: {e}")),
            }
        }
        _ => DesktopResponse::error(404, "not found"),
    }
}

fn cookie_session(cookie: Option<&str>) -> Option<String> {
    let cookie = cookie?;
    for part in cookie.split(';') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("forge_desktop=") {
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn login_page(error: Option<&str>) -> String {
    let error_html = match error {
        Some(e) => format!("<p class=\"err\">{e}</p>"),
        None => String::new(),
    };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>Forge Desktop</title><style>\
body{{font-family:system-ui,sans-serif;background:#111;color:#eee;display:flex;\
align-items:center;justify-content:center;min-height:100vh;margin:0}}\
.card{{background:#1c1c1c;padding:2rem;border-radius:12px;width:min(92vw,360px)}}\
input{{width:100%;box-sizing:border-box;padding:.7rem;border-radius:8px;border:1px solid #444;\
background:#000;color:#eee;margin:.8rem 0}}\
button{{width:100%;padding:.7rem;border:0;border-radius:8px;background:#2e7d32;color:#fff;\
font-size:1rem;cursor:pointer}}.err{{color:#ff8a80}}</style></head><body>\
<form class=\"card\" method=\"post\" action=\"/desktop/login\">\
<h1>Forge Desktop</h1><p>Enter the desktop key for this machine.</p>{error_html}\
<input type=\"password\" name=\"key\" autocomplete=\"current-password\" autofocus required>\
<button type=\"submit\">Open desktop</button></form></body></html>"
    )
}

fn viewer_page() -> String {
    // Standard remote control, not a touchscreen: a real mouse moves
    // the cursor absolutely; touch is a trackpad (drag moves the
    // cursor, tap clicks where the cursor is, two-finger tap is
    // right-click, two-finger drag scrolls, press-and-hold drags).
    // Input events go through one ordered queue: down/up fired as
    // parallel fetches can arrive reversed, which eats the click.
    // Coordinates are frame pixels; the portal helper scales them
    // back to stream pixels when frames are downscaled for the wire.
    r##"<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no">
<title>Forge Desktop</title><style>
body{margin:0;background:#000;color:#eee;font-family:system-ui,sans-serif;overscroll-behavior:none}
#bar{display:flex;gap:.5rem;align-items:center;padding:.4rem .7rem;background:#1c1c1c;height:48px;box-sizing:border-box;overflow:hidden}
#bar strong{white-space:nowrap}
#bar button,#controls button{background:#333;color:#eee;border:0;border-radius:6px;padding:.4rem .8rem;cursor:pointer;font-size:.95rem}
/* Controller bar must fit a phone: five nowrap buttons are ~484px
   wide, so on a 390px viewport the centered bar cropped Left and
   Ctrl+Alt+Del off both edges. Cap it to the viewport, wrap to a
   second row, and compact the buttons on narrow screens. */
#controls{position:fixed;left:50%;transform:translateX(-50%);
 bottom:calc(10px + env(safe-area-inset-bottom));z-index:4;display:flex;gap:.4rem;
 flex-wrap:wrap;justify-content:center;box-sizing:border-box;
 width:max-content;max-width:calc(100vw - 16px);
 background:rgba(28,28,28,.88);padding:.4rem;border-radius:22px;
 box-shadow:0 4px 18px rgba(0,0,0,.55);backdrop-filter:blur(6px)}
#controls button{border-radius:999px;padding:.5rem .85rem;white-space:nowrap}
@media (max-width:560px){
 #controls{gap:.3rem;padding:.35rem}
 #controls button{padding:.45rem .6rem;font-size:.85rem}
 #bar{gap:.35rem;padding:.4rem .5rem}
 #bar button{padding:.35rem .55rem;font-size:.85rem;white-space:nowrap}
}
#wrap{position:relative;height:calc(100dvh - 48px);display:flex;align-items:center;justify-content:center;overflow:hidden}
/* The img element itself is sized to the exact displayed frame
   rect (layout() below), never object-fit letterboxed inside a
   full-viewport box: with object-fit the rendered picture offset
   had to be recomputed in JS and any mismatch (bar height, dvh,
   fullscreen) put the overlay cursor off the laptop cursor. */
#screen{display:block;cursor:none;touch-action:none;user-select:none;-webkit-user-select:none}
:fullscreen #wrap{height:100dvh}
:fullscreen #bar{position:fixed;top:0;left:0;right:0;z-index:3;opacity:.9}
#cur{position:absolute;width:18px;height:24px;pointer-events:none;z-index:2;display:none;
 transform-origin:0 0;filter:drop-shadow(0 0 2px #000)}
#msg{color:#ffb74d;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;min-width:0}
#kb{position:fixed;left:0;bottom:0;width:10px;height:10px;opacity:.01;border:0;padding:0}
</style></head><body>
<div id="bar"><strong>Forge Desktop</strong><span id="msg"></span>
<span style="flex:1"></span>
<form method="post" action="/desktop/logout" style="margin:0">
<input type="hidden" name="logout" value="1">
<button type="submit">Log out</button></form></div>
<div id="controls">
<button id="left" title="Left mouse button (hold to drag)">Left</button>
<button id="right" title="Right mouse button">Right</button>
<button id="kbd">Keyboard</button>
<button id="full">Fullscreen</button>
<button id="keys">Ctrl+Alt+Del</button>
</div>
<div id="wrap" title="trackpad: drag moves cursor, tap clicks, two-finger tap right-clicks"><img id="screen" alt="desktop" draggable="false">
<svg id="cur" viewBox="0 0 18 24"><path d="M1 1 L1 20 L6 15 L9 22 L12 21 L9 14 L16 14 Z" fill="#fff" stroke="#000"/></svg></div>
<input id="kb" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false">
<script>
const img=document.getElementById('screen'),wrap=document.getElementById('wrap'),msg=document.getElementById('msg'),
cur=document.getElementById('cur'),kb=document.getElementById('kb');
let url=null,busy=false,lastOk=Date.now(),etag=null;
// Frame dimensions are cached from the last decoded frame and
// never read live from img.naturalWidth: swapping img.src to a new
// blob resets naturalWidth to 0 until decode, and clamping the
// cursor against -1 teleported it to the top-left corner on every
// frame while dragging.
let fw=0,fh=0;
img.addEventListener('load',()=>{if(img.naturalWidth){fw=img.naturalWidth;fh=img.naturalHeight;layout();drawCur();}});
// Size the img to the largest rect of frame aspect that fits the
// wrap, centered by flex. The img box IS the picture: pointer
// mapping is then a plain rect scale with no letterbox offset.
function layout(){if(!fw||!fh)return;const w=wrap.clientWidth,h=wrap.clientHeight;
  const k=Math.min(w/fw,h/fh);
  // Round, not floor both axes: flooring width and height
  // independently distorts the aspect the pointer maps through.
  img.style.width=Math.round(fw*k)+'px';img.style.height=Math.round(fh*k)+'px';}
addEventListener('resize',()=>{layout();drawCur();});
if(window.visualViewport)visualViewport.addEventListener('resize',()=>{layout();drawCur();});
// A hung fetch must never freeze the viewer: every frame request
// times out, busy always resets, and the new frame is decoded
// off-screen before swapping so the picture never blanks. An
// unchanged desktop revalidates with If-None-Match and costs a
// header-only 304 instead of a full JPEG through the tunnel.
async function frame(){
  if(busy)return;busy=true;
  const ctl=new AbortController();
  const timer=setTimeout(()=>ctl.abort(),5000);
  try{
    const headers=etag?{'If-None-Match':etag}:{};
    const r=await fetch('/desktop/frame',{cache:'no-store',headers,signal:ctl.signal});
    if(r.status===401){location.href='/desktop';return;}
    if(r.status===304){msg.textContent='';lastOk=Date.now();return;}
    if(!r.ok){const j=await r.json().catch(()=>({}));msg.textContent=j.error||('frame '+r.status);}
    else{msg.textContent='';lastOk=Date.now();etag=r.headers.get('ETag')||etag;
      const b=await r.blob();const u=URL.createObjectURL(b);
      const old=url;url=u;img.src=u;
      if(old)setTimeout(()=>URL.revokeObjectURL(old),1000);}
  }catch(e){msg.textContent=Date.now()-lastOk>6000?'reconnecting…':'connection lost';}
  finally{clearTimeout(timer);busy=false;}
}
document.addEventListener('visibilitychange',()=>{if(!document.hidden&&!wsOpen)frame();});
// WebSocket first: one connection pushes frames and carries input,
// so neither pays a tunnel round trip per request (measured ~1.4s,
// which was the whole /desktop delay and pointer mismatch). HTTP
// polling/posting remains the fallback when the socket cannot open.
let ws=null,wsOpen=false,wsFails=0;
function connectWs(){
  try{ws=new WebSocket((location.protocol==='https:'?'wss://':'ws://')+location.host+'/desktop/ws');}
  catch(e){wsFails++;return;}
  ws.binaryType='blob';
  ws.onopen=()=>{wsOpen=true;wsFails=0;msg.textContent='';lastOk=Date.now();};
  ws.onmessage=e=>{
    lastOk=Date.now();
    if(typeof e.data==='string'){try{msg.textContent=JSON.parse(e.data).error||'';}catch(_){}return;}
    msg.textContent='';
    const u=URL.createObjectURL(e.data);const old=url;url=u;img.src=u;
    if(old)setTimeout(()=>URL.revokeObjectURL(old),1000);};
  ws.onclose=()=>{wsOpen=false;ws=null;
    if(++wsFails<5)setTimeout(connectWs,1000);};
  ws.onerror=()=>{try{ws.close();}catch(_){}};}
connectWs();
(async()=>{for(;;){const t=Date.now();if(!wsOpen)await frame();
  await new Promise(r=>setTimeout(r,Math.max(0,50-(Date.now()-t))));}})();
// Ordered input pump: one fetch at a time. Moves never queue up:
// while a post is in flight only the latest move is kept, so a slow
// tunnel cannot build a backlog of stale positions the pointer then
// replays seconds late. Clicks/keys keep their order behind it.
let inFlight=false,pendingMove=null,queue=[];
function send(ev){
  if(wsOpen&&ws){try{ws.send(JSON.stringify(ev));return;}catch(e){}}
  if(ev.type==='move'){pendingMove=ev;}
  else{queue.push(ev);}
  pump();
}
async function pump(){
  if(inFlight)return;inFlight=true;
  try{
    for(;;){
      let ev=null;
      if(queue.length&&!pendingMove){ev=queue.shift();}
      else if(pendingMove){ev=pendingMove;pendingMove=null;}
      else if(queue.length){ev=queue.shift();}
      else break;
      await post(ev);
    }
  }finally{inFlight=false;}
}
async function post(ev){const ctl=new AbortController();
  const timer=setTimeout(()=>ctl.abort(),3000);
  try{await fetch('/desktop/input',{method:'POST',signal:ctl.signal,
  headers:{'Content-Type':'application/json'},body:JSON.stringify(ev)});}
  catch(e){}finally{clearTimeout(timer);}}
function view(){const r=img.getBoundingClientRect();
  const s=(fw&&r.width)?fw/r.width:1;
  const sy=(fh&&r.height)?fh/r.height:s;
  return{r,s,sy};}
function pos(e){const v=view();
  return{x:Math.max(0,Math.min(fw-1,Math.floor((e.clientX-v.r.left)*v.s))),
         y:Math.max(0,Math.min(fh-1,Math.floor((e.clientY-v.r.top)*v.sy)))};}
// Cursor in frame pixels; starts center, drawn as an overlay because
// GNOME does not embed the cursor in the stream.
let cx=null,cy=null;
function drawCur(){if(cx===null||!fw)return;const v=view();
  const wr=wrap.getBoundingClientRect();
  cur.style.display='block';
  // Anchor to the img rect relative to the wrap (the cursor's
  // offset parent), not offsetLeft/offsetTop rounding.
  // Scale the overlay like the laptop cursor it stands for:
  // ~14 frame pixels tall. A fixed 24px cursor on a phone
  // portrait frame (390x219 CSS px for the whole desktop)
  // spans several song rows, so its body sat a row below the
  // laptop cursor even with the tip in the right place.
  // Clamp so it stays visible on small frames and sane on big.
  const h=Math.max(12,Math.min(24,14/v.sy));
  // The SVG tip sits at (1,1) in its 18x24 box; shift by the
  // scaled tip offset so the tip, not the box corner, is the point.
  cur.style.left=(v.r.left-wr.left+cx/v.s-h/24)+'px';
  cur.style.top=(v.r.top-wr.top+cy/v.sy-h/24)+'px';
  cur.style.transform='scale('+(h/24)+')';}
function moveTo(x,y){if(!fw||!fh)return;
  cx=Math.max(0,Math.min(fw-1,x));
  cy=Math.max(0,Math.min(fh-1,y));drawCur();
  send({type:'move',x:cx,y:cy});}
const touches=new Map();let downInfo=null,holdTimer=null,dragging=false,scrollAcc=0;
img.addEventListener('pointerdown',e=>{e.preventDefault();
  img.setPointerCapture(e.pointerId);
  if(cx===null&&fw){cx=fw/2;cy=fh/2;}
  if(e.pointerType==='mouse'){const p=pos(e);cx=p.x;cy=p.y;drawCur();
    send({type:'down',x:p.x,y:p.y,button:e.button||0});return;}
  touches.set(e.pointerId,{x:e.clientX,y:e.clientY});
  if(touches.size===1){downInfo={t:Date.now(),moved:0,two:false};
    holdTimer=setTimeout(()=>{if(touches.size===1&&downInfo&&downInfo.moved<8){
      dragging=true;send({type:'down',x:cx,y:cy,button:0});
      if(navigator.vibrate)navigator.vibrate(30);}},450);}
  else if(touches.size===2){clearTimeout(holdTimer);if(downInfo)downInfo.two=true;}
});
img.addEventListener('pointermove',e=>{
  if(e.pointerType==='mouse'){if(e.buttons===0){const p=pos(e);moveTo(p.x,p.y);}
    else{const p=pos(e);cx=p.x;cy=p.y;drawCur();send({type:'move',x:p.x,y:p.y});}
    return;}
  const t=touches.get(e.pointerId);if(!t)return;
  const dx=e.clientX-t.x,dy=e.clientY-t.y;t.x=e.clientX;t.y=e.clientY;
  if(downInfo)downInfo.moved+=Math.abs(dx)+Math.abs(dy);
  if(touches.size===2){scrollAcc+=dy;
    if(Math.abs(scrollAcc)>24){send({type:'scroll',x:cx,y:cy,dy:scrollAcc>0?-1:1});scrollAcc=0;}
    return;}
  const v=view(),gain=1.6;
  moveTo(cx+dx*v.s*gain,cy+dy*v.sy*gain);
});
function endTouch(e,cancelled){
  if(e.pointerType==='mouse'){const p=pos(e);
    send({type:'up',x:p.x,y:p.y,button:e.button||0});return;}
  const wasTwo=downInfo&&downInfo.two;
  touches.delete(e.pointerId);clearTimeout(holdTimer);
  if(dragging){send({type:'up',x:cx,y:cy,button:0});dragging=false;}
  else if(!cancelled&&downInfo&&Date.now()-downInfo.t<400&&downInfo.moved<12){
    send({type:'click',x:cx,y:cy,button:wasTwo?2:0});}
  if(touches.size===0)downInfo=null;
}
img.addEventListener('pointerup',e=>{e.preventDefault();endTouch(e,false);});
img.addEventListener('pointercancel',e=>endTouch(e,true));
img.addEventListener('contextmenu',e=>e.preventDefault());
img.addEventListener('wheel',e=>{e.preventDefault();const p=pos(e);
  send({type:'scroll',x:p.x,y:p.y,dy:e.deltaY>0?1:-1});},{passive:false});
document.getElementById('full').onclick=async()=>{
  try{
    if(document.fullscreenElement){await document.exitFullscreen();}
    else{await document.documentElement.requestFullscreen();
      if(screen.orientation&&screen.orientation.lock){
        try{await screen.orientation.lock('landscape');}catch(e){}}}
  }catch(e){msg.textContent='fullscreen not allowed here';}};
// Explicit mouse buttons: tap/hold acts at the cursor, for
// trackpad users who do not want tap gestures. Hold Left and
// drag on the screen to drag; Right is a plain right-click.
for(const [id,btn] of [['left',0],['right',2]]){
  const el=document.getElementById(id);
  el.addEventListener('pointerdown',e=>{e.preventDefault();
    el.setPointerCapture(e.pointerId);
    if(cx===null&&fw){cx=fw/2;cy=fh/2;}
    send({type:'down',x:cx,y:cy,button:btn});});
  const release=e=>{e.preventDefault();send({type:'up',x:cx,y:cy,button:btn});};
  el.addEventListener('pointerup',release);
  el.addEventListener('pointercancel',release);
  el.addEventListener('contextmenu',e=>e.preventDefault());
}
document.getElementById('keys').onclick=()=>send({type:'key',key:'ctrl+alt+Delete'});
document.getElementById('kbd').onclick=()=>{kb.value=' ';kb.focus();};
kb.addEventListener('input',()=>{
  const v=kb.value;
  if(v.length<1){send({type:'key',key:'BackSpace'});}
  else if(v.length>1){send({type:'type',text:v.slice(1)});}
  kb.value=' ';
});
kb.addEventListener('keydown',e=>{
  if(e.key==='Enter'){e.preventDefault();send({type:'key',key:'Return'});}
  else if(e.key==='Backspace'&&kb.value.length<=1){/* input event handles */}
});
document.addEventListener('keydown',e=>{
  if(e.target===kb&&e.key.length===1)return;
  if(e.key==='F5'||(e.ctrlKey&&e.key==='r'))return;
  e.preventDefault();
  const mods=[];if(e.ctrlKey)mods.push('ctrl');if(e.altKey)mods.push('alt');
  if(e.metaKey)mods.push('super');
  if(e.key.length===1&&mods.length===0){send({type:'type',text:e.key});return;}
  const name={Enter:'Return',Backspace:'BackSpace',Escape:'Escape',Tab:'Tab',
    Delete:'Delete',' ':'space',ArrowUp:'Up',ArrowDown:'Down',ArrowLeft:'Left',
    ArrowRight:'Right',Home:'Home',End:'End',PageUp:'Prior',PageDown:'Next'}[e.key]||e.key;
  if(['Control','Alt','Shift','Meta'].includes(e.key))return;
  send({type:'key',key:[...mods,name].join('+')});
});
</script></body></html>"##
        .to_string()
}

/// Which capture/input tools this machine has, for `/desktop/status`
/// and for error messages that name the fix.
fn platform_status() -> Json {
    let wayland = wayland_session();
    let display = crate::mcp::fresh_display_env()
        .into_iter()
        .find(|(k, _)| k == "DISPLAY")
        .map(|(_, v)| v)
        .or_else(|| std::env::var("DISPLAY").ok())
        .unwrap_or_default();
    json::obj(vec![
        ("os", Json::Str(std::env::consts::OS.to_string())),
        ("display", Json::Str(display)),
        ("wayland", Json::Bool(wayland)),
        (
            "capture",
            Json::Str(
                if portal_applies() {
                    "xdg-desktop-portal"
                } else {
                    capture_tool_name().unwrap_or("none")
                }
                .to_string(),
            ),
        ),
        (
            "input",
            Json::Str(
                if portal_applies() {
                    "xdg-desktop-portal"
                } else {
                    input_tool_name().unwrap_or("none")
                }
                .to_string(),
            ),
        ),
    ])
}

fn which(name: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| {
        let candidate = dir.join(name);
        candidate.is_file() || (cfg!(windows) && dir.join(format!("{name}.exe")).is_file())
    })
}

fn capture_tool_name() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        return Some("screencapture");
    }
    if cfg!(target_os = "windows") {
        return Some("powershell");
    }
    [
        "grim",
        "scrot",
        "import",
        "ffmpeg",
        "spectacle",
        "gnome-screenshot",
    ]
    .into_iter()
    .find(|&tool| which(tool))
}

fn input_tool_name() -> Option<&'static str> {
    if cfg!(target_os = "windows") {
        return Some("powershell");
    }
    if cfg!(target_os = "macos") {
        if which("cliclick") {
            return Some("cliclick");
        }
        return Some("osascript");
    }
    if which("xdotool") {
        return Some("xdotool");
    }
    if which("ydotool") {
        return Some("ydotool");
    }
    None
}

/// Runtime dir of the live graphical session. The Forge service
/// outlives logout (linger) and its inherited environment may carry
/// no WAYLAND_DISPLAY / XDG_CURRENT_DESKTOP at all (proven live:
/// service env had only DBUS_SESSION_BUS_ADDRESS), so session
/// detection must read the live session's files, not inherited env.
/// Env-only detection made portal_applies() false on GNOME Wayland:
/// /desktop fell back to gnome-screenshot (exit 1, no portal dialog),
/// and computer use spawned cua-driver with DISPLAY, so Xwayland
/// opened its own oeffis portal session and the remote indicator
/// stayed on after end_session.
fn runtime_dir() -> std::path::PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            return std::path::PathBuf::from(dir);
        }
    }
    let uid = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|t| {
            t.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1).map(str::to_string))
        })
        .unwrap_or_else(|| "1000".to_string());
    std::path::PathBuf::from(format!("/run/user/{uid}"))
}

fn runtime_has(prefix: &str) -> bool {
    std::fs::read_dir(runtime_dir())
        .map(|entries| {
            entries.flatten().any(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.starts_with(prefix) && !n.ends_with(".lock"))
            })
        })
        .unwrap_or(false)
}

fn gnome_shell_running() -> bool {
    std::fs::read_dir("/proc")
        .map(|entries| {
            entries.flatten().any(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
                    && std::fs::read_to_string(e.path().join("comm"))
                        .is_ok_and(|c| c.trim() == "gnome-shell")
            })
        })
        .unwrap_or(false)
}

pub(crate) fn wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE")
            .map(|v| v == "wayland")
            .unwrap_or(false)
        || (cfg!(target_os = "linux") && runtime_has("wayland-"))
}

fn gnome_session() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .map(|v| v.to_ascii_lowercase().contains("gnome"))
        .unwrap_or(false)
        || (cfg!(target_os = "linux")
            && (runtime_has(".mutter-Xwaylandauth.") || gnome_shell_running()))
}

/// GNOME on Wayland: capture/input only through the portal.
pub(crate) fn portal_applies() -> bool {
    cfg!(target_os = "linux") && wayland_session() && gnome_session()
}

fn capture_unavailable() -> String {
    if portal_applies() {
        "GNOME Wayland screen sharing needs the xdg-desktop-portal dialog approved on this machine. If no dialog appeared, install python3-gi (PyGObject) and gstreamer (gst-launch-1.0 with pipewiresrc), then reload /desktop.".to_string()
    } else if std::env::var_os("DISPLAY").is_none()
        && crate::mcp::fresh_display_env()
            .iter()
            .all(|(k, _)| k != "DISPLAY")
        && !wayland_session()
        && cfg!(target_os = "linux")
    {
        "no graphical session found (DISPLAY is unset). Start a desktop session (for a VPS: Xfce on X11, or Xvfb) and run Forge inside it.".to_string()
    } else {
        "no screen capture tool found. Install one: scrot or ImageMagick (import) or ffmpeg on X11, grim on wlroots Wayland, spectacle on KDE.".to_string()
    }
}

/// One frame answer: fresh bytes (with an ETag when the source
/// can name its version), or NotModified when the viewer's
/// If-None-Match already holds the current frame — a static
/// desktop then costs a header-only poll instead of a full JPEG
/// several times a second through the tunnel.
enum FrameOutcome {
    Frame(Vec<u8>, &'static str, Option<String>),
    NotModified(String),
}

/// Capture one frame.
fn capture_frame(
    state: &DesktopState,
    if_none_match: Option<&str>,
) -> Result<FrameOutcome, String> {
    if portal_applies() {
        return portal_frame(state, if_none_match);
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let base = std::env::temp_dir().join(format!("forge-desktop-{}-{stamp}", std::process::id()));
    let attempts: Vec<(&str, Vec<String>, &'static str)> = if cfg!(target_os = "macos") {
        let p = base.with_extension("jpg");
        vec![(
            "screencapture",
            vec![
                "-x".into(),
                "-t".into(),
                "jpg".into(),
                p.to_string_lossy().into_owned(),
            ],
            "image/jpeg",
        )]
    } else if cfg!(target_os = "windows") {
        let p = base.with_extension("png");
        vec![(
            "powershell",
            vec![
                "-NoProfile".into(),
                "-Command".into(),
                format!(
                    "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $bmp=New-Object System.Drawing.Bitmap $b.Width,$b.Height; $g=[System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($b.Location,[System.Drawing.Point]::Empty,$b.Size); $bmp.Save('{}',[System.Drawing.Imaging.ImageFormat]::Png)",
                    p.to_string_lossy().replace('\'', "''")
                ),
            ],
            "image/png",
        )]
    } else {
        let jpg = base.with_extension("jpg").to_string_lossy().into_owned();
        let png = base.with_extension("png").to_string_lossy().into_owned();
        let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
        vec![
            (
                "grim",
                vec!["-q".into(), "45".into(), jpg.clone()],
                "image/jpeg",
            ),
            (
                "scrot",
                vec!["--overwrite".into(), "-q".into(), "45".into(), jpg.clone()],
                "image/jpeg",
            ),
            (
                "import",
                vec![
                    "-window".into(),
                    "root".into(),
                    "-quality".into(),
                    "45".into(),
                    jpg.clone(),
                ],
                "image/jpeg",
            ),
            (
                "ffmpeg",
                vec![
                    "-y".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-f".into(),
                    "x11grab".into(),
                    "-framerate".into(),
                    "1".into(),
                    "-i".into(),
                    display,
                    "-frames:v".into(),
                    "1".into(),
                    jpg.clone(),
                ],
                "image/jpeg",
            ),
            (
                "spectacle",
                vec!["-b".into(), "-n".into(), "-o".into(), png.clone()],
                "image/png",
            ),
            ("gnome-screenshot", vec!["-f".into(), png], "image/png"),
        ]
    };

    let mut last_error = capture_unavailable();
    for (program, args, content_type) in attempts {
        if !cfg!(any(target_os = "macos", target_os = "windows")) && !which(program) {
            continue;
        }
        let out_path = args.last().cloned().unwrap_or_default();
        let mut cmd = Command::new(program);
        cmd.args(&args);
        for (k, v) in crate::mcp::fresh_display_env() {
            cmd.env(k, v);
        }
        match cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
        {
            Ok(out) if out.status.success() => {
                let read = std::fs::read(&out_path);
                let _ = std::fs::remove_file(&out_path);
                if let Ok(bytes) = read {
                    if !bytes.is_empty() {
                        return Ok(FrameOutcome::Frame(bytes, content_type, None));
                    }
                }
                last_error = format!("{program} ran but produced no frame");
            }
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                let first = stderr.lines().next().unwrap_or("").trim();
                last_error = if first.is_empty() {
                    format!("{program} failed ({})", out.status)
                } else {
                    format!("{program} failed: {first}")
                };
                let _ = std::fs::remove_file(&out_path);
            }
            Err(e) => {
                last_error = format!("{program}: {e}");
            }
        }
    }
    Err(format!("screen capture failed: {last_error}"))
}

/// Apply one input event; returns the event kind for the audit log.
fn apply_input(state: &DesktopState, event: &Json) -> Result<&'static str, String> {
    let kind = event
        .get("type")
        .and_then(|v| v.as_str())
        .ok_or("input event needs a 'type'")?;
    let num = |name: &str| -> Result<i64, String> {
        match event.get(name) {
            Some(Json::Num(n)) => Ok(*n as i64),
            _ => Err(format!("input event needs numeric '{name}'")),
        }
    };
    match kind {
        "move" => {
            run_input(state, &Input::Move(num("x")?, num("y")?))?;
            Ok("move")
        }
        "click" => {
            run_input(state, &Input::Click(num("x")?, num("y")?, num("button")?))?;
            Ok("click")
        }
        "down" => {
            run_input(state, &Input::Down(num("x")?, num("y")?, num("button")?))?;
            Ok("down")
        }
        "up" => {
            run_input(state, &Input::Up(num("x")?, num("y")?, num("button")?))?;
            Ok("up")
        }
        "scroll" => {
            run_input(state, &Input::Scroll(num("x")?, num("y")?, num("dy")?))?;
            Ok("scroll")
        }
        "key" => {
            let key = event
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or("key event needs 'key'")?;
            if key.is_empty()
                || key.len() > 64
                || !key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+_-".contains(c))
            {
                return Err("invalid key name".to_string());
            }
            run_input(state, &Input::Key(key.to_string()))?;
            Ok("key")
        }
        "type" => {
            let text = event
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or("type event needs 'text'")?;
            if text.len() > 1024 {
                return Err("text too long".to_string());
            }
            run_input(state, &Input::Type(text.to_string()))?;
            Ok("type")
        }
        other => Err(format!("unknown input type '{other}'")),
    }
}

enum Input {
    Move(i64, i64),
    Click(i64, i64, i64),
    Down(i64, i64, i64),
    Up(i64, i64, i64),
    Scroll(i64, i64, i64),
    Key(String),
    Type(String),
}

/// The argv for one input event on this platform, or the error that
/// names the missing tool. Pure, so tests can pin the mapping.
fn input_argv(input: &Input) -> Result<(&'static str, Vec<String>), String> {
    if cfg!(target_os = "windows") {
        return Ok((
            "powershell",
            vec![
                "-NoProfile".into(),
                "-Command".into(),
                windows_input_script(input),
            ],
        ));
    }
    if cfg!(target_os = "macos") {
        if which("cliclick") {
            let args = match input {
                Input::Move(x, y) => vec![format!("m:{x},{y}")],
                Input::Click(x, y, 2) => vec![format!("rc:{x},{y}")],
                Input::Click(x, y, _) => vec![format!("c:{x},{y}")],
                Input::Down(x, y, _) => vec![format!("dd:{x},{y}")],
                Input::Up(x, y, _) => vec![format!("du:{x},{y}")],
                Input::Scroll(_, _, dy) => vec![format!("w:{}", if *dy > 0 { -5 } else { 5 })],
                Input::Key(key) => vec![format!("kp:{}", mac_key(key))],
                Input::Type(text) => vec![format!("t:{text}")],
            };
            return Ok(("cliclick", args));
        }
        // AppleScript fallback: typing and keys only, no mouse.
        return match input {
            Input::Type(text) => Ok((
                "osascript",
                vec![
                    "-e".into(),
                    format!(
                        "tell application \"System Events\" to keystroke \"{}\"",
                        text.replace('\\', "\\\\").replace('"', "\\\"")
                    ),
                ],
            )),
            Input::Key(key) => Ok((
                "osascript",
                vec![
                    "-e".into(),
                    format!(
                        "tell application \"System Events\" to key code {}",
                        mac_key_code(key)
                    ),
                ],
            )),
            _ => Err(
                "mouse control on macOS needs cliclick (brew install cliclick); typing and keys work without it"
                    .to_string(),
            ),
        };
    }
    // Linux.
    if which("xdotool") {
        let args = match input {
            Input::Move(x, y) => vec!["mousemove".into(), x.to_string(), y.to_string()],
            Input::Click(x, y, button) => vec![
                "mousemove".into(),
                x.to_string(),
                y.to_string(),
                "click".into(),
                match button {
                    1 => "2".to_string(),
                    2 => "3".to_string(),
                    _ => "1".to_string(),
                },
            ],
            Input::Down(x, y, button) => vec![
                "mousemove".into(),
                x.to_string(),
                y.to_string(),
                "mousedown".into(),
                match button {
                    1 => "2".into(),
                    2 => "3".into(),
                    _ => "1".into(),
                },
            ],
            Input::Up(x, y, button) => vec![
                "mousemove".into(),
                x.to_string(),
                y.to_string(),
                "mouseup".into(),
                match button {
                    1 => "2".into(),
                    2 => "3".into(),
                    _ => "1".into(),
                },
            ],
            Input::Scroll(x, y, dy) => vec![
                "mousemove".into(),
                x.to_string(),
                y.to_string(),
                "click".into(),
                if *dy > 0 { "5".into() } else { "4".into() },
            ],
            Input::Key(key) => vec!["key".into(), key.clone()],
            Input::Type(text) => vec!["type".into(), "--".into(), text.clone()],
        };
        return Ok(("xdotool", args));
    }
    if which("ydotool") {
        let args = match input {
            Input::Move(x, y) => vec![
                "mousemove".into(),
                "--absolute".into(),
                "-x".into(),
                x.to_string(),
                "-y".into(),
                y.to_string(),
            ],
            Input::Click(_, _, _) => vec!["click".into(), "0xC0".into()],
            Input::Down(_, _, _) => vec!["click".into(), "0x40".into()],
            Input::Up(_, _, _) => vec!["click".into(), "0x80".into()],
            Input::Type(text) => vec!["type".into(), "--".into(), text.clone()],
            _ => {
                return Err(
                    "this input needs xdotool on X11; ydotool covers move/click/type only"
                        .to_string(),
                );
            }
        };
        return Ok(("ydotool", args));
    }
    Err("no input tool found. Install xdotool on X11 (Xfce/KDE/Cinnamon/MATE) or ydotool on Wayland.".to_string())
}

fn mac_key(key: &str) -> String {
    match key {
        "Return" => "return".to_string(),
        "Escape" => "esc".to_string(),
        "BackSpace" => "delete".to_string(),
        other => other.to_ascii_lowercase(),
    }
}

fn mac_key_code(key: &str) -> u16 {
    match key {
        "Return" => 36,
        "Escape" => 53,
        "BackSpace" => 51,
        "Tab" => 48,
        "space" => 49,
        "Left" => 123,
        "Right" => 124,
        "Down" => 125,
        "Up" => 126,
        _ => 36,
    }
}

fn windows_input_script(input: &Input) -> String {
    let prelude = "Add-Type -AssemblyName System.Windows.Forms; \
Add-Type -MemberDefinition '[DllImport(\"user32.dll\")] public static extern void mouse_event(uint f,int x,int y,uint d,System.IntPtr e);' -Name U -Namespace W; ";
    match input {
        Input::Move(x, y) => format!(
            "{prelude}[System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point({x},{y})"
        ),
        Input::Click(x, y, button) => {
            let (down, up) = match button {
                2 => ("0x0008", "0x0010"),
                1 => ("0x0020", "0x0040"),
                _ => ("0x0002", "0x0004"),
            };
            format!(
                "{prelude}[System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point({x},{y}); [W.U]::mouse_event({down},0,0,0,[System.IntPtr]::Zero); [W.U]::mouse_event({up},0,0,0,[System.IntPtr]::Zero)"
            )
        }
        Input::Down(x, y, button) => {
            let down = match button {
                2 => "0x0008",
                1 => "0x0020",
                _ => "0x0002",
            };
            format!(
                "{prelude}[System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point({x},{y}); [W.U]::mouse_event({down},0,0,0,[System.IntPtr]::Zero)"
            )
        }
        Input::Up(x, y, button) => {
            let up = match button {
                2 => "0x0010",
                1 => "0x0040",
                _ => "0x0004",
            };
            format!(
                "{prelude}[System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point({x},{y}); [W.U]::mouse_event({up},0,0,0,[System.IntPtr]::Zero)"
            )
        }
        Input::Scroll(x, y, dy) => format!(
            "{prelude}[System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point({x},{y}); [W.U]::mouse_event(0x0800,0,0,{},[System.IntPtr]::Zero)",
            if *dy > 0 { -120 } else { 120 }
        ),
        Input::Key(key) => format!(
            "{prelude}[System.Windows.Forms.SendKeys]::SendWait('{}')",
            windows_sendkeys(key)
        ),
        Input::Type(text) => format!(
            "{prelude}[System.Windows.Forms.SendKeys]::SendWait('{}')",
            text.replace('\'', "''")
                .replace('{', "{{")
                .replace('}', "}}")
                .replace('+', "{+}")
                .replace('^', "{^}")
                .replace('%', "{%}")
                .replace('~', "{~}")
        ),
    }
}

fn windows_sendkeys(key: &str) -> String {
    let mut out = String::new();
    for part in key.split('+') {
        match part {
            "ctrl" => out.push('^'),
            "alt" => out.push('%'),
            "shift" => out.push('+'),
            "super" => {}
            "Return" => out.push_str("{ENTER}"),
            "Escape" => out.push_str("{ESC}"),
            "BackSpace" => out.push_str("{BACKSPACE}"),
            "Delete" => out.push_str("{DELETE}"),
            "Tab" => out.push_str("{TAB}"),
            "space" => out.push(' '),
            "Up" => out.push_str("{UP}"),
            "Down" => out.push_str("{DOWN}"),
            "Left" => out.push_str("{LEFT}"),
            "Right" => out.push_str("{RIGHT}"),
            "Home" => out.push_str("{HOME}"),
            "End" => out.push_str("{END}"),
            "Prior" => out.push_str("{PGUP}"),
            "Next" => out.push_str("{PGDN}"),
            other => out.push_str(other),
        }
    }
    out.replace('\'', "''")
}

fn run_input(state: &DesktopState, input: &Input) -> Result<(), String> {
    if portal_applies() {
        return portal_input(state, input);
    }
    let (program, args) = input_argv(input)?;
    let mut cmd = Command::new(program);
    cmd.args(&args);
    for (k, v) in crate::mcp::fresh_display_env() {
        cmd.env(k, v);
    }
    let out = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let first = stderr.lines().next().unwrap_or("").trim().to_string();
        Err(if first.is_empty() {
            format!("{program} failed ({})", out.status)
        } else {
            format!("{program} failed: {first}")
        })
    }
}

/// `forge-anything desktop-key <show|create|rotate|delete>` — the
/// same verbs and semantics as `mcp-key`:
/// - `show` prints the current key raw, so it can be pasted into the
///     /desktop login. That is the command.
/// - `create` generates a key when none exists; refuses when one
///     already does (use `rotate`).
/// - `rotate` generates a new key when one exists; refuses when none
///     does (use `create`). The key is read fresh per request, so the
///     new key is live at once and the old one stops working — no
///     service restart, unlike `mcp-key rotate`.
/// - `delete` removes the key; /desktop turns off immediately.
///     Refuses when there is no key to delete.
///
/// Legacy aliases kept: `generate` (always a fresh key, create or
/// rotate), `set <key>` (your own key), `status` (enabled? + platform,
/// never prints the key), `revoke` (idempotent delete).
/// When `FORGE_DESKTOP_KEY` is set in the environment it beats the
/// saved config, so create/rotate/delete/generate/revoke refuse instead of
/// pretending the saved value is the live one.
pub fn run_key_cli(args: &[String]) -> Result<ExitCode, (u8, String)> {
    let env_key = std::env::var(config::DESKTOP_KEY_ENV)
        .ok()
        .filter(|k| !k.trim().is_empty());
    let env_guard = |action: &str| -> Result<(), (u8, String)> {
        if env_key.is_some() {
            Err((
                1,
                format!(
                    "desktop-key: the live key comes from {} in the environment, so {action} would not change it; unset or change that variable instead",
                    config::DESKTOP_KEY_ENV
                ),
            ))
        } else {
            Ok(())
        }
    };
    let fresh_key = |verb: &str| -> Result<ExitCode, (u8, String)> {
        let key = crate::token::generate_token();
        config::set("desktop-key", &key).map_err(|e| (1, format!("desktop-key: {e}")))?;
        println!("{key}");
        println!(
            "desktop-key: key {verb}. Open /desktop on this machine's Forge domain and enter it; it is live at once."
        );
        Ok(ExitCode::from(0))
    };
    match args.first().map(|s| s.as_str()) {
        None | Some("--help") | Some("-h") | Some("help") => {
            print!("{DESKTOP_KEY_HELP}");
            Ok(ExitCode::from(0))
        }
        Some("show") => match configured_key() {
            Some(key) => {
                println!("{key}");
                Ok(ExitCode::from(0))
            }
            None => Err((
                1,
                "desktop-key: no desktop key is set (create one with: forge-anything desktop-key create)"
                    .to_string(),
            )),
        },
        Some("create") => {
            env_guard("create")?;
            if configured_key().is_some() {
                return Err((
                    1,
                    "desktop-key: a desktop key already exists (rotate it with: forge-anything desktop-key rotate)"
                        .to_string(),
                ));
            }
            fresh_key("created")
        }
        Some("rotate") => {
            env_guard("rotate")?;
            if configured_key().is_none() {
                return Err((
                    1,
                    "desktop-key: no desktop key to rotate (create one with: forge-anything desktop-key create)"
                        .to_string(),
                ));
            }
            fresh_key("rotated; the old key no longer works")
        }
        Some("generate") => {
            env_guard("generate")?;
            fresh_key("generated")
        }
        Some("set") => {
            let value = args.get(1).ok_or((
                1,
                "desktop-key set: expected '<key>' (or '-' to read from stdin)".to_string(),
            ))?;
            let value = if value == "-" {
                use std::io::BufRead;
                let mut line = String::new();
                std::io::stdin()
                    .lock()
                    .read_line(&mut line)
                    .map_err(|e| (1, format!("desktop-key set: cannot read stdin: {e}")))?;
                line.trim().to_string()
            } else {
                value.clone()
            };
            if value.len() < 16 {
                return Err((
                    1,
                    "desktop-key set: key must be at least 16 characters (or use create)"
                        .to_string(),
                ));
            }
            config::set("desktop-key", &value).map_err(|e| (1, format!("desktop-key: {e}")))?;
            println!("desktop-key: set");
            if env_key.is_some() {
                println!(
                    "desktop-key: note {} is set in the environment and overrides the saved key",
                    config::DESKTOP_KEY_ENV
                );
            }
            Ok(ExitCode::from(0))
        }
        Some("status") => {
            match configured_key() {
                Some(_) => println!("desktop-key: set (/desktop enabled)"),
                None => println!("desktop-key: not set (/desktop disabled)"),
            }
            let s = platform_status();
            println!(
                "platform: {} display={} wayland={} capture={} input={}",
                s.get("os").and_then(|v| v.as_str()).unwrap_or("?"),
                s.get("display").and_then(|v| v.as_str()).unwrap_or(""),
                s.get("wayland").and_then(|v| v.as_bool()).unwrap_or(false),
                s.get("capture").and_then(|v| v.as_str()).unwrap_or("none"),
                s.get("input").and_then(|v| v.as_str()).unwrap_or("none"),
            );
            Ok(ExitCode::from(0))
        }
        Some("delete") => {
            env_guard("delete")?;
            if configured_key().is_none() {
                return Err((1, "desktop-key: no desktop key to delete".to_string()));
            }
            config::unset("desktop-key").map_err(|e| (1, format!("desktop-key: {e}")))?;
            println!("desktop-key: key deleted (/desktop disabled)");
            println!("bring it back with: forge-anything desktop-key create");
            Ok(ExitCode::from(0))
        }
        Some("revoke") => {
            env_guard("revoke")?;
            let was = config::unset("desktop-key").map_err(|e| (1, format!("desktop-key: {e}")))?;
            println!(
                "{}",
                if was {
                    "desktop-key: revoked (/desktop disabled)"
                } else {
                    "desktop-key: not set"
                }
            );
            Ok(ExitCode::from(0))
        }
        Some(other) => Err((
            1,
            format!(
                "desktop-key: unknown action '{other}'. Actions: show, create, rotate, delete (aliases: generate, set, status, revoke)"
            ),
        )),
    }
}

const DESKTOP_KEY_HELP: &str = "forge-anything desktop-key: show, create, rotate, or delete the key for /desktop.\n\
     \n\
     Usage:\n\
     \x20 forge-anything desktop-key <show|create|rotate|delete>\n\
     \n\
     \x20 show    Print the current key, so it can be pasted into the /desktop login\n\
     \x20 create  Generate a key when none exists (refuses when one does)\n\
     \x20 rotate  Generate a new key; it is live at once and the old one stops working\n\
     \x20 delete  Remove the key; /desktop turns off immediately\n\
     \n\
     Aliases: generate (always a fresh key), set <key> (your own key, at\n\
     least 16 characters; '-' reads stdin), status (enabled? + platform,\n\
     never prints the key), revoke (idempotent delete).\n\
     \n\
     /desktop serves this machine's desktop, live in a browser, on the\n\
     same domain as /mcp. The desktop key is separate from the MCP\n\
     bearer token on purpose: one is for agents, one is for you, and\n\
     either can be deleted without breaking the other. With no key\n\
     configured, /desktop is disabled entirely. `show` prints the raw\n\
     key on purpose: that is the command.\n\
     \n\
     Examples:\n\
     \x20 forge-anything desktop-key create\n\
     \x20 forge-anything desktop-key show\n\
     \x20 forge-anything desktop-key rotate\n\
     \x20 forge-anything desktop-key delete\n\
     \n";

/// GNOME Wayland path: a helper process (embedded Python, Gio DBus)
/// holds the xdg-desktop-portal RemoteDesktop + ScreenCast session.
/// The user approves the portal dialog on the machine; frames arrive
/// over PipeWire into a JPEG file, input events go to the helper's
/// stdin as JSON lines and out through the portal Notify* methods.
pub(crate) struct PortalHelper {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    status_path: std::path::PathBuf,
}

impl PortalHelper {
    /// Stop the helper gracefully: closing its stdin is the signal
    /// to call org.freedesktop.portal.Session.Close and terminate
    /// gst itself. SIGKILL (child.kill) skips that cleanup and
    /// leaves GNOME's remote-desktop indicator stuck on, so kill
    /// is only the fallback after the grace period.
    pub(crate) fn stop(mut self, grace: Duration) -> Option<std::process::ExitStatus> {
        drop(self.stdin.take());
        let deadline = Instant::now() + grace;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => break,
            }
        }
        let _ = self.child.kill();
        self.child.wait().ok()
    }
}

const PORTAL_HELPER: &str = include_str!("portal_helper.py");

fn portal_paths() -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::var_os("HOME")
        .map(|h| std::path::PathBuf::from(h).join("forge-anything"))
        .unwrap_or_else(std::env::temp_dir);
    (
        dir.join("desktop-frame.jpg"),
        dir.join("desktop-portal.status"),
        dir.join("desktop-portal.token"),
    )
}

/// Start the helper if it is not running; returns its status line.
/// The first call after login is what pops the portal dialog on the
/// machine, so callers answer "waiting" instead of blocking.
fn ensure_portal(state: &DesktopState) -> Result<String, String> {
    // A dead helper's error is cached briefly so the viewer's
    // polling shows one steady message instead of flickering
    // between "starting" and the error, and a missing dependency
    // does not respawn Python five times a second.
    if let Some((at, err)) = state
        .portal_error
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        if at.elapsed() < Duration::from_secs(30) {
            return Ok(err.clone());
        }
    }
    let mut slot = state.portal.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(helper) = slot.as_mut() {
        match helper.child.try_wait() {
            Ok(None) => {
                return Ok(std::fs::read_to_string(&helper.status_path)
                    .unwrap_or_default()
                    .trim()
                    .to_string());
            }
            _ => {
                // Surface the helper's own error once; the next
                // request retries (the user may have installed the
                // missing piece or approved the dialog meanwhile).
                let status = std::fs::read_to_string(&helper.status_path)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                *slot = None;
                if status.starts_with("error:") {
                    *state.portal_error.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some((Instant::now(), status.clone()));
                    return Ok(status);
                }
            }
        }
    }
    if !which("python3") {
        return Err(capture_unavailable());
    }
    let (frame_path, status_path, token_path) = portal_paths();
    if let Some(parent) = frame_path.parent() {
        let _ = std::fs::create_dir_all(parent);
        let script = parent.join("portal-helper.py");
        std::fs::write(&script, PORTAL_HELPER)
            .map_err(|e| format!("cannot write portal helper: {e}"))?;
        let _ = std::fs::remove_file(&frame_path);
        let _ = std::fs::remove_file(&status_path);
        // Helper stderr to a log file, never /dev/null: a frozen
        // frame with no log is undebuggable.
        let log_dir = parent.join("logs");
        let _ = std::fs::create_dir_all(&log_dir);
        let stderr = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_dir.join("portal-helper.log"))
            .map(Stdio::from)
            .unwrap_or_else(|_| Stdio::null());
        let mut child = Command::new("python3")
            .envs(
                crate::mcp::fresh_display_env()
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str())),
            )
            .arg(&script)
            .arg(&frame_path)
            .arg(&status_path)
            .arg(&token_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()
            .map_err(|e| format!("cannot start portal helper: {e}"))?;
        let stdin = child.stdin.take().ok_or("portal helper has no stdin")?;
        *slot = Some(PortalHelper {
            child,
            stdin: Some(stdin),
            status_path,
        });
        audit("local", "portal_helper_started");
        return Ok("starting".to_string());
    }
    Err(capture_unavailable())
}

fn portal_frame(state: &DesktopState, if_none_match: Option<&str>) -> Result<FrameOutcome, String> {
    let status = ensure_portal(state)?;
    if let Some(err) = status.strip_prefix("error:") {
        // Error first: a leftover frame must not mask a dead helper
        // as a frozen-but-live desktop.
        return Err(format!("GNOME portal: {}", err.trim()));
    }
    let (frame_path, _, _) = portal_paths();
    // ETag from mtime+size, checked before reading the bytes: the
    // pump only rewrites the file when PipeWire delivers a new
    // frame, so an unchanged desktop revalidates for free.
    let etag = std::fs::metadata(&frame_path).ok().and_then(|m| {
        let modified = m.modified().ok()?;
        let nanos = modified
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        Some(format!("\"{nanos}-{}\"", m.len()))
    });
    if let (Some(etag), Some(given)) = (&etag, if_none_match) {
        if given.trim() == etag && status.starts_with("ready") {
            let stale = std::fs::metadata(&frame_path)
                .and_then(|m| m.modified())
                .map(|t| t.elapsed().unwrap_or_default() > Duration::from_secs(30))
                .unwrap_or(false);
            if !stale {
                return Ok(FrameOutcome::NotModified(etag.clone()));
            }
        }
    }
    if let Ok(bytes) = std::fs::read(&frame_path) {
        if bytes.len() > 2 && bytes[0] == 0xff && bytes[1] == 0xd8 {
            // Watchdog: helper alive + status ready + frame file
            // stale is a stalled pipeline (seen live: frame frozen
            // 17 minutes while helper and gst-launch both slept).
            // Stop the helper so the next poll starts a fresh
            // session instead of serving the frozen frame forever.
            // 30s is far past any quiet-desktop gap at 12fps.
            let stale = std::fs::metadata(&frame_path)
                .and_then(|m| m.modified())
                .map(|t| t.elapsed().unwrap_or_default() > Duration::from_secs(30))
                .unwrap_or(false);
            if stale && status.starts_with("ready") {
                let mut slot = state.portal.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(helper) = slot.take() {
                    // Graceful stop (stdin EOF -> Session.Close),
                    // never a bare kill: that leaves GNOME's
                    // remote-desktop indicator stuck on.
                    let _ = helper.stop(Duration::from_secs(6));
                }
                audit("local", "portal_frame_stalled_restart");
                return Err(
                    "frame stream stalled; restarting the GNOME portal session, approve the dialog on this machine if it appears"
                        .to_string(),
                );
            }
            return Ok(FrameOutcome::Frame(bytes, "image/jpeg", etag));
        }
    }
    if status.starts_with("waiting") {
        Err("waiting for approval: approve the screen sharing dialog on this machine, then this page goes live".to_string())
    } else {
        Err(
            "starting the GNOME portal session; approve the dialog on this machine if it appears"
                .to_string(),
        )
    }
}

fn portal_input(state: &DesktopState, input: &Input) -> Result<(), String> {
    let status = ensure_portal(state)?;
    if status.starts_with("error:") {
        return Err(format!(
            "GNOME portal: {}",
            status.trim_start_matches("error:").trim()
        ));
    }
    let event = match input {
        Input::Move(x, y) => format!("{{\"type\":\"move\",\"x\":{x},\"y\":{y}}}"),
        Input::Click(x, y, b) => {
            format!("{{\"type\":\"click\",\"x\":{x},\"y\":{y},\"button\":{b}}}")
        }
        Input::Down(x, y, b) => {
            format!("{{\"type\":\"down\",\"x\":{x},\"y\":{y},\"button\":{b}}}")
        }
        Input::Up(x, y, b) => {
            format!("{{\"type\":\"up\",\"x\":{x},\"y\":{y},\"button\":{b}}}")
        }
        Input::Scroll(x, y, dy) => {
            format!("{{\"type\":\"scroll\",\"x\":{x},\"y\":{y},\"dy\":{dy}}}")
        }
        Input::Key(key) => json::obj(vec![
            ("type", Json::Str("key".to_string())),
            ("key", Json::Str(key.clone())),
        ])
        .to_string_compact(),
        Input::Type(text) => json::obj(vec![
            ("type", Json::Str("type".to_string())),
            ("text", Json::Str(text.clone())),
        ])
        .to_string_compact(),
    };
    let mut slot = state.portal.lock().unwrap_or_else(|e| e.into_inner());
    let helper = slot.as_mut().ok_or("portal helper is not running")?;
    let stdin = helper
        .stdin
        .as_mut()
        .ok_or("portal helper is not running")?;
    writeln!(stdin, "{event}")
        .and_then(|_| stdin.flush())
        .map_err(|e| format!("portal helper input failed: {e}"))
}

// ---- WebSocket transport for /desktop -------------------------------------
//
// Polling frames + posting input over HTTP costs one tunnel round
// trip per frame and per input batch. Measured live through the
// Cloudflare tunnel that round trip is ~1.4s, which IS the reported
// /desktop delay and the pointer mismatch (overlay moves now, the
// laptop cursor and its frame arrive a round trip later). One
// WebSocket removes the per-request cost: the server pushes frames
// as the portal pump writes them and input events stream up the
// same connection in order. HTTP frame/input stay as fallback.

/// Session id when the cookie carries a live desktop session and a
/// desktop key is configured; the WebSocket upgrade gate.
pub fn ws_session(state: &DesktopState, cookie: Option<&str>) -> Option<String> {
    configured_key()?;
    let id = cookie_session(cookie)?;
    state.session_valid(&id).then_some(id)
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// RFC 6455 accept value for a Sec-WebSocket-Key.
fn ws_accept(key: &str) -> String {
    base64_encode(&sha1(
        format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes(),
    ))
}

/// One unmasked server->client frame.
fn ws_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x80 | opcode];
    match payload.len() {
        len if len < 126 => out.push(len as u8),
        len if len <= 0xffff => {
            out.push(126);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        }
        len => {
            out.push(127);
            out.extend_from_slice(&(len as u64).to_be_bytes());
        }
    }
    out.extend_from_slice(payload);
    out
}

enum WsEvent {
    Text(String),
    Ping(Vec<u8>),
    Close,
}

/// Read one client frame (clients must mask). None on EOF/error.
fn ws_read<R: std::io::Read>(reader: &mut R) -> Option<WsEvent> {
    let mut head = [0u8; 2];
    reader.read_exact(&mut head).ok()?;
    let opcode = head[0] & 0x0f;
    let masked = head[1] & 0x80 != 0;
    let mut len = (head[1] & 0x7f) as u64;
    if len == 126 {
        let mut b = [0u8; 2];
        reader.read_exact(&mut b).ok()?;
        len = u16::from_be_bytes(b) as u64;
    } else if len == 127 {
        let mut b = [0u8; 8];
        reader.read_exact(&mut b).ok()?;
        len = u64::from_be_bytes(b);
    }
    if len > 1024 * 1024 {
        return None;
    }
    let mut mask = [0u8; 4];
    if masked {
        reader.read_exact(&mut mask).ok()?;
    }
    let mut payload = vec![0u8; len as usize];
    reader.read_exact(&mut payload).ok()?;
    if masked {
        for (i, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[i % 4];
        }
    }
    match opcode {
        0x1 => Some(WsEvent::Text(
            String::from_utf8_lossy(&payload).into_owned(),
        )),
        0x8 => Some(WsEvent::Close),
        0x9 => Some(WsEvent::Ping(payload)),
        _ => Some(WsEvent::Ping(Vec::new())),
    }
}

/// Serve one authenticated /desktop WebSocket until it closes.
/// Frames push as they change; input applies in arrival order.
pub fn serve_ws<R, W>(
    state: &DesktopState,
    session_id: &str,
    peer: &str,
    key: &str,
    mut reader: R,
    mut writer: W,
) where
    R: std::io::Read + Send + 'static,
    W: Write,
{
    let handshake = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        ws_accept(key)
    );
    if writer.write_all(handshake.as_bytes()).is_err() || writer.flush().is_err() {
        return;
    }
    audit(peer, "ws_connected");
    let (tx, rx) = std::sync::mpsc::channel::<WsEvent>();
    std::thread::spawn(move || {
        while let Some(event) = ws_read(&mut reader) {
            let close = matches!(event, WsEvent::Close);
            if tx.send(event).is_err() || close {
                break;
            }
        }
        let _ = tx.send(WsEvent::Close);
    });
    let mut last_etag: Option<String> = None;
    let mut last_bytes: Vec<u8> = Vec::new();
    let mut last_error = String::new();
    let mut last_error_at = Instant::now() - Duration::from_secs(10);
    let mut last_check = Instant::now();
    loop {
        // Input first: a click must not wait behind a frame push.
        loop {
            match rx.try_recv() {
                Ok(WsEvent::Text(text)) => {
                    if let Ok(event) = json::parse(&text) {
                        if let Ok(kind) = apply_input(state, &event) {
                            if kind != "move" {
                                audit(peer, &format!("input_{kind}"));
                            }
                        }
                    }
                }
                Ok(WsEvent::Ping(payload)) => {
                    if writer.write_all(&ws_frame(0xA, &payload)).is_err() {
                        return;
                    }
                }
                Ok(WsEvent::Close) => return,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        }
        if last_check.elapsed() >= Duration::from_secs(1) {
            last_check = Instant::now();
            if !state.session_valid(session_id) || configured_key().is_none() {
                return;
            }
            state.touch_session(session_id);
        }
        match capture_frame(state, last_etag.as_deref()) {
            Ok(FrameOutcome::Frame(bytes, _, etag)) => {
                if bytes != last_bytes {
                    if writer.write_all(&ws_frame(0x2, &bytes)).is_err() || writer.flush().is_err()
                    {
                        return;
                    }
                    last_bytes = bytes;
                }
                if etag.is_some() {
                    last_etag = etag;
                }
                last_error.clear();
            }
            Ok(FrameOutcome::NotModified(_)) => {}
            Err(e) => {
                if e != last_error || last_error_at.elapsed() >= Duration::from_secs(5) {
                    let msg = json::obj(vec![("error", Json::Str(e.clone()))]).to_string_compact();
                    if writer.write_all(&ws_frame(0x1, msg.as_bytes())).is_err()
                        || writer.flush().is_err()
                    {
                        return;
                    }
                    last_error = e;
                    last_error_at = Instant::now();
                }
            }
        }
        std::thread::sleep(Duration::from_millis(33));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_session_parses() {
        assert_eq!(
            cookie_session(Some("a=1; forge_desktop=abc123; b=2")).as_deref(),
            Some("abc123")
        );
        assert_eq!(cookie_session(Some("a=1")), None);
        assert_eq!(cookie_session(None), None);
        assert_eq!(cookie_session(Some("forge_desktop=")), None);
    }

    #[test]
    fn keys_compare_exactly() {
        assert!(keys_equal("abc", "abc"));
        assert!(!keys_equal("abc", "abd"));
        assert!(!keys_equal("abc", "abcd"));
    }

    #[test]
    fn sessions_expire_and_logout_drops() {
        let state = DesktopState::new();
        let id = state.create_session();
        assert!(state.session_valid(&id));
        state.drop_session(&id);
        assert!(!state.session_valid(&id));
    }

    #[test]
    fn stale_sessions_do_not_block_portal_stop_on_logout() {
        // Regression: 18 logins / 15 logouts on the laptop, only
        // 3 portal stops — stale 12h sessions counted as live
        // viewers and logout left the GNOME remote session on.
        let state = DesktopState::new();
        let _stale = state.create_session();
        let viewer = state.create_session();
        // Evaluate an hour in the future (addition never
        // underflows a monotonic clock; backdating does on a
        // freshly booted Windows runner). Only the viewer,
        // touched at that future moment, counts as active.
        let later = Instant::now() + Duration::from_secs(3600);
        state.touch_session_at(&viewer, later);
        assert_eq!(state.live_sessions(), 2);
        assert_eq!(state.active_sessions_at(later, Duration::from_secs(15)), 1);
        // The active viewer logs out: no active session remains,
        // so the logout handler stops the portal even though the
        // stale session is still unexpired.
        state.drop_session(&viewer);
        assert_eq!(state.live_sessions(), 1);
        assert_eq!(state.active_sessions_at(later, Duration::from_secs(15)), 0);
    }

    #[test]
    fn login_rate_limit_trips() {
        let state = DesktopState::new();
        for _ in 0..MAX_LOGIN_FAILURES {
            assert!(!state.rate_limited("1.2.3.4"));
            state.record_failure("1.2.3.4");
        }
        assert!(state.rate_limited("1.2.3.4"));
        assert!(!state.rate_limited("5.6.7.8"));
        state.clear_failures("1.2.3.4");
        assert!(!state.rate_limited("1.2.3.4"));
    }

    #[test]
    fn windows_sendkeys_maps_modifiers() {
        assert_eq!(windows_sendkeys("ctrl+alt+Delete"), "^%{DELETE}");
        assert_eq!(windows_sendkeys("Return"), "{ENTER}");
    }

    #[test]
    fn portal_helper_speaks_portal() {
        for needle in [
            "org.freedesktop.portal.RemoteDesktop",
            "org.freedesktop.portal.ScreenCast",
            "OpenPipeWireRemote",
            "NotifyPointerMotionAbsolute",
            "NotifyKeyboardKeysym",
            "persist_mode",
            "restore_token",
            // Graceful shutdown: Session.Close on stdin EOF and
            // SIGTERM, or GNOME's remote-desktop indicator sticks.
            "org.freedesktop.portal.Session",
            "\"Close\"",
            "signal.SIGTERM",
            "close_session()",
            "gst.terminate()",
        ] {
            assert!(PORTAL_HELPER.contains(needle), "helper missing {needle}");
        }
    }

    #[cfg(unix)]
    fn fake_helper(script: &str) -> PortalHelper {
        let mut child = Command::new("sh")
            .args(["-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        PortalHelper {
            child,
            stdin,
            status_path: std::path::PathBuf::new(),
        }
    }

    #[cfg(unix)]
    #[test]
    fn portal_helper_stop_closes_stdin_before_kill() {
        // Exits 0 only on stdin EOF; a bare kill would signal it.
        let helper = fake_helper("cat >/dev/null");
        let status = helper.stop(Duration::from_secs(5)).unwrap();
        assert!(status.success(), "helper was killed, not EOF-closed");
    }

    #[cfg(unix)]
    #[test]
    fn portal_helper_stop_kills_after_grace() {
        // Ignores stdin EOF; stop must fall back to kill quickly
        // after the grace period instead of hanging.
        let helper = fake_helper("sleep 30");
        let started = Instant::now();
        let status = helper.stop(Duration::from_millis(300)).unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(!status.success(), "sleep should have been killed");
    }

    #[cfg(unix)]
    #[test]
    fn stop_portal_ends_helper_on_logout() {
        let state = DesktopState::new();
        *state.portal.lock().unwrap() = Some(fake_helper("cat >/dev/null"));
        state.stop_portal();
        assert!(state.portal.lock().unwrap().is_none());
        assert_eq!(state.live_sessions(), 0);
    }

    #[test]
    fn desktop_key_help_matches_mcp_key_verbs() {
        for verb in ["show", "create", "rotate", "delete"] {
            assert!(DESKTOP_KEY_HELP.contains(verb), "help missing {verb}");
        }
        for alias in ["generate", "set", "status", "revoke"] {
            assert!(
                DESKTOP_KEY_HELP.contains(alias),
                "help missing alias {alias}"
            );
        }
    }

    #[test]
    fn viewer_is_trackpad_with_ordered_input() {
        let page = viewer_page();
        for needle in [
            "trackpad",
            "Keyboard",
            "pendingMove=ev",
            "two-finger",
            // Controls live in a bottom-center controller bar; the
            // top navbar is name + logout only.
            "id=\"controls\"",
            "bottom:calc(10px",
            // A hung frame fetch must not freeze the viewer.
            "AbortController",
            "finally{clearTimeout(timer);busy=false;}",
            // Cached frame dims: live naturalWidth is 0 mid-decode
            // and clamping against it teleports the cursor to 0,0.
            "let fw=0,fh=0",
            "If-None-Match",
            // Non-empty logout body plus chunked decoding server
            // side: an empty POST through the tunnel arrived
            // chunked and logout never ran.
            "name=\"logout\"",
            "id=\"left\"",
            "id=\"right\"",
            // Exact-fit img sizing, no object-fit letterbox math:
            // the img box is the picture, mapping is a plain
            // rect scale and the overlay anchors to the img rect.
            "function layout()",
            "v.r.left-wr.left",
            // Controller bar fits a phone: capped to the
            // viewport and wrapping, never cropped off-edge.
            "max-width:calc(100vw - 16px)",
            "flex-wrap:wrap",
            "@media (max-width:560px)",
            // Overlay cursor scales with the frame (~14 frame
            // px), not a fixed 24px spanning several rows on a
            // phone portrait frame.
            "14/v.sy",
            "addEventListener('resize'",
            "/desktop/ws",
            "new WebSocket",
        ] {
            assert!(page.contains(needle), "viewer missing {needle}");
        }
        let bar = page.split("id=\"controls\"").next().unwrap_or("");
        assert!(!bar.contains("id=\"kbd\""), "keyboard button in navbar");
        assert!(PORTAL_HELPER.contains("videoscale"));
        // No letterbox borders baked into the frame, and the
        // frame->logical scale is endpoint-exact.
        assert!(PORTAL_HELPER.contains("add-borders=false"));
        assert!(PORTAL_HELPER.contains("(logical_w - 1) / (frame_w - 1)"));
        assert!(PORTAL_HELPER.contains("(logical_h - 1) / (frame_h - 1)"));
        assert!(!page.contains("object-fit:contain"));
        // Portal input is logical coordinates, not stream pixels:
        // physical pixels under fractional scaling are rejected
        // ("Invalid position") and the pointer snaps top-left.
        assert!(PORTAL_HELPER.contains("logical_size"));
        assert!(PORTAL_HELPER.contains("logical_w - 1"));
        // read1: BufferedReader.read(n) held frame tails hostage.
        assert!(PORTAL_HELPER.contains("read1(65536)"));
        assert!(!PORTAL_HELPER.contains("remote-only"));
    }

    #[test]
    fn ws_accept_matches_rfc6455_vector() {
        assert_eq!(
            ws_accept("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        let frame = ws_frame(0x2, &[1, 2, 3]);
        assert_eq!(frame, vec![0x82, 3, 1, 2, 3]);
        let payload = b"{\"type\":\"move\"}";
        let mask = [1u8, 2, 3, 4];
        let mut wire = vec![0x81, 0x80 | payload.len() as u8];
        wire.extend_from_slice(&mask);
        wire.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        match ws_read(&mut &wire[..]) {
            Some(WsEvent::Text(text)) => assert_eq!(text, "{\"type\":\"move\"}"),
            _ => panic!("expected text event"),
        }
    }

    #[test]
    fn input_rejects_bad_events() {
        let bad = json::parse("{\"type\":\"key\",\"key\":\"a; rm -rf /\"}").unwrap();
        assert!(apply_input(&DesktopState::new(), &bad).is_err());
        let bad = json::parse("{\"type\":\"nope\"}").unwrap();
        assert!(apply_input(&DesktopState::new(), &bad).is_err());
    }
}
