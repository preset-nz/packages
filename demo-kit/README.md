# demo-kit

Tools that drive a real app window from outside, record it and cut the take into a demo video. Dev tooling for the preset.nz desktop apps: not published anywhere, and nothing in it ships in an app. Each app keeps only its choreography; plan and decisions are in the guidance repo, `projects/demo-kit/`.

Swift tools in `swift/`, built to `../target/demo/`:

| Tool | Usage |
|---|---|
| `ax` | `ax dump [filter]`, `ax find <name> [n]`, `ax next <name> <role> [n]`, `ax slider <label> [n]`, `ax window [x y w h]`. Finds the app from `DEMO_BUNDLE_ID` or `DEMO_APP_NAME` (either matching); exits with a message when neither is set |
| `ui` | `ui move x y`, `click`, `dclick`, `drag x1 y1 x2 y2 [ms]`, `type "text"`, `key <code> [cmd\|shift\|opt\|ctrl…]`, `hold <code> <ms>`, `scroll x y dy [steps]`, `pos` |
| `rec` | `rec <out.mov> <seconds> [x y w h] [--no-audio]`: ScreenCaptureKit, 2×, 60 fps, with system audio unless `--no-audio` |
| `display` | `display` prints the mode; `display <w> <h>` switches to that 2× mode, for this login |
| `mock` | `mock <spec.json>`: a sketched dialog floating over the app, catching its own clicks. stdin: `show <n>`, `move x y w h`, `hide`, `quit`; stdout: `screen <n>` on each change. Escape or a closed stdin exits |
| `light` | `light`: a recording light in the menu bar. stdin: `rec <step>` (red), `drive <step>` (amber, driving without recording), `idle <step>` (grey), `quit`. The title shows seconds since the last line, with `?` past 30 s. `Tools.display_restored()` keeps it on for a run; `Take` and `Tools.status()` feed it |
| `label` | `label <text> <out.png> <height px> [background hex\|-] [text hex] [font] [font file\|-] [tracking em]`: a caption plate as a PNG. A font file is registered for `label` alone (never installed); an unknown font name fails rather than falling back |

`demokit/` is Python 3.11+, standard library only but for the clip checker: `Tools` (the tools and System Events menus, `stage`, `relaunch`, `display_restored`), `Take` (records, and writes `<out>.json`) and `edit` (cuts the take).

## How an app calls it

By path. The app's `just` recipe builds the tools, then runs its own script:

```
just -f ../../packages/main/demo-kit/justfile build     # or `just demo-kit::build` from packages/
python3 scripts/demo/<app>_demo.py
```

```python
import sys, pathlib
sys.path.insert(0, str(pathlib.Path.home() / "rhizomatic-preset/worktrees/packages/main/demo-kit"))
from demokit.tools import Tools
from demokit.take import Take
from demokit.edit import edit

tools = Tools(BIN, process="shard", bundle_id="nz.preset.shard")
with tools.display_restored():
    frame = tools.stage()
    with Take(tools, out, frame, audio=True, meta={"product": "Shard", "commit": "abc1234"}) as take:
        tools.menu("View", "Patch", note=take.note)
        take.chapter("Shaping the bass")
        with take.wait("The model thinking"):
            ...
edit(out, title="…", description="…")
```

Launching the app (its command and readiness probe) and canvas mapping stay in the app. A Save panel is a remote service window: `ui key` never reaches it, so `Tools.save_panel(path)` drives it through System Events (`keystroke`, `key_code`).

`edit(..., end_still=("end.png", 3))` holds an image after the last frame (letterboxed on #1a1a1a, the mark over it, silence under it with audio). `python3 -m demokit.edit <take.mov> [--plate hex] [--title …] [--end-still PATH --end-seconds N]` recuts from the `.json`.

## Shots and cards

A take recorded as shots (each continuing from the app file the shot before it saved, so one shot can be recorded again on its own) is cut shot by shot with `edit`, then joined with `edit_shots(parts, out, title=…, description=…)`. `parts` is the ordered list of the cut shots (`-edit.mp4`) and `Card`s, so a later half (another app's shots, its own cards) slots in anywhere. The joined file carries each shot's chapters moved to where it starts, a chapter per titled card, and a poster from the last card.

A `Card` holds a line (`text`), a picture (`image`, a PNG: the finished page, say) and a small `meta` line, any of them, stacked and centred for `seconds`. Its `CardStyle` sets the look: by default the captions' plate on #1a1a1a with the mark; `plate="-"` sets the line as type alone, in any font (`font_file` registers a font that isn't installed, for `label` only), with a short rule of `accents` between the line and the meta line. Flat colours, no texture, so H.264 keeps the cards clean. `CardStyle.from_dict` reads one from a take's JSON.

## Mock dialogs

`mock` floats a planned dialog, drawn in Balsamiq, over the real app during a take. The panel is borderless, non-activating and above normal windows; a click lands on the sketch and never on the app below.

```json
{"frame": [x, y, w, h],
 "screens": [{"image": "/abs/1-prompt.png", "hotspots": [{"rect": [x, y, w, h], "goto": 1}]}],
 "start": 0}
```

`frame` is in screen points, top-left origin, like `ax window`. Each PNG is a Balsamiq export, 1x or 2x, aspect-fitted into the frame; a hotspot `rect` is in that PNG's pixel space. A click in a hotspot crossfades (150 ms) to its `goto` screen and prints `screen <n>`; `goto: -1` quits (put one on the dialog's close box: Escape doesn't reach a non-activating panel); a click elsewhere does nothing. Hotspots usually come from the Balsamiq file's Button controls that link to another wireframe: `python3 -m demokit.bmpr_hotspots file.bmpr exports/ spec.json` writes the spec from the `.bmpr` and a folder of `<wireframe name>.png` exports (its docstring has the crop assumption).

From a take: `m = tools.mock("spec.json")`, then `m.show(n)`, `m.wait_screen(n, timeout)` (a click through a hotspot reports the same line), `m.close()`.

## The take file

Times are seconds from the recording's start.

```json
{
  "waits": [[12.0, 40.5, "The model thinking"]],
  "captions": [[3.2, "View › Patch", 1.8]],
  "chapters": [[0.0, "The empty session"]],
  "audio": true,
  "meta": {"product": "Shard", "version": "0.1.0", "commit": "abc1234", "date": "2026-11-04T10:00:00+13:00"}
}
```

Each wait is sped up under its own `▶▶ 6×  <label>` plate and is a chapter of its own; captions inside a wait are dropped. With `"audio": false` the edit has no audio chain and no silence check.

## Recipes

`just demo-kit::build` compiles the tools when their source is newer. `just demo-kit::check` typechecks the Swift and runs the Python tests (`unittest`, no ffmpeg).

`just demo-kit::check-clip <clip.mp4> [--bar 1.6]` checks a finished clip: length, loudness and peak, black stretches, hard cuts, and flashing by the broadcast rule (no more than three flashes in a second over a quarter of the picture). It exits 1 over the limit. It needs `uv` and `ffmpeg`, and it's our own meter, not a certified test.
