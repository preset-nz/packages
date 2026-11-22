"""The Swift tools (ax, ui, display, rec) and System Events, from Python.

Nothing here knows an app: the caller says its process name and bundle id.
"""

import contextlib
import os
import pathlib
import subprocess
import queue
import tempfile
import threading
import time
from collections.abc import Callable, Iterator


def _osa_quote(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


class LightHandle:
    """The menu-bar recording light (`light`): `set("rec"|"drive"|"idle", text)`. Never raises:
    a light that died must not stop a take."""

    def __init__(self, proc):
        self.proc = proc
        self.state = "drive"

    def set(self, state: str, text: str = "") -> None:
        self.state = state
        try:
            self.proc.stdin.write(f"{state} {text}".rstrip() + "\n")
            self.proc.stdin.flush()
        except (BrokenPipeError, ValueError, OSError):
            pass

    def close(self) -> None:
        try:
            self.proc.stdin.close()
            self.proc.wait(timeout=5)
        except Exception:  # noqa: BLE001 - best effort on the way out
            self.proc.kill()


class MockHandle:
    """A running `mock` process, driven by its line protocol: commands in on stdin,
    `screen <n>` lines out on stdout. `proc` is anything Popen-shaped with text pipes."""

    def __init__(self, proc):
        self.proc = proc
        self.screen: int | None = None
        self._seen: queue.Queue[int] = queue.Queue()
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self) -> None:
        try:
            for line in self.proc.stdout:
                parts = line.split()
                if len(parts) == 2 and parts[0] == "screen" and parts[1].isdigit():
                    self.screen = int(parts[1])
                    self._seen.put(self.screen)
        except ValueError:  # closed under us
            pass

    def send(self, line: str) -> None:
        self.proc.stdin.write(line + "\n")
        self.proc.stdin.flush()

    def show(self, n: int) -> None:
        self.send(f"show {n}")

    def move(self, x: int, y: int, w: int, h: int) -> None:
        self.send(f"move {x} {y} {w} {h}")

    def hide(self) -> None:
        self.send("hide")

    def wait_screen(self, n: int, timeout: float = 10.0) -> None:
        """Blocks until the panel reports screen `n` (a click in a hotspot, or `show`).
        Screens reported before the call count: they are read in order, so a
        click that went through earlier is not missed."""
        end = time.monotonic() + timeout
        while True:
            left = end - time.monotonic()
            try:
                if self._seen.get(timeout=max(left, 0)) == n:
                    return
            except queue.Empty:
                raise TimeoutError(f"mock never reached screen {n} in {timeout} s") from None

    def close(self) -> None:
        try:
            self.send("quit")
            self.proc.stdin.close()
        except (BrokenPipeError, ValueError, OSError):
            pass
        try:
            self.proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            self.proc.kill()
        for f in (self.proc.stdout,):
            try:
                f.close()
            except (ValueError, OSError):
                pass

    def __enter__(self) -> "MockHandle":
        return self

    def __exit__(self, *exc) -> None:
        self.close()


class Tools:
    def __init__(self, bin_dir: pathlib.Path | str, process: str, bundle_id: str):
        """`bin_dir` holds the built tools; `process` is the app's process
        and localized name (System Events, ax); `bundle_id` its bundle id."""
        self.bin = pathlib.Path(bin_dir)
        self.process = process
        self.bundle_id = bundle_id
        self.env = {**os.environ, "DEMO_APP_NAME": process, "DEMO_BUNDLE_ID": bundle_id}
        # Every ax and ui call fails the take after this many seconds, rather than sitting there.
        self.call_timeout = 15
        self.light: LightHandle | None = None

    # -- ax, ui, display ---------------------------------------------------

    def ax_raw(self, *args) -> subprocess.CompletedProcess:
        try:
            return subprocess.run([self.bin / "ax", *map(str, args)], capture_output=True, text=True,
                                  env=self.env, timeout=self.call_timeout)
        except subprocess.TimeoutExpired:
            raise SystemExit(f"ax {' '.join(map(str, args))}: no answer in {self.call_timeout} s (the app may be hung)")

    def ax(self, *args) -> list[int]:
        # A webview rebuilds its tree as it renders: a miss is retried briefly.
        for _ in range(20):
            out = self.ax_raw(*args)
            if out.returncode == 0:
                return [int(v) for v in out.stdout.split()]
            time.sleep(0.25)
        raise SystemExit(f"ax {' '.join(map(str, args))}: {out.stderr.strip()}")

    def ui(self, *args) -> None:
        # A drag's own duration (ms) is in its args; the time-out leaves room for it.
        try:
            subprocess.run([self.bin / "ui", *map(str, args)], check=True, timeout=self.call_timeout + 30)
        except subprocess.TimeoutExpired:
            raise SystemExit(f"ui {' '.join(map(str, args))}: no answer in {self.call_timeout + 30} s")

    def start_light(self) -> LightHandle:
        """Starts the menu-bar recording light. `status` updates it; `Take` turns it red."""
        if self.light is None:
            proc = subprocess.Popen([self.bin / "light"], stdin=subprocess.PIPE, text=True, bufsize=1)
            self.light = LightHandle(proc)
            self.light.set("drive", "starting")
        return self.light

    def status(self, text: str) -> None:
        """Names the current step on the light, keeping its colour (red while recording)."""
        if self.light is not None:
            self.light.set(self.light.state, text)

    def stop_light(self) -> None:
        if self.light is not None:
            self.light.close()
            self.light = None

    def mock(self, spec_path: pathlib.Path | str) -> MockHandle:
        """Starts `mock` on a spec: a sketched dialog floating over the app, which
        catches the clicks. Drive it with `show`, `wait_screen`, `close`."""
        proc = subprocess.Popen([self.bin / "mock", str(spec_path)], stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, text=True, bufsize=1)
        return MockHandle(proc)

    def click(self, name: str, n: int = 1) -> None:
        x, y, *_ = self.ax("find", name, n)
        self.ui("click", x, y)

    def slide(self, label: str, to: float, n: int = -1, ms: int = 1400) -> None:
        """Drags the slider after the text `label` to fraction `to` of its track."""
        thumb, y, x0, w = self.ax("slider", label, n)
        self.ui("drag", thumb, y, round(x0 + to * w), y, ms)

    def display(self, *size) -> list[int]:
        """With no size, the main display's mode: w h pixelW pixelH. With one,
        switches to its 2x mode first."""
        out = subprocess.run([self.bin / "display", *map(str, size)], capture_output=True, text=True)
        if out.returncode:
            raise SystemExit(f"display {' '.join(map(str, size))}: {out.stderr.strip()}")
        return [int(v) for v in out.stdout.split()]

    @contextlib.contextmanager
    def display_restored(self) -> Iterator[list[int]]:
        """Puts the display back as it was however the run ends, with the menu-bar
        recording light on for the whole run."""
        before = self.display()
        self.start_light()
        try:
            yield before
        finally:
            self.stop_light()
            self.display(*before[:2])

    # -- System Events -----------------------------------------------------

    def _osa(self, script: str, **kw) -> subprocess.CompletedProcess:
        return subprocess.run(["osascript", "-e", script], capture_output=True, text=True, **kw)

    def _bar_item(self, bar: str) -> str:
        return f'menu bar item {_osa_quote(bar)} of menu bar 1'

    def menu(self, bar: str, item: str, *, note: Callable[[str], None] | None = None) -> None:
        """Clicks a menu item by name. `note` (a Take's) captions it."""
        if note:
            note(f"{bar} › {item}")
        script = (f'tell application "System Events" to tell process {_osa_quote(self.process)} to '
                  f'click menu item {_osa_quote(item)} of menu 1 of {self._bar_item(bar)}')
        out = self._osa(script)
        if out.returncode:
            raise SystemExit(f"menu {bar} › {item}: {out.stderr.strip()}")

    def menu_path(self, bar: str, submenu: str, item: str, *, note: Callable[[str], None] | None = None) -> None:
        """Clicks an item one level down: File › Export › Map as PDF…"""
        if note:
            note(f"{bar} › {submenu} › {item}")
        script = (f'tell application "System Events" to tell process {_osa_quote(self.process)} to '
                  f'click menu item {_osa_quote(item)} of menu 1 of menu item {_osa_quote(submenu)} '
                  f'of menu 1 of {self._bar_item(bar)}')
        out = self._osa(script)
        if out.returncode:
            raise SystemExit(f"menu {bar} › {submenu} › {item}: {out.stderr.strip()}")

    def menu_marked(self, bar: str, item: str) -> bool:
        """Whether a toggle item carries a check mark."""
        script = (f'tell application "System Events" to tell process {_osa_quote(self.process)} to get value of '
                  f'attribute "AXMenuItemMarkChar" of menu item {_osa_quote(item)} of menu 1 of {self._bar_item(bar)}')
        mark = self._osa(script).stdout.strip()
        return mark not in ("", "missing value")

    def frontmost(self) -> None:
        self._osa(f'tell application "System Events" to tell process {_osa_quote(self.process)} to set frontmost to true')

    def keystroke(self, text: str) -> None:
        """Types `text` through System Events. Unlike `ui type`/`ui key`, these reach a
        Save panel: it is a remote service window, and `ui key`'s Return and Cmd chords
        never arrive there (found on Map & Territory, 2026-11-04)."""
        self._osa(f'tell application "System Events" to keystroke {_osa_quote(text)}', check=True)

    def key_code(self, code: int, *mods: str) -> None:
        """A key by code through System Events, with modifiers ("command", "shift",
        "option", "control"): Return is 36, Escape 53."""
        using = f' using {{{", ".join(m + " down" for m in mods)}}}' if mods else ""
        self._osa(f'tell application "System Events" to key code {code}{using}', check=True)

    def save_panel(self, path: pathlib.Path | str, settle: float = 1.0) -> None:
        """Saves through the open Save panel to `path`: the folder typed into Go to Folder
        (a leading "/" opens it), then the name over the selected one. The folder must
        exist; Go to Folder ignores Return on a path that doesn't. Wait for the app's own
        sign of the save afterwards, never a fixed time."""
        path = pathlib.Path(path)
        time.sleep(settle)  # the panel slides in
        # "/" opens Go to Folder, and what is typed while its sheet comes up is lost
        self.keystroke("/")
        time.sleep(settle)
        self.keystroke(f"{path.parent}/".lstrip("/"))
        time.sleep(settle)  # Go to Folder suggests before it takes Return
        self.key_code(36)
        time.sleep(settle)
        self.key_code(0, "command")  # "a": the whole name, extension too
        self.keystroke(path.name)
        time.sleep(0.4)
        self.key_code(36)

    def open_panel(self, path: pathlib.Path | str, settle: float = 1.0) -> None:
        """Opens `path` through the open Open panel. A folder (a folder chooser's) is typed
        whole into Go to Folder, then Return to choose it. A file's folder is typed into Go to
        Folder, then its name is typed to select it in the list, then Return to open it: Go to
        Folder completes a file's whole path to a longer sibling (`a.oblique` to the folder
        `a.oblique.splat/`, 2026-11-22). As `save_panel`, the "/" goes first."""
        path = pathlib.Path(path)
        time.sleep(settle)
        self.keystroke("/")
        time.sleep(settle)
        if path.is_dir():
            self.keystroke(str(path).lstrip("/"))
            time.sleep(settle)
            self.key_code(36)  # Go to
            time.sleep(settle)
            self.key_code(36)  # Open
            return
        self.keystroke(f"{path.parent}/".lstrip("/"))
        time.sleep(settle)  # Go to Folder suggests before it takes Return
        self.key_code(36)  # Go to: the folder
        time.sleep(settle)
        self.keystroke(path.name)  # type-select: the file, not a longer sibling
        time.sleep(settle)
        self.key_code(36)  # Open

    def window(self, x: int, y: int, w: int, h: int) -> list[int]:
        """Moves and sizes the main window (leaving full screen): x y w h in points."""
        return self.ax("window", x, y, w, h)

    def stage(self, screen=(2056, 1329), window=(1920, 1200), menu_bar=38) -> list[int]:
        """The display at `screen` points and the window at `window` in the
        middle of it, frontmost. Returns the window's frame, x y w h. The app
        is already running: launching it is the caller's (see `relaunch`).
        Wrap the run in `display_restored()`."""
        self.display(*screen)
        time.sleep(2.5)  # the display settles, and windows move to fit
        w, h = window
        x, y = (screen[0] - w) // 2, (screen[1] - h + menu_bar) // 2
        frame = self.window(x, y, w, h)
        if frame[2:] != [w, h]:
            raise SystemExit(f"the window is {frame[2]}x{frame[3]}, not {w}x{h}")
        self.frontmost()
        time.sleep(1)
        return frame

    # -- launching ---------------------------------------------------------

    def relaunch(self, cmd, ready: Callable[[], bool], kill: str | None = None,
                 log: pathlib.Path | str | None = None, cwd: pathlib.Path | str | None = None) -> None:
        """Kills the process named `kill` if given (unsaved work and all),
        starts `cmd` detached with its log in `log` (keep it outside any
        repo: a write under it can reload a webview), and polls `ready()`
        once a second for 5 minutes."""
        if kill:
            subprocess.run(["pkill", "-x", kill])
            for _ in range(40):
                if subprocess.run(["pgrep", "-x", kill], capture_output=True).returncode:
                    break
                time.sleep(0.25)
        log = pathlib.Path(log) if log else pathlib.Path(tempfile.gettempdir()) / "demo-run.log"
        with log.open("w") as f:
            subprocess.Popen(cmd, cwd=cwd, stdout=f, stderr=subprocess.STDOUT, start_new_session=True)
        for _ in range(300):
            time.sleep(1)
            if ready():
                return
        raise SystemExit(f"{self.process} didn't start in 5 minutes; see {log}")
