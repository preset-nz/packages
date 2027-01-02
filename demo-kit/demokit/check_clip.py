"""Checks a finished clip before anyone looks at it: flashing, loudness, black stretches, hard cuts.

    uv run --with numpy python -m demokit.check_clip clip.mp4 [--bar 1.6]

Exits 1 when the picture flashes more than three times in a second. The rule is
the broadcast one: a flash is a pair of opposite changes in luminance of 10% or
more, the darker side under 0.8, over a quarter of the picture; the same for
saturated red. This is our own meter, not a certified test.
"""

import argparse
import re
import subprocess
import sys

import numpy as np

WIDTH, HEIGHT, FPS = 96, 60, 60
LIMIT = 3


def light_and_red(rgb):
    """Relative luminance (0 to 1) and the saturated red measure, per pixel."""
    v = rgb / 255.0
    lin = np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)
    red = np.clip((lin[..., 0] - lin[..., 1] - lin[..., 2]) * 320, 0, None)
    red *= lin[..., 0] / np.maximum(lin.sum(-1), 1e-6) >= 0.8
    return lin @ [0.2126, 0.7152, 0.0722], red


def swings(signal, step, dark):
    """Where each pixel has moved by `step` from its last extreme, in alternating directions.

    `signal` is frames by pixels. A slow fade counts once, and a pixel that keeps
    brightening counts once, so a cut isn't counted several times over.
    """
    extreme, way = signal[0].copy(), np.zeros(signal.shape[1])
    out = np.zeros(signal.shape, bool)
    for i, now in enumerate(signal[1:], 1):
        in_range = np.minimum(now, extreme) < dark
        up = (now - extreme >= step) & in_range & (way <= 0)
        down = (extreme - now >= step) & in_range & (way >= 0)
        out[i] = up | down
        way = np.where(up, 1, np.where(down, -1, way))
        kept = np.where(way > 0, np.maximum(extreme, now), np.where(way < 0, np.minimum(extreme, now), extreme))
        extreme = np.where(out[i], now, kept)
    return out


def flashes(signal, step, dark, fps=FPS):
    """For every frame, the flashes in the second up to it, over the busiest quarter of the picture."""
    hit = swings(signal, step, dark).astype(np.int32)
    total = np.vstack([np.zeros((1, hit.shape[1]), np.int32), hit.cumsum(0)])
    quarter = hit.shape[1] // 4
    return np.array([np.sort(total[i + 1] - total[max(0, i - fps + 1)])[-quarter] / 2 for i in range(len(hit))])


def hard_cuts(light):
    d = np.abs(np.diff(light, axis=0)).mean(1)
    return sum(d[i] > 0.06 and d[i] >= d[max(0, i - 5) : i + 6].max() for i in range(len(d)))


def frames(path):
    cmd = ["ffmpeg", "-v", "error", "-i", path, "-vf", f"fps={FPS},scale={WIDTH}:{HEIGHT}:flags=area"]
    raw = subprocess.run([*cmd, "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], capture_output=True, check=True).stdout
    return np.frombuffer(raw, np.uint8).reshape(-1, WIDTH * HEIGHT, 3)


def sound_and_black(path):
    cmd = ["ffmpeg", "-hide_banner", "-i", path, "-vf", "blackdetect=d=0.15", "-af", "ebur128=peak=true", "-f", "null", "-"]
    log = subprocess.run(cmd, capture_output=True, text=True).stderr
    if "Audio:" not in log:  # the sound filter fails on a silent clip
        log = subprocess.run([*cmd[:6], "-f", "null", "-"], capture_output=True, text=True).stderr
    loud = re.findall(r"^\s+I:\s+(\S+) LUFS", log, re.M)
    peak = re.findall(r"^\s+Peak:\s+(\S+) dBFS", log, re.M)
    black = re.findall(r"black_start:(\S+) black_end:(\S+)", log)
    return (loud[-1] if loud else None), (peak[-1] if peak else None), black


def main(argv=None):
    a = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    a.add_argument("clip")
    a.add_argument("--bar", type=float, help="seconds in a bar: also print the worst flashing bar by bar")
    a = a.parse_args(argv)
    light, red = light_and_red(frames(a.clip))
    loud, peak, black = sound_and_black(a.clip)
    print(f"length    {len(light) / FPS:.2f} s")
    print(f"sound     {loud} LUFS, peak {peak} dBFS" if loud else "sound     none")
    print("black     " + (", ".join(f"{s} to {e} s" for s, e in black) or "none"))
    print(f"hard cuts {hard_cuts(light)}")
    over = False
    for name, signal, step, dark in (("light", light, 0.1, 0.8), ("red", red, 20, np.inf)):
        f = flashes(signal, step, dark)
        over |= f.max() > LIMIT
        print(f"flashes   {name}: worst {f.max():g} a second at {f.argmax() / FPS:.1f} s, over {LIMIT} for {(f > LIMIT).sum() / FPS:.1f} s")
        if a.bar:
            n = round(a.bar * FPS)
            print("          by bar: " + " ".join(f"{f[i : i + n].max():g}" for i in range(0, len(f), n)))
    print("TOO MUCH FLASHING" if over else "ok")
    return int(over)


if __name__ == "__main__":
    sys.exit(main())
