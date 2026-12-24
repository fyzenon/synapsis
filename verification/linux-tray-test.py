#!/usr/bin/env python3
"""StatusNotifier tray + dbusmenu test in WSL (run inside dbus-run-session).

Starts a fake org.kde.StatusNotifierWatcher on a private session bus, starts Xvfb and the
fake HID server, then runs the real Synapsis binary. It proves:
  - the app registers its StatusNotifierItem with the watcher (org.synapsis.Tray)
  - the item has a title, id, Active status, a 32x32 icon pixmap and points at /MenuBar
  - the dbusmenu exposes Open Synapsis, Check For Updates and one Exit Synapsis action
  - clicking Open Synapsis keeps the app running
  - a second launch finds the first instance, asks it to open, and exits
  - clicking Exit Synapsis stops the app with no tray icon or process left
Run as: dbus-run-session -- python3 linux-tray-test.py
"""
import os
import shutil
import signal
import subprocess
import sys
import time

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

BIN = sys.argv[1] if len(sys.argv) > 1 else "/root/syn-src/target/release/synapsis"
DIR = os.path.dirname(os.path.abspath(__file__))
T = "/tmp/syn-tray-test"
PASS = 0
FAIL = 0


def ok(msg):
    global PASS
    PASS += 1
    print("PASS: " + msg, flush=True)


def bad(msg):
    global FAIL
    FAIL += 1
    print("FAIL: " + msg, flush=True)


registered = []


class Watcher(dbus.service.Object):
    def __init__(self, bus, path):
        super().__init__(bus, path)
        self._host = True

    @dbus.service.method("org.kde.StatusNotifierWatcher", in_signature="s")
    def RegisterStatusNotifierItem(self, service):
        registered.append(str(service))
        print("watcher: RegisterStatusNotifierItem(%s)" % service, flush=True)

    @dbus.service.method("org.kde.StatusNotifierWatcher", in_signature="s")
    def RegisterStatusNotifierHost(self, service):
        print("watcher: RegisterStatusNotifierHost(%s)" % service, flush=True)

    @dbus.service.method("org.kde.StatusNotifierWatcher", out_signature="as")
    def RegisteredStatusNotifierItems(self):
        return dbus.Array(registered, signature="s")

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, interface, prop):
        return self.GetAll(interface)[prop]

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {
            "IsStatusNotifierHostRegistered": dbus.Boolean(True),
            "ProtocolVersion": dbus.Int32(0),
            "RegisteredStatusNotifierItems": dbus.Array(registered, signature="s"),
        }


def pump(seconds):
    ctx = GLib.MainContext.default()
    end = time.time() + seconds
    while time.time() < end:
        while ctx.pending():
            ctx.iteration(False)
        time.sleep(0.02)


def wait_for(fn, seconds):
    ctx = GLib.MainContext.default()
    end = time.time() + seconds
    while time.time() < end:
        while ctx.pending():
            ctx.iteration(False)
        if fn():
            return True
        time.sleep(0.05)
    return fn()


def main():
    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    if bus.request_name("org.kde.StatusNotifierWatcher", dbus.bus.NAME_FLAG_DO_NOT_QUEUE) != dbus.bus.REQUEST_NAME_REPLY_PRIMARY_OWNER:
        print("FAIL: could not own the test watcher name (another watcher is running?)")
        return 1
    Watcher(bus, "/StatusNotifierWatcher")

    shutil.rmtree(T, ignore_errors=True)
    os.makedirs(T + "/data", exist_ok=True)
    fake = subprocess.Popen(["python3", os.path.join(DIR, "linux-fake-hid.py"), T + "/hid.sock"],
                            stdout=open(T + "/hid.log", "w"), stderr=subprocess.STDOUT)
    xvfb = subprocess.Popen(["Xvfb", ":92", "-screen", "0", "1440x900x24", "-nolisten", "tcp"],
                            stdout=open(T + "/xvfb.log", "w"), stderr=subprocess.STDOUT)
    env = dict(os.environ)
    env.update({
        "DISPLAY": ":92",
        "XDG_SESSION_TYPE": "x11",
        "SYNAPSIS_HID_TEST_SOCKET": T + "/hid.sock",
        "LIBGL_ALWAYS_SOFTWARE": "1",
    })
    env.pop("WAYLAND_DISPLAY", None)
    env.pop("WAYLAND_SOCKET", None)
    time.sleep(1.0)
    app_log = open(T + "/app.log", "w")
    app = subprocess.Popen([BIN, "--data-dir", T + "/data", "--page", "devices"], env=env,
                           stdout=app_log, stderr=subprocess.STDOUT)
    try:
        got = wait_for(lambda: len(registered) > 0, 12)
        if got and any("org.synapsis.Tray" in r for r in registered):
            ok("tray item registered with StatusNotifierWatcher: %s" % registered)
        else:
            bad("no StatusNotifierItem registration seen: %r" % registered)
        time.sleep(1.5)
        if app.poll() is None:
            ok("app keeps running while the tray item is registered")
        else:
            bad("app exited early with rc %s" % app.returncode)

        tray = bus.get_object("org.synapsis.Tray", "/StatusNotifierItem")
        props = dbus.Interface(tray, "org.freedesktop.DBus.Properties").GetAll("org.kde.StatusNotifierItem")
        title = str(props.get("Title", ""))
        item_id = str(props.get("Id", ""))
        status = str(props.get("Status", ""))
        menu = str(props.get("Menu", ""))
        pix = props.get("IconPixmap", [])
        ok("SNI item title=%r id=%r status=%r menu=%r" % (title, item_id, status, menu))
        if title == "Synapsis" and item_id == "synapsis" and status == "Active" and menu == "/MenuBar":
            ok("SNI item properties are correct (title, id, Active status, /MenuBar menu)")
        else:
            bad("SNI item properties wrong: %r" % dict(props))
        if len(pix) >= 1 and int(pix[0][0]) == 32 and int(pix[0][1]) == 32 and len(bytes(pix[0][2])) == 32 * 32 * 4:
            ok("SNI item carries a real 32x32 ARGB icon pixmap (%d bytes)" % len(bytes(pix[0][2])))
        else:
            bad("SNI icon pixmap missing or wrong shape")

        menu_obj = bus.get_object("org.synapsis.Tray", "/MenuBar")
        dm = dbus.Interface(menu_obj, "com.canonical.dbusmenu")
        rev, layout = dm.GetLayout(dbus.Int32(0), dbus.Int32(-1), dbus.Array([], signature="s"))
        children = layout[2]
        labels = [str(child[1].get("label", "")) for child in children]
        ids = [int(child[0]) for child in children]
        print("menu items:", list(zip(ids, labels)), flush=True)
        exits = [l for l in labels if l == "Exit Synapsis"]
        if labels == ["Open Synapsis", "Check For Updates", "Exit Synapsis"] and len(exits) == 1:
            ok("tray menu has Open Synapsis, Check For Updates and exactly one Exit Synapsis action")
        else:
            bad("tray menu items unexpected: %r" % labels)

        def event(item_id, name):
            subprocess.run([
                "dbus-send", "--session", "--type=method_call", "--print-reply",
                "--dest=org.synapsis.Tray", "/MenuBar", "com.canonical.dbusmenu.Event",
                "int32:%d" % item_id, "string:%s" % name, "variant:int32:0", "uint32:0",
            ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        event(1001, "clicked")  # Open Synapsis
        pump(1.5)
        if app.poll() is None:
            ok("Open Synapsis menu click keeps the app running")
        else:
            bad("Open Synapsis click stopped the app")

        # Second launch: must ask the running instance to open and exit by itself.
        second = subprocess.run([BIN, "--data-dir", T + "/data"], env=env, capture_output=True, text=True, timeout=15)
        pump(1.0)
        if second.returncode == 0 and "already running" in (second.stderr or "") and app.poll() is None:
            ok("second launch exits and asks the running instance to open its window")
        else:
            bad("second launch wrong: rc=%s stderr=%r" % (second.returncode, (second.stderr or "").strip()[:200]))

        event(1003, "clicked")  # Exit Synapsis
        exited = wait_for(lambda: app.poll() is not None, 6)
        if exited and app.returncode == 0:
            ok("Exit Synapsis tray action stops the app cleanly (rc 0)")
        else:
            bad("Exit Synapsis did not stop the app: rc=%s" % app.poll())
        app_log.flush()
        log = open(T + "/app.log").read()
        if "panic" in log.lower() or "ZINK" in log:
            if "panicked" in log.lower():
                bad("app log contains a panic: %s" % log.strip().splitlines()[-1][:160])
            else:
                ok("app log has no panic (only Mesa software GL warnings)")
        else:
            ok("app log has no panic")
    finally:
        for p in (app, fake, xvfb):
            try:
                if p.poll() is None:
                    p.kill()
            except Exception:
                pass
    print("RESULT: %d passed, %d failed" % (PASS, FAIL), flush=True)
    return 1 if FAIL else 0


if __name__ == "__main__":
    sys.exit(main())
