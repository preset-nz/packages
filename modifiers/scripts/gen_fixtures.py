# Writes fixtures/ for preset-modifiers' hatch module from Oblique's kernel.
#
#   ~/rhizomatic-preset/worktrees/oblique/main/sidecar/.venv/bin/python -I \
#       scripts/gen_fixtures.py ~/rhizomatic-preset/worktrees/oblique/main/sidecar
#
# Every config runs through Oblique's native kernel AND its NumPy reference,
# and the two must agree to the byte (the oracle is the anchor, so a stale
# oblique_kernels build can't slip in). Run it only to change the matrix: a
# moved byte is a behaviour change, and the crate has to follow it on purpose.
#
# Writes:
#   fixtures/tones/<name>.bin     little-endian f32 tone fields, W x H row-major
#   fixtures/outputs.bin          every config's coverage, little-endian, back to back
#   fixtures/fixtures.json        the configs, their dtype and offset in outputs.bin
#   fixtures/specs.bin + specs.json   the resolved specs (cos/sin, cross geometry,
#                                 neighbour offsets) as little-endian f64, in the
#                                 layout of preset_modifiers::hatch::Spec::dump
import json
import os
import sys

import numpy as np

SIDECAR = os.path.expanduser(sys.argv[1])
sys.path.insert(0, SIDECAR)
from ops import hatch as H  # noqa: E402

assert H._kernels.available(), "oblique_kernels is not available"

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "fixtures")
W, HT = 64, 48
os.makedirs(os.path.join(OUT, "tones"), exist_ok=True)

BASE = dict(pattern="lines", layers=2, spacing=8.0, angle=45.0, weight=1.0, pen=1.0,
            cross_size=1.0, cross_aspect=1.0, jitter=0.0, seed=0)


def tones():
    y, x = np.mgrid[0:HT, 0:W].astype(np.float64)
    grad = (x + y) / (W + HT - 2)
    blotch = 0.5 + 0.5 * np.sin(x * 0.21) * np.cos(y * 0.17)
    return {
        "grad": np.clip(grad, 0, 1).astype("<f4"),
        "dark": np.clip(0.35 + 0.65 * grad, 0, 1).astype("<f4"),
        "blotch": np.clip(blotch, 0, 1).astype("<f4"),
    }


def C(name, tone, **kw):
    return dict(name=name, tone=tone, params={**BASE, **kw})


CONFIGS = []
for layers in (1, 2, 3, 4):
    CONFIGS.append(C(f"lines-l{layers}", "grad", pattern="lines", layers=layers, spacing=7.0, angle=20.0, seed=3))
    CONFIGS.append(C(f"lines-l{layers}-jitter", "blotch", pattern="lines", layers=layers, spacing=6.5, angle=33.0, jitter=0.45, seed=11))
    CONFIGS.append(C(f"dashes-l{layers}", "dark", pattern="dashes", layers=layers, spacing=6.0, angle=0.0, seed=5))
    CONFIGS.append(C(f"stipple-l{layers}", "grad", pattern="stipple", layers=layers, spacing=6.0, angle=15.0, seed=9))
    CONFIGS.append(C(f"crosses-l{layers}", "blotch", pattern="crosses", layers=layers, spacing=9.0, angle=45.0, seed=1))
CONFIGS += [
    C("lines-pen", "dark", pattern="lines", layers=1, spacing=5.0, angle=0.0, pen=0.4),
    C("lines-weight", "grad", pattern="lines", layers=3, spacing=8.0, angle=90.0, weight=0.6, seed=2),
    C("dashes-jitter", "blotch", pattern="dashes", layers=2, spacing=7.5, angle=30.0, jitter=0.6, seed=77),
    C("dashes-pen-jitter", "grad", pattern="dashes", layers=1, spacing=6.0, angle=60.0, jitter=0.3, pen=0.5, seed=8),
    C("stipple-seed", "grad", pattern="stipple", layers=1, spacing=4.0, angle=0.0, seed=123456),
    C("stipple-weight", "dark", pattern="stipple", layers=2, spacing=8.0, angle=45.0, weight=0.7, seed=4),
    C("crosses-aspect-l1", "grad", pattern="crosses", layers=1, spacing=8.0, angle=0.0, cross_size=1.6, cross_aspect=2.0),
    C("crosses-aspect-l2", "blotch", pattern="crosses", layers=2, spacing=8.0, angle=20.0, cross_size=1.4, cross_aspect=1.5),
    C("crosses-aspect-l3", "dark", pattern="crosses", layers=3, spacing=7.0, angle=45.0, cross_size=1.3, cross_aspect=2.5, pen=0.6),
    C("crosses-small-l2", "grad", pattern="crosses", layers=2, spacing=10.0, angle=45.0, cross_size=0.6),
    C("crosses-jitter-l1", "blotch", pattern="crosses", layers=1, spacing=8.0, angle=10.0, jitter=0.5, seed=6),
    C("crosses-jitter-l2", "blotch", pattern="crosses", layers=2, spacing=8.0, angle=10.0, jitter=0.5, seed=6),
    C("crosses-jitter-l4", "dark", pattern="crosses", layers=4, spacing=7.0, angle=60.0, jitter=0.8, cross_size=1.2, seed=19),
    C("crosses-pen-l2", "grad", pattern="crosses", layers=2, spacing=9.0, angle=45.0, pen=0.3),
]


def reference_spec(p):
    # The layout of Spec::dump: layers, then per layer cos, sin, reach, w_close,
    # h0, n, n x (di, dj, in_bar1, in_bar2), the offsets a sorted union.
    cell = p["pattern"] in ("crosses", "stipple")
    out = [float(p["layers"])]
    for k in range(p["layers"]):
        theta_deg = p["angle"] if cell else p["angle"] + H._LAYER_ANGLE_OFFSETS[k]
        theta = np.deg2rad(theta_deg)
        out += [float(np.float32(np.cos(theta))), float(np.float32(np.sin(theta)))]
        reach = w_close = h0 = 0.0
        o1 = o2 = []
        if p["pattern"] == "crosses":
            reach, w_close, h0, _, _ = H._cross_geometry(k, p["spacing"])
            pad = p["jitter"] * p["spacing"] / 2.0
            o1 = H._bar_offsets(k, 1, p["cross_size"] * p["cross_aspect"], p["pen"], p["spacing"], pad=pad)
            o2 = H._bar_offsets(k, 2, p["cross_size"], p["pen"], p["spacing"], pad=pad)
        union = sorted(set(o1) | set(o2))
        out += [float(reach), float(w_close), float(h0), float(len(union))]
        for di, dj in union:
            out += [float(di), float(dj), float((di, dj) in set(o1)), float((di, dj) in set(o2))]
    return out


def check_against_build_spec(p, flat):
    # While Oblique still has _build_spec, it must agree with the reference above.
    if not hasattr(H, "_build_spec"):
        return
    s = H._build_spec(p["pattern"], p["layers"], p["spacing"], p["angle"], p["weight"], p["pen"],
                      p["cross_size"], p["cross_aspect"], p["jitter"], p["seed"])
    want = [float(p["layers"])]
    for L in s["layer"]:
        union = sorted(set(L["offsets1"]) | set(L["offsets2"]))
        want += [L["cos_t"], L["sin_t"], L["reach"], L["w_close"], L["h0"], float(len(union))]
        for di, dj in union:
            want += [float(di), float(dj), float((di, dj) in set(L["offsets1"])), float((di, dj) in set(L["offsets2"]))]
    assert want == flat, p


def coverage(t, p, kernel):
    return np.asarray(H._coverage(t, HT, W, p["pattern"], p["layers"], p["spacing"], p["angle"], p["weight"],
                                  p["pen"], p["cross_size"], p["cross_aspect"], p["jitter"], p["seed"],
                                  use_kernel=kernel))


tone = tones()
for name, t in tone.items():
    t.tofile(os.path.join(OUT, "tones", f"{name}.bin"))

blob = bytearray()
index = []
for c in CONFIGS:
    p = c["params"]
    t = tone[c["tone"]]
    a = coverage(t, p, True)
    b = coverage(t, p, False)
    assert a.dtype == b.dtype and np.array_equal(a, b), f"kernel and NumPy reference disagree on {c['name']}"
    assert a.dtype in (np.float32, np.float64)
    data = a.astype(a.dtype.newbyteorder("<")).tobytes()
    index.append(dict(c, w=W, h=HT, dtype=str(a.dtype), offset=len(blob), length=len(data)))
    blob += data
open(os.path.join(OUT, "outputs.bin"), "wb").write(bytes(blob))
json.dump(index, open(os.path.join(OUT, "fixtures.json"), "w"), indent=1)

# Resolved specs: the matrix, an angle sweep, and a dense crosses sweep.
specs = [c["params"] for c in CONFIGS]
for pattern in ("lines", "dashes", "crosses", "stipple"):
    for angle in range(0, 181, 5):
        specs.append({**BASE, "pattern": pattern, "layers": 4, "angle": float(angle), "spacing": 6.0})
for angle in (0.0, 0.1, 17.3, 89.9, 90.0, 133.7, 180.0):
    specs.append({**BASE, "pattern": "lines", "layers": 3, "angle": angle})
for spacing in (2.0, 4.08, 6.72, 9.6, 13.44, 31.0):
    for cs in (0.25, 1.0, 1.6, 3.0):
        for asp in (1.0, 2.5):
            for pen in (0.2, 1.0):
                for jit in (0.0, 0.7):
                    specs.append({**BASE, "pattern": "crosses", "layers": 2, "spacing": spacing,
                                  "cross_size": cs, "cross_aspect": asp, "pen": pen, "jitter": jit})
flat_all = bytearray()
spec_index = []
for p in specs:
    flat = reference_spec(p)
    check_against_build_spec(p, flat)
    data = np.array(flat, "<f8").tobytes()
    spec_index.append(dict(params=p, offset=len(flat_all) // 8, count=len(flat)))
    flat_all += data
open(os.path.join(OUT, "specs.bin"), "wb").write(bytes(flat_all))
json.dump(spec_index, open(os.path.join(OUT, "specs.json"), "w"))
print(len(CONFIGS), "configs,", len(specs), "specs,", len(blob), "+", len(flat_all), "bytes")
print({c["name"]: c["dtype"] for c in index if c["dtype"] != "float32"}.keys())
