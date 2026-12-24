#!/usr/bin/env python3
# Forge /desktop GNOME Wayland helper: xdg-desktop-portal
# RemoteDesktop + ScreenCast session. Approving the portal dialog on
# the machine grants capture (PipeWire) and input (Notify*). Frames
# land as JPEG in the frame file (atomic rename); input events arrive
# as JSON lines on stdin. Status lines go to the status file.
import json, os, queue, shutil, signal, subprocess, sys, threading, time

FRAME, STATUS, TOKEN_FILE = sys.argv[1], sys.argv[2], sys.argv[3]

def status(msg):
    try:
        with open(STATUS, "w") as f:
            f.write(msg + "\n")
    except OSError:
        pass

try:
    import gi
    gi.require_version("Gio", "2.0")
    gi.require_version("GLib", "2.0")
    from gi.repository import Gio, GLib
except Exception as e:
    status("error: python3-gi (PyGObject) is not installed: %s" % e)
    sys.exit(2)

if not shutil.which("gst-launch-1.0"):
    status("error: gst-launch-1.0 is not installed (gstreamer, with pipewiresrc)")
    sys.exit(2)

BUS = "org.freedesktop.portal.Desktop"
PATH = "/org/freedesktop/portal/desktop"
try:
    conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
except Exception as e:
    status("error: no D-Bus session bus (is Forge running inside the desktop session?): %s" % e)
    sys.exit(2)
sender = conn.get_unique_name()[1:].replace(".", "_")
counter = [0]

# Graceful shutdown state. Killing this helper (or letting it die)
# without org.freedesktop.portal.Session.Close leaves GNOME's
# remote-desktop indicator stuck on after the session is gone, so
# every exit path — stdin EOF, SIGTERM/SIGINT, a dead frame pump, an
# error after CreateSession — funnels through close_session().
STATE = {"session": None, "gst": None, "closed": False}
STATE_LOCK = threading.Lock()
SHUTDOWN = threading.Event()

class Shutdown(Exception):
    pass

def close_session():
    with STATE_LOCK:
        if STATE["closed"]:
            return
        STATE["closed"] = True
        session, gst = STATE["session"], STATE["gst"]
    if session:
        try:
            conn.call_sync(BUS, session, "org.freedesktop.portal.Session",
                           "Close", None, None, Gio.DBusCallFlags.NONE,
                           2000, None)
        except Exception:
            pass  # best effort: the session may already be gone
    if gst is not None and gst.poll() is None:
        gst.terminate()
        try:
            gst.wait(timeout=2)
        except Exception:
            gst.kill()
            try:
                gst.wait(timeout=2)
            except Exception:
                pass  # already dead; nothing left to reap
    if session:
        try:
            with open(STATUS) as f:
                current = f.read()
        except OSError:
            current = ""
        if not current.startswith("error:"):
            status("stopped: portal session closed")

def _on_signal(_signum, _frame):
    # Only flag it: the input loop polls the flag, and request()
    # watches it from its GLib loop, so cleanup runs on the main
    # thread instead of inside a signal handler mid-D-Bus-call.
    SHUTDOWN.set()

signal.signal(signal.SIGTERM, _on_signal)
signal.signal(signal.SIGINT, _on_signal)

def token():
    counter[0] += 1
    return "forge%d_%d" % (os.getpid(), counter[0])

def request(iface, method, params_fn, timeout=30):
    """Call a portal method that answers via a Request Response signal.

    params_fn receives the handle token: the Response signal arrives
    on the request object path built from that exact token, so the
    handle_token option in the params MUST be the same value, or the
    reply is delivered to a path nobody is listening on and the call
    times out with no dialog ever shown."""
    tok = token()
    params = params_fn(tok)
    req_path = "/org/freedesktop/portal/desktop/request/%s/%s" % (sender, tok)
    result = {}
    loop = GLib.MainLoop()
    def on_response(_c, _s, _p, _i, _sig, args):
        result["code"], result["results"] = args.unpack()
        loop.quit()
    sub = conn.signal_subscribe(BUS, "org.freedesktop.portal.Request",
                                "Response", req_path, None,
                                Gio.DBusSignalFlags.NONE, on_response)
    try:
        conn.call_sync(BUS, PATH, iface, method, params, None,
                       Gio.DBusCallFlags.NONE, -1, None)
    except GLib.Error as e:
        conn.signal_unsubscribe(sub)
        raise RuntimeError("%s.%s failed: %s" % (iface, method, e.message))
    GLib.timeout_add_seconds(timeout, lambda: (loop.quit(), False)[1])
    def watch_shutdown():
        if SHUTDOWN.is_set():
            loop.quit()
            return False
        return True
    GLib.timeout_add(250, watch_shutdown)
    loop.run()
    conn.signal_unsubscribe(sub)
    if SHUTDOWN.is_set() and "code" not in result:
        raise Shutdown()
    if "code" not in result:
        raise RuntimeError("%s timed out waiting for the portal dialog" % method)
    if result["code"] != 0:
        raise RuntimeError("portal request was denied or cancelled (code %d)" % result["code"])
    return result["results"]

def opts(handle_token, extra=None):
    o = {"handle_token": GLib.Variant("s", handle_token)}
    if extra:
        o.update(extra)
    return o

def main():
    try:
        run()
    finally:
        # stdin EOF, SIGTERM, and errors after CreateSession all
        # land here: close the portal session so GNOME drops the
        # remote-desktop indicator instead of leaving it stuck.
        close_session()

def run():
    restore = ""
    try:
        with open(TOKEN_FILE) as f:
            restore = f.read().strip()
    except OSError:
        pass
    status("starting: asking xdg-desktop-portal for a remote desktop session")
    res = request("org.freedesktop.portal.RemoteDesktop", "CreateSession",
                  lambda tok: GLib.Variant("(a{sv})", (opts(tok, {
                      "session_handle_token": GLib.Variant("s", token())}),)))
    session = res["session_handle"]
    STATE["session"] = session
    # No persist_mode/restore_token: GNOME's RemoteDesktop portal
    # rejects persistent sessions ("Remote desktop sessions cannot
    # persist"), so the dialog is approved once per helper start.
    dev_opts = {"types": GLib.Variant("u", 3)}  # keyboard | pointer
    request("org.freedesktop.portal.RemoteDesktop", "SelectDevices",
            lambda tok: GLib.Variant("(oa{sv})", (session, opts(tok, dev_opts))))
    src_opts = {"types": GLib.Variant("u", 1),  # monitor
                "multiple": GLib.Variant("b", False),
                # No cursor_mode: GNOME advertises
                # AvailableCursorModes=0 and rejects embedded (2)
                # with InvalidArgument; omitting takes the default.
                }
    request("org.freedesktop.portal.ScreenCast", "SelectSources",
            lambda tok: GLib.Variant("(oa{sv})", (session, opts(tok, src_opts))))
    status("waiting: approve the screen sharing dialog on this machine")
    res = request("org.freedesktop.portal.RemoteDesktop", "Start",
                  lambda tok: GLib.Variant("(osa{sv})", (session, "", opts(tok))),
                  timeout=300)
    streams = res.get("streams") or []
    if not streams:
        raise RuntimeError("portal granted no screen stream")
    node_id = streams[0][0]
    # NotifyPointerMotionAbsolute takes LOGICAL coordinates (the
    # stream's logical_size), not stream pixels: under fractional
    # scaling (e.g. 160%: 1920x1080 stream, 1200x675 logical) sending
    # physical pixels is rejected with "Invalid position" and the
    # pointer snaps to the top-left corner. The viewer sends frame
    # pixels, so input maps frame -> logical per axis.
    props = streams[0][1] if len(streams[0]) > 1 else {}
    def geom(name):
        try:
            w, h = props.get(name, (0, 0))
            return int(w), int(h)
        except Exception:
            return 0, 0
    phys_w, phys_h = geom("size")
    pos_x, pos_y = geom("position")
    logical_w, logical_h = geom("logical_size")
    if not logical_w:
        logical_w, logical_h = phys_w, phys_h
    if not phys_w:
        phys_w, phys_h = logical_w, logical_h
    # Frames are downscaled for the wire: measured live, a 1024px
    # quality-40 JPEG of a detailed wallpaper was 127KB, and at
    # 10fps through a tunnel on a phone hotspot uplink that alone
    # is the lag. 854 wide, quality 32, correct aspect; unchanged
    # frames revalidate by ETag and cost no bytes at all.
    # Unknown stream size: do not downscale at all, or input
    # coordinates would silently land in the wrong place.
    frame_w = min(phys_w, 854) if phys_w else 0
    frame_h = 0
    if frame_w and phys_h:
        frame_h = max(2, round(frame_w * phys_h / phys_w / 2) * 2)
    # Endpoint-exact mapping: frame pixel 0 -> logical 0 and the
    # last frame pixel -> the last logical pixel, so the overlay
    # cursor and the laptop cursor agree at the edges too, not
    # just proportionally (logical/frame left the bottom/right
    # a pixel short and drifted against the rounded frame size).
    scale_x = ((logical_w - 1) / (frame_w - 1)
               if frame_w > 1 and logical_w > 1 else 1.0)
    scale_y = ((logical_h - 1) / (frame_h - 1)
               if frame_h > 1 and logical_h > 1 else scale_x)
    new_token = res.get("restore_token") or ""
    if new_token:
        fd = os.open(TOKEN_FILE, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        os.write(fd, new_token.encode())
        os.close(fd)
    reply, fd_list = conn.call_with_unix_fd_list_sync(
        BUS, PATH, "org.freedesktop.portal.ScreenCast", "OpenPipeWireRemote",
        GLib.Variant("(oa{sv})", (session, {})), GLib.VariantType("(h)"),
        Gio.DBusCallFlags.NONE, -1, None, None)
    pw_fd = fd_list.get(reply.unpack()[0])
    # gst stderr goes to a log next to the status file: DEVNULL hid
    # every pipeline failure behind a silently frozen frame.
    gst_log = open(os.path.join(os.path.dirname(STATUS) or ".",
                                "desktop-portal.gst.log"), "ab")
    gst = subprocess.Popen(
        ["gst-launch-1.0", "-q",
         "pipewiresrc", "fd=%d" % pw_fd, "path=%d" % node_id,
         "!", "queue", "leaky=downstream", "max-size-buffers=1",
         "!", "videorate", "!", "video/x-raw,framerate=20/1",
         ] + (["!", "videoscale", "add-borders=false", "!",
               "video/x-raw,width=%d,height=%d" % (frame_w, frame_h)]
              if frame_w and frame_h else []) + [
         "!", "videoconvert", "!", "jpegenc", "quality=28",
         # sync=false: fdsink otherwise paces on pipeline
         # timestamps and adds buffering latency to every frame.
         "!", "fdsink", "fd=1", "sync=false"],
        stdout=subprocess.PIPE, stderr=gst_log, pass_fds=(pw_fd,))
    STATE["gst"] = gst
    threading.Thread(target=frame_pump, args=(gst,), daemon=True).start()
    status("ready: portal session live stream %dx%d logical %dx%d frame %dx%d"
           % (phys_w, phys_h, logical_w, logical_h, frame_w, frame_h))
    # Input coalescing: pointer moves arrive far faster than portal
    # Notify calls return; without dropping stale moves the queue
    # backlogs and clicks land seconds late (or look frozen). Read
    # stdin on a thread, drain each batch, keep only the last move.
    lines = queue.Queue()
    def reader():
        for line in sys.stdin:
            lines.put(line)
        lines.put(None)
    threading.Thread(target=reader, daemon=True).start()
    while not SHUTDOWN.is_set():
        try:
            line = lines.get(timeout=0.25)
        except queue.Empty:
            continue
        if line is None:
            break
        batch = [line]
        while True:
            try:
                nxt = lines.get_nowait()
            except queue.Empty:
                break
            if nxt is None:
                lines.put(None)
                break
            batch.append(nxt)
        events = []
        for item in batch:
            try:
                events.append(json.loads(item))
            except Exception:
                pass
        for i, ev in enumerate(events):
            # Only a later move supersedes a move; a move before a
            # click/down/up must land first so the button acts at
            # the moved-to position.
            if ev.get("type") == "move" and any(
                    e.get("type") == "move" for e in events[i + 1:]):
                continue
            try:
                handle_input(session, node_id, ev, scale_x, scale_y,
                                 logical_w, logical_h, pos_x, pos_y)
            except Exception as e:
                status("ready: input error: %s" % e)

def frame_pump(gst):
    # A dead pump thread must take the helper down with it: left
    # alive, the helper reports "ready" while gst blocks on a full
    # pipe and the frame file freezes forever.
    try:
        pump(gst)
    except Exception as e:
        if STATE["closed"]:
            return  # gst died because close_session() stopped it
        status("error: frame pump failed: %s" % e)
        close_session()
        os._exit(3)

def pump(gst):
    buf = b""
    last_frame = None
    last_write = 0.0
    while True:
        # read1, not read: BufferedReader.read(n) blocks until n
        # bytes or EOF, so the tail of a frame sat in the buffer
        # until the next frame filled it — on a quiet desktop that
        # is a frozen picture. read1 returns what the pipe has now.
        chunk = gst.stdout.read1(65536)
        if not chunk:
            if STATE["closed"]:
                return  # gst died because close_session() stopped it
            status("error: PipeWire frame stream ended")
            close_session()
            os._exit(3)
        buf += chunk
        while True:
            start = buf.find(b"\xff\xd8")
            end = buf.find(b"\xff\xd9", start + 2) if start >= 0 else -1
            if start < 0 or end < 0:
                if len(buf) > 8 * 1024 * 1024:
                    buf = b""
                break
            frame = buf[start:end + 2]
            buf = buf[end + 2:]
            if frame == last_frame and time.time() - last_write < 10:
                # Identical frame (videorate duplicates on a static
                # desktop): rewriting it would bump mtime and
                # defeat the viewer's ETag revalidation. Rewrite
                # every 10s anyway as a heartbeat: the stall
                # watchdog reads frame mtime, and a quiet desktop
                # must not look stalled and force a new dialog.
                continue
            last_frame = frame
            last_write = time.time()
            tmp = FRAME + ".tmp"
            with open(tmp, "wb") as f:
                f.write(frame)
            os.replace(tmp, FRAME)

KEYSYMS = {"Return": 0xff0d, "Escape": 0xff1b, "BackSpace": 0xff08,
           "Tab": 0xff09, "Delete": 0xffff, "space": 0x20, "Up": 0xff52,
           "Down": 0xff54, "Left": 0xff51, "Right": 0xff53,
           "Home": 0xff50, "End": 0xff57, "Prior": 0xff55, "Next": 0xff56}
MODS = {"ctrl": 0xffe3, "alt": 0xffe9, "shift": 0xffe1, "super": 0xffeb}
BUTTONS = {0: 0x110, 1: 0x112, 2: 0x111}  # left, middle, right (evdev)

def notify(method, params):
    conn.call_sync(BUS, PATH, "org.freedesktop.portal.RemoteDesktop",
                   method, params, None, Gio.DBusCallFlags.NONE, 2000, None)

def keysym(name):
    if name in KEYSYMS:
        return KEYSYMS[name]
    if len(name) == 1:
        return ord(name)
    if name.startswith("F") and name[1:].isdigit():
        return 0xffbd + int(name[1:])
    return 0

def send_key(session, sym, state):
    if sym:
        notify("NotifyKeyboardKeysym",
               GLib.Variant("(oa{sv}iu)", (session, {}, sym, state)))

def handle_input(session, node_id, ev, scale_x=1.0, scale_y=None,
                 logical_w=0, logical_h=0, pos_x=0, pos_y=0):
    kind = ev.get("type")
    if scale_y is None:
        scale_y = scale_x
    x = pos_x + float(ev.get("x", 0)) * scale_x
    y = pos_y + float(ev.get("y", 0)) * scale_y
    # Edge pixels are out of bounds for the portal ("Invalid
    # position"); clamp inside the logical stream.
    if logical_w:
        x = min(max(x, pos_x), pos_x + logical_w - 1)
    if logical_h:
        y = min(max(y, pos_y), pos_y + logical_h - 1)
    if kind in ("move", "click", "scroll", "down", "up"):
        notify("NotifyPointerMotionAbsolute",
               GLib.Variant("(oa{sv}udd)", (session, {}, node_id, x, y)))
    if kind in ("click", "down", "up"):
        btn = BUTTONS.get(int(ev.get("button", 0)), 0x110)
        states = (1, 0) if kind == "click" else ((1,) if kind == "down" else (0,))
        for state in states:
            notify("NotifyPointerButton",
                   GLib.Variant("(oa{sv}iu)", (session, {}, btn, state)))
    elif kind == "scroll":
        notify("NotifyPointerAxisDiscrete",
               GLib.Variant("(oa{sv}ui)", (session, {}, 0, int(ev.get("dy", 1)))))
    elif kind == "key":
        parts = str(ev.get("key", "")).split("+")
        mods = [MODS[p] for p in parts[:-1] if p in MODS]
        for m in mods:
            send_key(session, m, 1)
        send_key(session, keysym(parts[-1]), 1)
        send_key(session, keysym(parts[-1]), 0)
        for m in reversed(mods):
            send_key(session, m, 0)
    elif kind == "type":
        for ch in str(ev.get("text", "")):
            sym = ord(ch) if ord(ch) <= 0xff else 0x01000000 + ord(ch)
            send_key(session, sym, 1)
            send_key(session, sym, 0)

if __name__ == "__main__":
    try:
        main()
    except Shutdown:
        sys.exit(0)
    except Exception as e:
        status("error: %s" % e)
        sys.exit(1)
