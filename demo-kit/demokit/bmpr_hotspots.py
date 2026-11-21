"""A mock spec from a Balsamiq file: `python3 -m demokit.bmpr_hotspots file.bmpr pngs/ out.json`.

Standard library only. Reads the .bmpr (a SQLite database) read-only: the RESOURCES rows of
kind "mockup" are the wireframes, in `order`; each one's DATA is JSON with
mockup.controls.control[]. A Button whose properties.href.ID is another wireframe's resource ID
becomes a hotspot that goes to that wireframe's screen.

`pngs/` holds one export per wireframe, named `<wireframe name>.png` (any 1x or 2x).

Assumption, to check against a real export: Balsamiq crops an export to the bounding box of the
controls. So a control's position in the image is its x/y minus the wireframe's origin (the
TitleWindow's x/y, or else the smallest x/y of any control), and the image is the wireframe's
bounding box scaled by png width / box width. The rect written is in the PNG's pixel space,
which is what `mock` reads. If an export is not cropped this way, hotspots land offset.

`--frame x y w h` sets where the panel goes (screen points); by default 100 100 and the first
screen's box size. `--types Button,Label` (or `--any`) widens which controls may link:
Balsamiq lets many controls carry an href.
"""

import argparse
import json
import pathlib
import sqlite3
import struct
import sys


def png_size(path: pathlib.Path) -> tuple[int, int]:
    head = path.read_bytes()[:24]
    if head[:8] != b"\x89PNG\r\n\x1a\n" or head[12:16] != b"IHDR":
        raise SystemExit(f"{path}: not a PNG")
    return struct.unpack(">II", head[16:24])


def _num(c: dict, key: str) -> float:
    v = c.get(key)
    if v in (None, "", "-1"):
        v = c.get("measured" + key.upper())
    return float(v or 0)


def wireframes(bmpr: pathlib.Path) -> list[dict]:
    """The mockups in order: {id, name, order, controls}."""
    db = sqlite3.connect(f"file:{bmpr}?mode=ro", uri=True)
    try:
        out = []
        for rid, attrs, data in db.execute("SELECT ID, ATTRIBUTES, DATA FROM RESOURCES"):
            a = json.loads(attrs)
            if a.get("kind") != "mockup" or a.get("trashed"):
                continue
            controls = json.loads(data)["mockup"]["controls"].get("control", [])
            out.append({"id": rid, "name": a["name"], "order": a.get("order", 0), "controls": controls})
    finally:
        db.close()
    return sorted(out, key=lambda w: w["order"])


def build_spec(bmpr, pngs, frame=None, types=("Button",)) -> dict:
    pngs = pathlib.Path(pngs)
    wfs = wireframes(pathlib.Path(bmpr))
    index = {w["id"]: i for i, w in enumerate(wfs)}
    screens, first_box = [], None
    for w in wfs:
        image = (pngs / f"{w['name']}.png").resolve()
        if not image.exists():
            raise SystemExit(f"no export for wireframe {w['name']!r}: expected {image}")
        cs = w["controls"]
        if not cs:
            raise SystemExit(f"wireframe {w['name']!r} has no controls")
        title = next((c for c in cs if c["typeID"] == "TitleWindow"), None)
        ox = float(title["x"]) if title else min(float(c["x"]) for c in cs)
        oy = float(title["y"]) if title else min(float(c["y"]) for c in cs)
        bw = max(float(c["x"]) + _num(c, "w") for c in cs) - ox
        bh = max(float(c["y"]) + _num(c, "h") for c in cs) - oy
        pw, ph = png_size(image)
        sx, sy = pw / bw, ph / bh
        first_box = first_box or (bw, bh)
        hotspots = []
        for c in cs:
            href = (c.get("properties") or {}).get("href")
            target = index.get(href.get("ID")) if isinstance(href, dict) else None
            if target is None or (types and c["typeID"] not in types):
                continue
            hotspots.append({"rect": [round((float(c["x"]) - ox) * sx), round((float(c["y"]) - oy) * sy),
                                      round(_num(c, "w") * sx), round(_num(c, "h") * sy)], "goto": target})
        screens.append({"image": str(image), "hotspots": hotspots})
    frame = list(frame) if frame else [100, 100, round(first_box[0]), round(first_box[1])]
    return {"frame": frame, "screens": screens, "start": 0}


def main(argv=None) -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("bmpr")
    ap.add_argument("pngs", help="folder of <wireframe name>.png exports")
    ap.add_argument("out", help="spec JSON to write")
    ap.add_argument("--frame", nargs=4, type=float, metavar=("X", "Y", "W", "H"))
    ap.add_argument("--types", default="Button", help="comma-separated control types that link")
    ap.add_argument("--any", action="store_true", help="any control with an href links")
    a = ap.parse_args(argv)
    spec = build_spec(a.bmpr, a.pngs, a.frame, () if a.any else tuple(a.types.split(",")))
    pathlib.Path(a.out).write_text(json.dumps(spec, indent=2) + "\n")
    print(f"{len(spec['screens'])} screens, {sum(len(s['hotspots']) for s in spec['screens'])} hotspots -> {a.out}")


if __name__ == "__main__":
    sys.exit(main())
