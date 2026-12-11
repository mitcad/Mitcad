#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The Wayland menu probe's input (menu-probe.sh; mitcad#4208, mitcad#4215):
real keyboard and pointer input for a headless GNOME Shell through mutter's
RemoteDesktop D-Bus API, linked to a ScreenCast monitor stream (PipeWire) so
that absolute pointer motion reaches the client. The client gets real
wl_keyboard and wl_pointer events with serials (the grabs the reporter's
session had).

    keys.py prepare <scale file> <connector file>   the monitor's scale to 1.5, overview off
    keys.py keys <app pid> <connector> <log glob>…  mitcad#4208's key sequence
    keys.py drag <app pid> <connector> <log glob>…  the sketch drag case
"""
import glob
import os
import sys
import time

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

KEY = {"alt": 56, "esc": 1, "enter": 28, "space": 57, "tab": 15, "minus": 12}
KEY.update(dict(zip("qwertyuiop", range(16, 26))))
KEY.update(dict(zip("asdfghjkl", range(30, 39))))
KEY.update(dict(zip("zxcvbnm", range(44, 51))))
KEY.update(dict(zip("1234567890", range(2, 12))))
BTN_LEFT = 0x110
RD = "org.gnome.Mutter.RemoteDesktop"
SC = "org.gnome.Mutter.ScreenCast"
T0 = time.time()


def say(msg):
    print("[%7.3f] %s" % (time.time() - T0, msg), flush=True)


def call(conn, name, path, iface, method, args, timeout=10000):
    return conn.call_sync(name, path, iface, method, args, None, Gio.DBusCallFlags.NONE, timeout, None)


def prop(conn, name, path, iface, what):
    return call(conn, name, path, "org.freedesktop.DBus.Properties", "Get",
                GLib.Variant("(ss)", (iface, what))).unpack()[0]


def wait_name(conn, name, secs):
    end = time.time() + secs
    while time.time() < end:
        r = call(conn, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner",
                 GLib.Variant("(s)", (name,)))
        if r.unpack()[0]:
            return True
        time.sleep(0.2)
    return False


class Session:
    """A remote-desktop session; with a connector, linked to a screen cast of that monitor."""

    def __init__(self, conn, connector):
        self.conn = conn
        self.stream = None
        self.size = (3840, 2160)
        try:
            self.path = call(conn, RD, "/org/gnome/Mutter/RemoteDesktop", RD, "CreateSession", None).unpack()[0]
        except GLib.Error:
            self.path = call(conn, RD, "/org/gnome/Mutter/RemoteDesktop", RD, "CreateSession",
                             GLib.Variant("(a{sv})", ({},))).unpack()[0]
        if connector is not None:
            try:
                self._screen_cast(connector)
            except GLib.Error as e:
                say("screen cast not linked: %s" % e.message)
        call(conn, RD, self.path, RD + ".Session", "Start", None)
        say("remote desktop session %s started%s" % (self.path, " with stream %s" % self.stream if self.stream else ""))
        if self.stream:
            time.sleep(1.0)
            try:
                params = prop(conn, SC, self.stream, SC + ".Stream", "Parameters")
                say("stream parameters %s" % dict(params))
                if "size" in params:
                    self.size = tuple(params["size"])
            except GLib.Error as e:
                say("no stream parameters: %s" % e.message)
        self.pos = (self.size[0] / 2.0, self.size[1] / 2.0)

    def _screen_cast(self, connector):
        if not wait_name(self.conn, SC, 30):
            say("no %s on the bus" % SC)
            return
        sid = prop(self.conn, RD, self.path, RD + ".Session", "SessionId")
        sc = call(self.conn, SC, "/org/gnome/Mutter/ScreenCast", SC, "CreateSession",
                  GLib.Variant("(a{sv})", ({"remote-desktop-session-id": GLib.Variant("s", sid)},))).unpack()[0]
        self.stream = call(self.conn, SC, sc, SC + ".Session", "RecordMonitor",
                           GLib.Variant("(sa{sv})", (connector, {"cursor-mode": GLib.Variant("u", 1)}))).unpack()[0]

    def _rd(self, method, args):
        try:
            call(self.conn, RD, self.path, RD + ".Session", method, args)
        except GLib.Error as e:
            say("%s refused: %s" % (method, e.message))

    def key(self, name, pressed):
        self._rd("NotifyKeyboardKeycode", GLib.Variant("(ub)", (KEY[name], pressed)))

    def tap(self, *names):
        """Presses the keys in order and releases them in reverse (alt+e: Alt held, E tapped)."""
        say("keys " + "+".join(names))
        for n in names:
            self.key(n, True)
            time.sleep(0.05)
        for n in reversed(names):
            self.key(n, False)
            time.sleep(0.05)

    def type(self, text):
        say("types %r" % text)
        for ch in text:
            name = "space" if ch == " " else ("minus" if ch == "-" else ch)
            self.key(name, True)
            time.sleep(0.03)
            self.key(name, False)
            time.sleep(0.05)

    def move_to(self, x, y):
        self.pos = (float(x), float(y))
        if self.stream:
            self._rd("NotifyPointerMotionAbsolute", GLib.Variant("(sdd)", (self.stream, self.pos[0], self.pos[1])))

    def glide(self, x, y, steps=12, dt=0.03):
        """Absolute moves in steps (stream pixels) from the pointer's place to (x, y)."""
        x0, y0 = self.pos
        for i in range(1, steps + 1):
            self.move_to(x0 + (x - x0) * i / steps, y0 + (y - y0) * i / steps)
            time.sleep(dt)

    def button(self, pressed):
        say("pointer button %s at (%.0f, %.0f)" % ("down" if pressed else "up", self.pos[0], self.pos[1]))
        self._rd("NotifyPointerButton", GLib.Variant("(ib)", (BTN_LEFT, pressed)))

    def click(self):
        self.button(True)
        time.sleep(0.08)
        self.button(False)


def prepare(scale_file, connector_file):
    conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    for name in ("org.gnome.Mutter.DisplayConfig", RD):
        if not wait_name(conn, name, 90):
            say("no %s on the bus" % name)
            sys.exit(2)
    dc = ("org.gnome.Mutter.DisplayConfig", "/org/gnome/Mutter/DisplayConfig", "org.gnome.Mutter.DisplayConfig")
    serial, monitors, logical, props = call(conn, *dc, "GetCurrentState", None).unpack()
    say("layout-mode %s, monitors %d" % (props.get("layout-mode"), len(monitors)))
    achieved = 1.0
    connector = ""
    for (spec, modes, _mprops) in monitors[:1]:
        connector = spec[0]
        current = [m for m in modes if m[6].get("is-current")] or modes[:1]
        mode_id, w, h, _rate, _pref, scales, _p = current[0]
        best = min(scales, key=lambda s: abs(s - 1.5)) if scales else 1.0
        say("monitor %s mode %s %dx%d supported scales %s -> %s" % (connector, mode_id, w, h,
                                                                   ["%.3f" % s for s in scales], best))
        try:
            call(conn, *dc, "ApplyMonitorsConfig",
                 GLib.Variant("(uua(iiduba(ssa{sv}))a{sv})",
                              (serial, 1, [(0, 0, best, 0, True, [(connector, mode_id, {})])], {})))
            achieved = best
        except GLib.Error as e:
            say("ApplyMonitorsConfig failed: %s" % e.message)
    with open(scale_file, "w") as f:
        f.write("%.4f\n" % achieved)
    with open(connector_file, "w") as f:
        f.write(connector + "\n")
    s = Session(conn, None)
    time.sleep(1.0)
    s.tap("esc")  # the overview shown at start-up
    time.sleep(1.0)
    say("prepared, scale %.4f" % achieved)


def app_alive(pid):
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    return True


def wait_logs(pid, patterns, text, secs):
    end = time.time() + secs
    while time.time() < end and app_alive(pid):
        for pattern in patterns:
            for name in glob.glob(pattern):
                with open(name, errors="replace") as f:
                    if text in f.read():
                        return True
        time.sleep(0.5)
    return False


class Gone(Exception):
    pass


ID = r"[@#](\d+)"


def toplevel_and_pointer(trace):
    """From the client's protocol trace: the surface of the main toplevel (the
    one that last took the keyboard), its last configured size, and the
    pointer's surface and surface-local place after the last event."""
    import re
    xdg_to_wl, toplevels, size = {}, [], None
    focus, kb_surface, local = None, None, None
    for line in trace:
        m = re.search(r"get_xdg_surface\(new id xdg_surface" + ID + r", wl_surface" + ID, line)
        if m:
            xdg_to_wl[m.group(1)] = m.group(2)
            continue
        m = re.search(r"xdg_surface" + ID + r"\.get_toplevel\(", line)
        if m and m.group(1) in xdg_to_wl:
            toplevels.append(xdg_to_wl[m.group(1)])
            continue
        m = re.search(r"xdg_toplevel" + ID + r"\.configure\((\d+), (\d+),", line)
        if m and int(m.group(2)) > 0:
            size = (int(m.group(2)), int(m.group(3)))
            continue
        m = re.search(r"wl_keyboard" + ID + r"\.enter\(\d+, wl_surface" + ID, line)
        if m:
            kb_surface = m.group(2)
            continue
        m = re.search(r"wl_pointer" + ID + r"\.enter\(\d+, wl_surface" + ID + r", ([-\d.]+), ([-\d.]+)\)", line)
        if m:
            focus, local = m.group(2), (float(m.group(3)), float(m.group(4)))
            continue
        m = re.search(r"wl_pointer" + ID + r"\.leave\(", line)
        if m:
            focus, local = None, None
            continue
        m = re.search(r"wl_pointer" + ID + r"\.motion\(\d+, ([-\d.]+), ([-\d.]+)\)", line)
        if m and focus is not None:
            local = (float(m.group(2)), float(m.group(3)))
    main = kb_surface if kb_surface in toplevels else (toplevels[-1] if toplevels else None)
    return main, size, focus, local


def calibrate(s, app_log, pid):
    """The main window's place on the screen (stream pixels, logical here):
    the pointer moved to a few places until the trace shows it over the
    main toplevel's surface, at a surface-local place."""
    w, h = s.size
    for fx, fy in ((0.5, 0.5), (0.7, 0.6), (0.3, 0.4), (0.7, 0.4), (0.3, 0.6), (0.5, 0.3), (0.5, 0.7)):
        if not app_alive(pid):
            raise Gone()
        x, y = w * fx, h * fy
        s.move_to(x - 2, y - 2)
        time.sleep(0.1)
        s.move_to(x, y)
        time.sleep(0.6)
        with open(app_log, errors="replace") as f:
            main, size, focus, local = toplevel_and_pointer(f)
        say("pointer at (%.0f, %.0f): main surface %s size %s, pointer over %s at %s" % (x, y, main, size, focus, local))
        if main is not None and focus == main and local is not None and size is not None:
            ox, oy = x - local[0], y - local[1]
            say("main window at (%.1f, %.1f), %dx%d" % (ox, oy, size[0], size[1]))
            return ox + size[0] / 2.0, oy + size[1] / 2.0
    say("the main window was not found under the pointer: the monitor's centre is used")
    return w / 2.0, h / 2.0


def keys(pid, connector, patterns):
    conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    s = Session(conn, connector or None)
    ready = wait_logs(pid, patterns, "View size: ", 120)
    say("window exposed" if ready else "window not seen as exposed (going on)")
    time.sleep(4.0)
    G = 1.2  # the reporter's pace: about a second between the presses
    steps = [
        ("esc",), G,
        # The ☰ menu by Alt three times and more (Alt again while it is open).
        ("alt",), G, ("alt",), G, ("alt",), G, ("alt",), G, ("alt",), G,
        ("esc",), 0.4, ("esc",), G,
        # Alt pressed again soon after the menu opened.
        ("alt",), 0.15, ("alt",), G, ("alt",), 0.15, ("alt",), G,
        ("esc",), 0.4, ("esc",), G,
        # Alt+E, Alt+T.
        ("alt", "e"), G, ("esc",), 0.4, ("esc",), G,
        ("alt", "t"), G, ("esc",), 0.4, ("esc",), G,
        # Alt pressed while a menu (and its submenu) is open.
        ("alt", "e"), 0.6, ("alt",), G,
        ("alt", "t"), 0.6, ("alt",), G,
        ("alt", "e"), 0.15, ("alt",), G,
        ("esc",), 0.4, ("esc",), 0.4, ("esc",), G,
        # Alt alone again, three times, closed by Esc in between.
        ("alt",), G, ("esc",), G, ("alt",), G, ("esc",), G, ("alt",), G, ("esc",), 0.4, ("esc",), G,
    ]
    for step in steps:
        if not app_alive(pid):
            say("the app is gone")
            return
        if isinstance(step, float):
            time.sleep(step)
        else:
            s.tap(*step)
    time.sleep(2.0)
    say("keys done; app %s" % ("running" if app_alive(pid) else "gone"))


def drag(pid, connector, patterns):
    conn = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    s = Session(conn, connector or None)
    if not s.stream:
        say("no screen-cast stream: pointer input cannot reach the client")
    ready = wait_logs(pid, patterns, "TestDriver: done", 150)
    say("sketch entered, the driver stays" if ready else "the driver's setup not seen done (going on)")
    time.sleep(2.0)
    # The overview GNOME Shell may show over the new window takes the first
    # keys (as in mitcad#4208's probe): Esc first, as a user would. The
    # virtual pointer starts in the top left corner (the hot corner is off
    # in the probe's settings): moved to the middle first.
    s.move_to(s.size[0] / 2.0, s.size[1] / 2.0)
    time.sleep(1.0)
    s.tap("esc")
    time.sleep(1.0)
    s.tap("esc")
    time.sleep(1.0)
    try:
        cx, cy = calibrate(s, patterns[0], pid)
    except Gone:
        say("the app is gone")
        return
    say("the window's centre (the view's) at (%.0f, %.0f)" % (cx, cy))
    G = 1.2  # the reporter's pace

    def check():
        if not app_alive(pid):
            raise Gone()

    def pause(t):
        check()
        time.sleep(t)

    def alt_taps(n, around, button_held):
        """Alt pressed and released n times at the reporter's pace, the pointer moving between."""
        ax, ay = around
        for i in range(n):
            s.glide(ax + 20 * i, ay + 10 * i, steps=6)
            pause(0.2)
            say("alt tap %d of %d (button %s)" % (i + 1, n, "held" if button_held else "up"))
            s.key("alt", True)
            pause(0.12)
            s.glide(ax + 20 * i + 8, ay + 10 * i + 4, steps=3)
            s.key("alt", False)
            pause(G)

    def search(text):
        s.tap("s")
        pause(0.8)
        s.type(text)
        pause(0.8)
        s.tap("enter")
        pause(1.0)

    def sketch_pointer():
        """The app's last "Sketch pointer x X, y Y mm" line (logged when the pointer rests)."""
        import re
        last = None
        with open(patterns[0], errors="replace") as f:
            for line in f:
                m = re.search(r"Sketch pointer x ([-\d.]+), y ([-\d.]+) mm", line)
                if m:
                    last = (float(m.group(1)), float(m.group(2)))
        return last

    def rest_at(x, y):
        s.glide(x, y, steps=6)
        pause(1.2)
        return sketch_pointer()

    try:
        # The sketch's millimetres on the screen: three resting places.
        p0 = rest_at(cx, cy)
        px = rest_at(cx + 200, cy)
        py = rest_at(cx, cy + 200)
        say("sketch pointer at the centre %s, +200 px right %s, +200 px down %s" % (p0, px, py))
        if p0 and px and py and px[0] != p0[0] and py[1] != p0[1]:
            kx, ky = 200.0 / (px[0] - p0[0]), 200.0 / (py[1] - p0[1])

            def at(xm, ym):
                return cx + (xm - p0[0]) * kx, cy + (ym - p0[1]) * ky
        else:
            say("no sketch mapping: 8 px per mm around the centre assumed")

            def at(xm, ym):
                return cx + xm * 8.0, cy - ym * 8.0
        say("sketch (0, 15) at (%.0f, %.0f), (20, -15) at (%.0f, %.0f)" % (at(0, 15) + at(20, -15)))
        # 1. The reporter's drag: the line dragged with the button held, Alt
        #    pressed and released three times during the drag, then the
        #    button released.
        say("--- 1. the line dragged, Alt three times with the button held")
        lx, ly = at(0, 15)
        rest_at(lx, ly)
        s.button(True)
        pause(0.2)
        s.glide(lx + 10, ly + 15, steps=6)
        alt_taps(3, (lx + 20, ly + 30), True)
        s.glide(lx + 60, ly + 70, steps=6)
        pause(0.3)
        s.button(False)
        pause(G)
        s.tap("esc")
        pause(0.4)
        s.tap("esc")
        pause(0.4)
        s.tap("esc")
        pause(G)
        # 2. A point dragged with Alt pressed during the drag and held
        #    through the release.
        say("--- 2. a point dragged, Alt held through the release")
        qx, qy = at(20, -15)
        rest_at(qx, qy)
        s.button(True)
        pause(0.2)
        s.glide(qx - 30, qy + 30, steps=6)
        say("alt down (button held)")
        s.key("alt", True)
        pause(0.2)
        s.glide(qx - 80, qy + 60, steps=8)
        s.button(False)
        pause(0.3)
        say("alt up (button released)")
        s.key("alt", False)
        pause(G)
        s.tap("esc")
        pause(0.4)
        s.tap("esc")
        pause(0.4)
        s.tap("esc")
        pause(G)
        # 3. Printable Circle as the report: centre clicked, Alt pressed
        #    three times while the diameter follows the pointer.
        say("--- 3. Printable Circle, Alt three times while the diameter is placed (button up)")
        search("printable circle")
        c3x, c3y = at(-35, -10)
        s.glide(c3x, c3y)
        pause(0.3)
        s.click()
        pause(0.4)
        s.glide(c3x + 50, c3y, steps=8)
        alt_taps(3, (c3x + 70, c3y + 10), False)
        s.tap("esc")
        pause(0.4)
        s.tap("esc")
        pause(0.4)
        s.tap("esc")
        pause(G)
        # 4. Printable Circle with the button held from the centre.
        say("--- 4. Printable Circle, Alt three times with the button held")
        search("printable circle")
        c4x, c4y = at(35, 0)
        s.glide(c4x, c4y)
        pause(0.3)
        s.button(True)
        pause(0.2)
        s.glide(c4x + 50, c4y, steps=8)
        alt_taps(3, (c4x + 70, c4y + 10), True)
        s.button(False)
        pause(G)
        s.tap("esc")
        pause(0.4)
        s.tap("esc")
        pause(0.4)
        s.tap("esc")
        pause(G)
        # 6. The ☰ menu by Alt alone, three times, closed by Esc; then
        #    three times without Esc (Alt again while it is open); Alt+E.
        say("--- 6. the ☰ menu by Alt alone")
        for _ in range(3):
            s.tap("alt")
            pause(G)
            s.tap("esc")
            pause(0.4)
            s.tap("esc")
            pause(G)
        for _ in range(3):
            s.tap("alt")
            pause(G)
        s.tap("esc")
        pause(0.4)
        s.tap("esc")
        pause(G)
        s.tap("alt", "e")
        pause(G)
        s.tap("esc")
        pause(0.4)
        s.tap("esc")
        pause(2.0)
    except Gone:
        say("the app is gone")
        return
    say("drag done; app %s" % ("running" if app_alive(pid) else "gone"))


if __name__ == "__main__":
    if sys.argv[1] == "prepare":
        prepare(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "keys":
        keys(int(sys.argv[2]), sys.argv[3], sys.argv[4:])
    else:
        drag(int(sys.argv[2]), sys.argv[3], sys.argv[4:])
