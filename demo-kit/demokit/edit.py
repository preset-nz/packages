"""Cuts a take into a demo video: waits sped up under a plate, captions on the
same plate, the preset.nz mark, halved to H.264 for every browser, with title,
credits and chapters, a poster, and a silence check.

    python3 -m demokit.edit <take.mov> [--plate hex] [--title ...]

recuts from the take's `.json` (see take.py). The pure functions (`at`,
`plates`, `chapter_marks`, `chapters_text`, `filter_graph`, `join_marks`,
`join_graph`) need no ffmpeg.

A take recorded as shots, each cut on its own, is joined by `edit_shots`, with
title, intermission and end cards between them (`Card`).
"""

import argparse
import dataclasses
import datetime
import json
import pathlib
import subprocess
import sys

BIN = pathlib.Path(__file__).resolve().parents[2] / "target" / "demo"
PLATE = "49a8b3"  # ux-kit's dark primary: the captions' plate
# Until preset.nz has a logo: its name, lower left, on every frame.
MARK = ("preset.nz", "ffffff80", "DINAlternate-Bold")

Wait = tuple[float, float, str]
# The share of the frame an end still fills (see filter_graph).
STILL_FILL = 0.7


def removed(waits: list[Wait], speed: float, upto: float = float("inf")) -> float:
    """Seconds the speed-up takes off the waits that end by `upto`."""
    return sum((b - a) * (1 - 1 / speed) for a, b, _ in waits if b <= upto)


def at(waits: list[Wait], speed: float, t: float) -> float:
    """A time in the take, in the edit: through every wait before it."""
    for a, b, _ in waits:
        if a < t < b:
            return a - removed(waits, speed, a) + (t - a) / speed
    return t - removed(waits, speed, t)


def plates(waits: list[Wait], captions, speed: float) -> list[tuple[str, float, float]]:
    """(text, start, end) in the edit: a plate per wait, then each caption
    shifted, the ones inside a wait dropped."""
    out = []
    for a, b, label in waits:
        text = f"▶▶ {speed:g}×  {label}" if label else f"▶▶ {speed:g}×"
        start = at(waits, speed, a)
        out.append((text, start, start + (b - a) / speed))
    for t, text, shown in captions:
        if any(a < t < b for a, b, _ in waits):
            continue
        out.append((text, at(waits, speed, t), at(waits, speed, t) + shown))
    return out


def chapter_marks(waits: list[Wait], chapters, speed: float) -> list[tuple[float, str]]:
    """The take's chapters mapped through `at`, and each wait as its own."""
    marks = [(at(waits, speed, t), title) for t, title in chapters]
    marks += [(at(waits, speed, a), f"{label}, at {speed:g}×" if label else f"At {speed:g}×") for a, _, label in waits]
    return sorted(marks, key=lambda m: m[0])


def chapters_text(marks: list[tuple[float, str]], end: float) -> str:
    """An ffmetadata file of chapters, each running to the next."""
    lines = [";FFMETADATA1"]
    for (start, title), nxt in zip(marks, [m[0] for m in marks[1:]] + [end]):
        lines += ["[CHAPTER]", "TIMEBASE=1/1000", f"START={round(start * 1000)}", f"END={round(nxt * 1000)}", f"title={title}"]
    return "\n".join(lines) + "\n"


def plate_texts(shown) -> list[str]:
    """The distinct plate texts in order: input i+1 of ffmpeg is plate i."""
    return list(dict.fromkeys(text for text, _, _ in shown))


def filter_graph(waits: list[Wait], speed: float, audio: bool, shown,
                 end_stills=(), size: tuple[int, int] | None = None) -> str:
    """The -filter_complex string. Inputs: 0 the take, 1..n the plates (in
    `plate_texts` order), n+1 the mark, then the end stills in order (each a
    looped image of its seconds, `end_stills` = [(path, seconds)], `size` the
    take's frame in pixels). Outputs [v], and [a] with audio. 2N+1 segments
    for N waits (an empty one is left out), plus one per still, each
    letterboxed on #1a1a1a and given silence of its length."""
    segs = []  # (start, end or None, fast)
    pos = 0.0
    for a, b, _ in sorted(waits):
        if a > pos:
            segs.append((pos, a, False))
        segs.append((a, b, True))
        pos = b
    segs.append((pos, None, False))

    parts, joined = [], ""
    for i, (s, e, fast) in enumerate(segs):
        span = f"{s:.3f}:{e:.3f}" if e is not None else f"{s:.3f}"
        pts = f"(PTS-STARTPTS)/{speed:g}" if fast else "PTS-STARTPTS"
        parts.append(f"[0:v]trim={span},setpts={pts}[v{i}]")
        joined += f"[v{i}]"
        if audio:
            tempo = f",atempo=2,atempo={speed / 2:g}" if fast else ""
            parts.append(f"[0:a]atrim={span},asetpts=PTS-STARTPTS{tempo}[a{i}]")
            joined += f"[a{i}]"
    count = len(segs)
    if end_stills and size is None:
        raise ValueError("an end still needs the take's size")
    for k, (_, secs) in enumerate(end_stills):
        w, h = size
        still = len(plate_texts(shown)) + 2 + k
        # 70% of the frame, centred: the mark in the lower left then sits on the plain
        # background, not half across the page's edge
        bw, bh = round(w * STILL_FILL) // 2 * 2, round(h * STILL_FILL) // 2 * 2
        parts.append(f"[{still}:v]scale={bw}:{bh}:force_original_aspect_ratio=decrease,"
                     f"pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=0x1a1a1a,setsar=1,fps=60,"
                     f"trim=duration={secs:g},setpts=PTS-STARTPTS[vS{k}]")
        joined += f"[vS{k}]"
        if audio:
            parts.append(f"anullsrc=r=48000:cl=stereo,atrim=duration={secs:g},asetpts=PTS-STARTPTS[aS{k}]")
            joined += f"[aS{k}]"
        count += 1
    out = "[vc][a]" if audio else "[vc]"
    parts.append(f"{joined}concat=n={count}:v=1:a={1 if audio else 0}{out}")

    index = {text: i + 1 for i, text in enumerate(plate_texts(shown))}
    last = "vc"
    for i, (text, start, end) in enumerate(shown):
        parts.append(f"[{last}][{index[text]}:v]overlay=x=(W-w)/2:y=H-h-96:enable='between(t,{start:.3f},{end:.3f})'[o{i}]")
        last = f"o{i}"
    parts.append(f"[{last}][{len(index) + 1}:v]overlay=x=80:y=H-h-80[mk]")
    parts.append("[mk]scale=trunc(iw/4)*2:trunc(ih/4)*2:flags=lanczos,fps=60,format=yuv420p[v]")
    return ";".join(parts)


def duration(video: pathlib.Path) -> float:
    out = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", video],
                         capture_output=True, text=True, check=True)
    return float(out.stdout)


def video_length(video: pathlib.Path) -> float:
    """The video stream's own length, which can end before the file's (the poster must fall
    inside it: a seek past the last frame writes nothing)."""
    out = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=duration",
                          "-of", "csv=p=0", video], capture_output=True, text=True, check=True)
    try:
        return float(out.stdout.strip())
    except ValueError:
        return duration(video)


def frame_size(video: pathlib.Path) -> tuple[int, int]:
    out = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height",
                          "-of", "csv=p=0:s=x", video], capture_output=True, text=True, check=True)
    w, h = out.stdout.strip().split("x")
    return int(w), int(h)


def edit(raw, take: dict | None = None, *, plate: str = PLATE, speed: float = 6, title: str,
         description: str, poster_at: float | None = None, end_stills=(),
         bin_dir: pathlib.Path | str = BIN) -> pathlib.Path:
    """Cuts `raw` (a .mov) by its take (default: the `.json` beside it) into
    `<raw>-edit.mp4` and `<raw>-poster.jpg`. `poster_at` is a time in the
    take; by default 4 s past the last chapter's start. `end_stills` is
    [(png path, seconds)]: each image, scaled into the take's frame on #1a1a1a,
    held in turn after the last frame with the mark over it."""
    raw = pathlib.Path(raw)
    bin_dir = pathlib.Path(bin_dir)
    if take is None:
        take = json.loads(raw.with_suffix(".json").read_text())
    waits = sorted((float(a), float(b), label) for a, b, label in take.get("waits", []))
    captions = [(float(t), c, float(d)) for t, c, d in take.get("captions", [])]
    audio = bool(take.get("audio", True))
    meta = take.get("meta", {})
    date = meta.get("date") or datetime.datetime.now().astimezone().isoformat(timespec="seconds")
    out = raw.with_name(raw.stem + "-edit.mp4")

    shown = plates(waits, captions, speed)
    labels = bin_dir / "labels"
    labels.mkdir(parents=True, exist_ok=True)
    inputs = []
    for i, text in enumerate(plate_texts(shown)):
        png = labels / f"{i}.png"
        # At the take's 2x: 52 px high in the edit, 48 px off the bottom.
        subprocess.run([bin_dir / "label", text, png, "104", plate], check=True)
        inputs += ["-i", png]
    mark = labels / "mark.png"
    # 154 px at the take's 2x: 77 px high in the edit, 40 px in from the corner.
    subprocess.run([bin_dir / "label", MARK[0], mark, "154", "-", MARK[1], MARK[2]], check=True)
    inputs += ["-i", mark]
    for path, secs in end_stills:
        inputs += ["-loop", "1", "-framerate", "60", "-t", f"{secs:g}", "-i", str(path)]
    graph = filter_graph(waits, speed, audio, shown, end_stills, frame_size(raw) if end_stills else None)

    length = duration(raw) - removed(waits, speed) + sum(secs for _, secs in end_stills)
    marks = chapter_marks(waits, take.get("chapters", []), speed)
    chapter_args = []
    if marks:
        chapter_file = bin_dir / "chapters.txt"
        chapter_file.write_text(chapters_text(marks, length))
        idx = len(plate_texts(shown)) + 2 + len(end_stills)
        inputs += ["-i", chapter_file]
        chapter_args = ["-map_metadata", str(idx), "-map_chapters", str(idx)]

    tags = {
        "title": title,
        "artist": "preset.nz",
        "copyright": f"© {date[:4]} preset.nz",
        "date": date[:10],
        "creation_time": date,
        "description": description,
        "comment": f"Recorded by just demo at {meta.get('commit', 'unknown')}.",
    }
    audio_args = (["-map", "[a]", "-metadata:s:a", "handler_name=Audio", "-metadata:s:a", "language=zxx",
                   "-c:a", "aac", "-b:a", "128k"] if audio else ["-an"])
    subprocess.run(
        ["ffmpeg", "-hide_banner", "-v", "error", "-y", "-i", raw, *inputs,
         "-filter_complex", graph, "-map", "[v]", *chapter_args,
         *[x for k, val in tags.items() for x in ("-metadata", f"{k}={val}")],
         "-metadata:s:v", "handler_name=Video", *audio_args,
         "-c:v", "libx264", "-preset", "slow", "-crf", "23", "-profile:v", "high",
         "-movflags", "+faststart", out],
        check=True,
    )

    poster = raw.with_name(raw.stem + "-poster.jpg")
    if poster_at is not None:
        when = at(waits, speed, poster_at)
    elif marks:
        when = marks[-1][0] + 4
    else:
        when = length / 2
    when = max(0.0, min(when, length - 0.1, video_length(out) - 0.25))
    subprocess.run(["ffmpeg", "-hide_banner", "-v", "error", "-y", "-ss", f"{when:.2f}", "-i", out,
                    "-frames:v", "1", "-q:v", "3", poster], check=True)
    print(f"{raw}\n{out} ({out.stat().st_size / 1e6:.1f} MB)\n{poster}")
    if audio:
        quiet(out)
    return out


def quiet(video: pathlib.Path) -> None:
    """Says where the take is silent for 4 s or more, so a take that lost
    its sound is caught before anyone watches it."""
    log = subprocess.run(
        ["ffmpeg", "-hide_banner", "-i", video, "-vn", "-af", "silencedetect=n=-60dB:d=4", "-f", "null", "-"],
        capture_output=True, text=True,
    ).stderr
    gaps = [line.split("] ")[1] for line in log.splitlines() if "silence_start" in line or "silence_end" in line]
    print("silent: " + ("; ".join(gaps) if gaps else "nowhere"))


# -- shots, joined -------------------------------------------------------------


@dataclasses.dataclass(frozen=True)
class CardStyle:
    """How cards look. The default is the captions' own: the line on a rounded plate in ux-kit's
    primary, on #1a1a1a, with the mark. `plate` "-" sets the line as type alone (a font, its
    file when it isn't installed: `label` registers it for itself only, and tracking in em),
    with an optional small `meta` line under it and a short rule of `accents` between them.
    Sizes are px in the joined frame. Flat colour only: no texture, nothing H.264 smears."""

    background: str = "1a1a1a"
    ink: str = "071417"
    plate: str = PLATE
    font: str = "-"
    font_file: str = "-"
    size: int = 96  # a plate's height, or the type's size with no plate
    tracking: float = 0.0
    uppercase: bool = False
    meta_ink: str = "ffffff"
    meta_font: str = "-"
    meta_font_file: str = "-"
    meta_size: int = 28
    meta_tracking: float = 0.0
    accents: tuple[str, ...] = ()
    mark: bool = True
    # The website's print look (Georg, 2026-11-22: "cards should be more like the webpage"):
    # the line again in other inks behind it, a little out of register, as (ink, dx, dy) px;
    shadows: tuple[tuple[str, int, int], ...] = ()
    # crosshair register marks in the corners, and a hand-ruled double line across the foot
    # of a card without a picture, in `marks_ink`;
    marks: bool = False
    marks_ink: str = "111010"
    # a picture outlined in the first ink, with a second outline in the other, offset.
    frame: tuple[str, ...] = ()

    @classmethod
    def from_dict(cls, d: dict | None) -> "CardStyle":
        d = dict(d or {})
        for key in ("accents", "frame"):
            if key in d:
                d[key] = tuple(d[key])
        if "shadows" in d:
            d["shadows"] = tuple(tuple(x) for x in d["shadows"])
        return cls(**{k: (os_path(v) if k.endswith("font_file") else v) for k, v in d.items()})


def os_path(v: str) -> str:
    return v if v == "-" else str(pathlib.Path(v).expanduser())


@dataclasses.dataclass(frozen=True)
class Card:
    """A held frame between shots: a line (`text`), a picture (`image`, a PNG), a small `meta`
    line, any of them, centred in a stack on the style's background for `seconds`. `size`
    overrides the style's for the line. `chapter` names it in the joined file's chapters
    (default: its text; none when that is empty too)."""

    text: str = ""
    seconds: float = 3.0
    image: str | None = None
    meta: str = ""
    chapter: str | None = None
    size: int | None = None
    style: CardStyle = CardStyle()
    # the picture is the whole card, edge to edge (a card rendered elsewhere: `htmlcard`)
    fill: bool = False

    def title(self) -> str:
        return self.chapter if self.chapter is not None else self.text


# The gaps in a card's stack, as shares of the frame's height: after the picture, after the line,
# after the rule. The rule's bars.
CARD_GAPS = (0.05, 0.035, 0.03)
RULE = (44, 6, 8)  # one bar's width and height, the space between bars, px


def card_layout(card: Card, size: tuple[int, int], line: tuple[int, int] | None,
                meta: tuple[int, int] | None, image: tuple[int, int] | None) -> dict:
    """Where a card's parts go, in px of the frame `size`, from their own sizes (None: not on
    this card): the picture scaled to fit (`STILL_FILL` of the frame, less the room the lines
    take), then the line, the rule (only between a line and a meta line) and the meta line,
    stacked and centred. Returns {"image": (x, y, w, h), "line": (x, y), "rule": [(x, y, w, h,
    colour)], "meta": (x, y)} with only the parts the card has."""
    w, h = size
    if card.fill and image:
        return {"image": (0, 0, w, h)}
    accents = card.style.accents if line and meta else ()
    bar_w, bar_h, bar_gap = RULE
    rule = (len(accents) * bar_w + (len(accents) - 1) * bar_gap, bar_h) if accents else None
    g_img, g_line, g_rule = (round(f * h) for f in CARD_GAPS)
    rest = []  # (key, (w, h), gap before it)
    if line:
        rest.append(("line", line, g_img))
    if rule:
        rest.append(("rule", rule, g_line))
    if meta:
        rest.append(("meta", meta, g_rule if rule else g_line if line else g_img))
    placed: dict = {}
    img = None
    if image:
        room = sum(sz[1] + gap for _, sz, gap in rest)
        bw, bh = w * STILL_FILL, h * STILL_FILL - room
        k = min(bw / image[0], bh / image[1])
        img = (round(image[0] * k) // 2 * 2, round(image[1] * k) // 2 * 2)
    else:
        rest = [(key, sz, gap if i else 0) for i, (key, sz, gap) in enumerate(rest)]
    total = (img[1] if img else 0) + sum(sz[1] + gap for _, sz, gap in rest)
    y = (h - total) // 2
    if img:
        placed["image"] = ((w - img[0]) // 2, y, *img)
        y += img[1]
    for key, (iw, ih), gap in rest:
        y += gap
        if key == "rule":
            x = (w - iw) // 2
            placed["rule"] = [(x + i * (bar_w + bar_gap), y, bar_w, bar_h, c) for i, c in enumerate(accents)]
        else:
            placed[key] = ((w - iw) // 2, y)
        y += ih
    return placed


def card_inputs(parts: list) -> list[dict]:
    """Per card, in order, the input numbers of its line, meta line and picture (None for a part
    it hasn't): after the shots, each card's in that order, then the mark."""
    nxt = sum(1 for p in parts if not isinstance(p, Card))
    out = []
    for p in parts:
        if isinstance(p, Card):
            got = {}
            for key, has in (("line", p.text), ("meta", p.meta), ("image", p.image)):
                got[key] = nxt if has else None
                nxt += 1 if has else 0
            got["shadows"] = []
            for _ in p.style.shadows if p.text else ():
                got["shadows"].append(nxt)
                nxt += 1
            out.append(got)
    return out


def join_marks(parts: list, durations: list[float], chapters: list[list[tuple[float, str]]]) -> list[tuple[float, str]]:
    """The joined file's chapters: each shot's own (`chapters[i]`, times in that shot) moved to
    where the shot starts, and a chapter per titled card. `parts` is the ordered list of shot
    paths and `Card`s, `durations` each part's length."""
    marks, start = [], 0.0
    for part, length, own in zip(parts, durations, chapters):
        if isinstance(part, Card):
            if part.title():
                marks.append((start, part.title()))
        else:
            marks += [(start + t, title) for t, title in own]
        start += length
    return marks


def join_graph(parts: list, size: tuple[int, int], fps: int = 60, audio: list[bool] | None = None,
               durations: list[float] | None = None, layouts: list[dict] | None = None) -> str:
    """The -filter_complex string that joins `parts` (shot paths and `Card`s, in order) into
    [v] (and [a] when any shot has sound: `audio[i]` per part, a card or a silent shot then gets
    silence of its length, `durations[i]`). Inputs: each shot, then per card its line, meta line
    and picture PNGs (`card_inputs`), then the mark. `layouts[k]` is card k's `card_layout`.
    Every shot is fitted to `size` (letterboxed on black), at `fps`, SAR 1, yuv420p, so clips
    cut at different sizes still concatenate."""
    w, h = size
    audio = audio or [False] * len(parts)
    sound = any(audio)
    inputs = card_inputs(parts)
    layouts = layouts or [{} for _ in inputs]
    cards = [p for p in parts if isinstance(p, Card)]
    mark = sum(1 for p in parts if not isinstance(p, Card)) + sum(
        sum(v is not None for k, v in i.items() if k != "shadows") + len(i["shadows"])
        for i in inputs)
    fit = (f"scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:"
           f"color=black,setsar=1,fps={fps},format=yuv420p")
    out, joined = [], ""
    marked = [k for k, c in enumerate(cards) if c.style.mark]
    if marked:
        # one mark input for every card that shows it: 77 px high, 40 px in from the corner
        out.append(f"[{mark}:v]scale=trunc(iw/4)*2:trunc(ih/4)*2,split={len(marked)}"
                   + "".join(f"[mk{k}]" for k in marked))
    shot_i = card_i = 0
    for i, p in enumerate(parts):
        if not isinstance(p, Card):
            out.append(f"[{shot_i}:v]{fit},setpts=PTS-STARTPTS[p{i}]")
            joined += f"[p{i}]"
            if sound:
                if audio[i]:
                    out.append(f"[{shot_i}:a]aresample=48000,asetpts=PTS-STARTPTS[q{i}]")
                else:
                    if durations is None:
                        raise ValueError("a silent shot among sounding ones needs the durations")
                    out.append(f"anullsrc=r=48000:cl=stereo,atrim=duration={durations[i]:.3f},"
                               f"asetpts=PTS-STARTPTS[q{i}]")
                joined += f"[q{i}]"
            shot_i += 1
            continue
        lay, ins, secs = layouts[card_i], inputs[card_i], f"{p.seconds:g}"
        out.append(f"color=c=0x{p.style.background}:s={w}x{h}:r={fps}:d={secs}[bg{i}]")
        last = f"bg{i}"
        if ins["image"] is not None:
            x, y, iw, ih = lay.get("image") or (None, None, round(w * STILL_FILL) // 2 * 2,
                                                round(h * STILL_FILL) // 2 * 2)
            out.append(f"[{ins['image']}:v]scale={iw}:{ih}" + ("" if x is not None else
                       ":force_original_aspect_ratio=decrease") + f"[im{i}]")
            pos = f"x={x}:y={y}" if x is not None else "x=(W-w)/2:y=(H-h)/2"
            out.append(f"[{last}][im{i}]overlay={pos}[ci{i}]")
            last = f"ci{i}"
        for j, sh in enumerate(ins["shadows"]):
            ink, dx, dy = p.style.shadows[j]
            x, y = lay.get("line") or ("(W-w)/2", "(H-h)/2")
            sx, sy = (x + dx, y + dy) if isinstance(x, int) else (f"{x}+{dx}", f"{y}+{dy}")
            out.append(f"[{last}][{sh}:v]overlay=x={sx}:y={sy}[cs{j}_{i}]")
            last = f"cs{j}_{i}"
        for key in ("line", "meta"):
            if ins[key] is None:
                continue
            x, y = lay.get(key) or ("(W-w)/2", "(H-h)/2")
            out.append(f"[{last}][{ins[key]}:v]overlay=x={x}:y={y}[c{key[0]}{i}]")
            last = f"c{key[0]}{i}"
        boxes = "".join(f",drawbox=x={x}:y={y}:w={bw}:h={bh}:color=0x{c}:t=fill"
                        for x, y, bw, bh, c in lay.get("rule", []) + print_marks(p, (w, h), lay))
        boxes += "".join(f",drawbox=x={x}:y={y}:w={bw}:h={bh}:color=0x{c}:t={t}"
                         for x, y, bw, bh, c, t in picture_frames(p, lay))
        tail = f"[{last}]"
        if card_i in marked:
            tail = f"[{last}][mk{card_i}]overlay=x=40:y=H-h-40"
        else:
            tail += "null"
        out.append(f"{tail}{boxes},setsar=1,format=yuv420p,trim=duration={secs},setpts=PTS-STARTPTS[p{i}]")
        joined += f"[p{i}]"
        if sound:
            out.append(f"anullsrc=r=48000:cl=stereo,atrim=duration={secs},asetpts=PTS-STARTPTS[q{i}]")
            joined += f"[q{i}]"
        card_i += 1
    outs = "[v][a]" if sound else "[v]"
    out.append(f"{joined}concat=n={len(parts)}:v=1:a={1 if sound else 0}{outs}")
    return ";".join(out)


MARK_IN, MARK_ARM, MARK_T = 56, 26, 2  # the crosshairs: centre in from the corner, arm, weight
FRAME_PAD, FRAME_OFFSET = 14, 12  # the picture's outline: its margin, the second one's offset


def print_marks(card: Card, size: tuple[int, int], lay: dict) -> list[tuple[int, int, int, int, str]]:
    """The register marks in the corners, and the double rule across a card's foot (not under a
    picture): (x, y, w, h, colour) boxes, filled."""
    st = card.style
    if not st.marks:
        return []
    w, h, c = *size, st.marks_ink
    out = []
    for cx, cy in ((MARK_IN, MARK_IN), (w - MARK_IN, MARK_IN), (MARK_IN, h - MARK_IN),
                   (w - MARK_IN, h - MARK_IN)):
        out.append((cx - MARK_ARM, cy - MARK_T // 2, 2 * MARK_ARM, MARK_T, c))
        out.append((cx - MARK_T // 2, cy - MARK_ARM, MARK_T, 2 * MARK_ARM, c))
    if "image" not in lay:
        y = round(h * 0.84)
        out.append((120, y, w - 240, 3, c))  # the site's rule, and its second pass, a hair off
        out.append((150, y + 6, w - 280, 2, c))
    return out


def picture_frames(card: Card, lay: dict) -> list[tuple[int, int, int, int, str, int]]:
    """A picture's outline in the frame's first ink and an offset one in its second, like the
    site's app cards: (x, y, w, h, colour, thickness) boxes, outlined."""
    if not card.style.frame or "image" not in lay:
        return []
    x, y, iw, ih = lay["image"]
    p = FRAME_PAD
    out = [(x - p, y - p, iw + 2 * p, ih + 2 * p, card.style.frame[0], 3)]
    if len(card.style.frame) > 1:
        o = FRAME_OFFSET
        out.append((x - p + o, y - p + o, iw + 2 * p, ih + 2 * p, card.style.frame[1], 3))
    return out


def png_size(path: pathlib.Path) -> tuple[int, int]:
    """A PNG's width and height, from its header."""
    with open(path, "rb") as f:
        head = f.read(24)
    return int.from_bytes(head[16:20], "big"), int.from_bytes(head[20:24], "big")


def render_card(card: Card, k: int, labels: pathlib.Path, bin_dir: pathlib.Path) -> dict:
    """Makes card k's line and meta line PNGs with `label`; returns their paths."""
    st, got = card.style, {}
    if card.text:
        text = card.text.upper() if st.uppercase else card.text
        png = labels / f"card-{k}-line.png"
        subprocess.run([bin_dir / "label", text, png, str(card.size or st.size), st.plate, st.ink,
                        st.font, st.font_file, f"{st.tracking:g}"], check=True)
        got["line"] = png
        for j, (ink, _dx, _dy) in enumerate(st.shadows):
            png = labels / f"card-{k}-shadow-{j}.png"
            subprocess.run([bin_dir / "label", text, png, str(card.size or st.size), st.plate, ink,
                            st.font, st.font_file, f"{st.tracking:g}"], check=True)
            got[f"shadow{j}"] = png
    if card.meta:
        png = labels / f"card-{k}-meta.png"
        subprocess.run([bin_dir / "label", card.meta, png, str(st.meta_size), "-", st.meta_ink,
                        st.meta_font, st.meta_font_file, f"{st.meta_tracking:g}"], check=True)
        got["meta"] = png
    return got


def chapters_of(video: pathlib.Path) -> list[tuple[float, str]]:
    """A cut file's own chapters (start, title), as `edit` wrote them."""
    out = subprocess.run(["ffprobe", "-v", "error", "-show_chapters", "-of", "json", video],
                         capture_output=True, text=True, check=True)
    return [(float(c["start_time"]), c.get("tags", {}).get("title", ""))
            for c in json.loads(out.stdout).get("chapters", [])]


def has_audio(video: pathlib.Path) -> bool:
    out = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries", "stream=index",
                          "-of", "csv=p=0", video], capture_output=True, text=True, check=True)
    return bool(out.stdout.strip())


def edit_shots(parts: list, out, *, title: str, description: str, date: str | None = None,
               commit: str = "unknown", poster_at: float | None = None,
               bin_dir: pathlib.Path | str = BIN) -> pathlib.Path:
    """Joins shots cut by `edit` (their `-edit.mp4`s) and `Card`s, in the order given, into
    `out` (.mp4) and `<out>-poster.jpg`, at the first shot's size. The chapters are the shots'
    own, moved to where each starts, plus one per titled card. `poster_at` is a time in the
    joined file; by default half a second into the last card, else the middle."""
    out = pathlib.Path(out)
    bin_dir = pathlib.Path(bin_dir)
    shots = [pathlib.Path(p) for p in parts if not isinstance(p, Card)]
    if not shots:
        raise ValueError("edit_shots needs at least one shot")
    size = frame_size(shots[0])
    date = date or datetime.datetime.now().astimezone().isoformat(timespec="seconds")
    durations, chapters, audio = [], [], []
    for p in parts:
        if isinstance(p, Card):
            durations.append(p.seconds)
            chapters.append([])
            audio.append(False)
        else:
            durations.append(duration(pathlib.Path(p)))
            chapters.append(chapters_of(pathlib.Path(p)))
            audio.append(has_audio(pathlib.Path(p)))
    labels = bin_dir / "labels"
    labels.mkdir(parents=True, exist_ok=True)
    inputs = [x for s in shots for x in ("-i", s)]
    layouts, k = [], 0
    for p in parts:
        if not isinstance(p, Card):
            continue
        made = render_card(p, k, labels, bin_dir)
        for key in ("line", "meta"):
            if key in made:
                inputs += ["-i", made[key]]
        if p.image:
            inputs += ["-i", str(p.image)]
        for j in range(len(p.style.shadows) if p.text else 0):
            inputs += ["-i", made[f"shadow{j}"]]
        layouts.append(card_layout(p, size, png_size(made["line"]) if "line" in made else None,
                                   png_size(made["meta"]) if "meta" in made else None,
                                   png_size(pathlib.Path(p.image)) if p.image else None))
        k += 1
    mark = labels / "mark.png"
    subprocess.run([bin_dir / "label", MARK[0], mark, "154", "-", MARK[1], MARK[2]], check=True)
    inputs += ["-i", mark]
    graph = join_graph(parts, size, audio=audio, durations=durations, layouts=layouts)

    length = sum(durations)
    marks = join_marks(parts, durations, chapters)
    chapter_args = []
    if marks:
        chapter_file = bin_dir / "chapters-joined.txt"
        chapter_file.write_text(chapters_text(marks, length))
        idx = len(inputs) // 2
        inputs += ["-i", chapter_file]
        chapter_args = ["-map_metadata", str(idx), "-map_chapters", str(idx)]
    tags = {
        "title": title,
        "artist": "preset.nz",
        "copyright": f"© {date[:4]} preset.nz",
        "date": date[:10],
        "creation_time": date,
        "description": description,
        "comment": f"Recorded by just demo at {commit}, in {len(shots)} shots.",
    }
    sound = any(audio)
    audio_args = (["-map", "[a]", "-metadata:s:a", "handler_name=Audio", "-metadata:s:a", "language=zxx",
                   "-c:a", "aac", "-b:a", "128k"] if sound else ["-an"])
    subprocess.run(
        ["ffmpeg", "-hide_banner", "-v", "error", "-y", *inputs,
         "-filter_complex", graph, "-map", "[v]", *chapter_args,
         *[x for key, val in tags.items() for x in ("-metadata", f"{key}={val}")],
         "-metadata:s:v", "handler_name=Video", *audio_args,
         "-c:v", "libx264", "-preset", "slow", "-crf", "23", "-profile:v", "high",
         "-movflags", "+faststart", out],
        check=True,
    )
    poster = out.with_name(out.stem + "-poster.jpg")
    if poster_at is None:
        last_card = max((i for i, p in enumerate(parts) if isinstance(p, Card)), default=None)
        poster_at = sum(durations[:last_card]) + 0.5 if last_card is not None else length / 2
    when = max(0.0, min(poster_at, length - 0.1, video_length(out) - 0.25))
    subprocess.run(["ffmpeg", "-hide_banner", "-v", "error", "-y", "-ss", f"{when:.2f}", "-i", out,
                    "-frames:v", "1", "-q:v", "3", poster], check=True)
    print(f"{out} ({out.stat().st_size / 1e6:.1f} MB, {duration(out):.1f} s)\n{poster}")
    return out


def main(argv=None) -> None:
    ap = argparse.ArgumentParser(description="Recut a take from its .json.")
    ap.add_argument("take", type=pathlib.Path, help="the raw .mov; its .json sits beside it")
    ap.add_argument("--plate", default=PLATE, help="plate colour, hex (default %(default)s)")
    ap.add_argument("--speed", type=float, default=6)
    ap.add_argument("--title")
    ap.add_argument("--description")
    ap.add_argument("--end-still", type=pathlib.Path, action="append", default=[],
                    help="a PNG held after the last frame; repeat for several, shown in turn")
    ap.add_argument("--end-seconds", type=float, default=3, help="how long each still is held (default %(default)s)")
    ap.add_argument("--poster-at", type=float, help="a time in the take, in seconds")
    a = ap.parse_args(argv)
    meta = json.loads(a.take.with_suffix(".json").read_text()).get("meta", {})
    product = meta.get("product", a.take.stem)
    edit(a.take, plate=a.plate, speed=a.speed, title=a.title or f"{product}: a demo",
         description=a.description or meta.get("description", f"{product} {meta.get('version', '')}".strip()),
         poster_at=a.poster_at,
         end_stills=[(str(p), a.end_seconds) for p in a.end_still])


if __name__ == "__main__":
    sys.exit(main())
