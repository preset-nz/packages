"""Cards rendered as web pages: `card.html`, the preset.nz website's print look, filled in and
screenshotted by headless Chrome to a PNG the size of the frame. The joined video then holds that
PNG for the card's seconds (`Card(image=…, fill=True)`).

Why a browser: the site's heading is CSS (two lines of Anton biting into each other, plates a
hair out of register, a soft shadow), and the ffmpeg overlays the cards had before read as a
cheap copy of it (Georg, 2026-11-22). The page uses the site's own rules, so the cards match it.

    python3 -m demokit.htmlcard out.png "Generated\\nparts" "OBLIQUE · PRESET.NZ" --font … --meta-font …
"""

from __future__ import annotations

import argparse
import base64
import dataclasses
import html
import pathlib
import subprocess
import tempfile

TEMPLATE = pathlib.Path(__file__).with_name("card.html")
CHROME = pathlib.Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")


@dataclasses.dataclass(frozen=True)
class Look:
    """The page's inks and type. Accents are the legend's three dots and the picture frame's
    second outline (the last); the ghosts are the plates' fringes, left and right."""

    font_display: str  # a TTF path: Anton
    font_meta: str  # a TTF path: IBM Plex Mono Light
    accents: tuple[str, str, str] = ("#5c8c8d", "#5a6a8f", "#715891")
    ghost_l: str = "rgba(116, 139, 184, 0.85)"
    ghost_r: str = "rgba(160, 110, 200, 0.8)"
    meta_ink: str = "#5c8c8d"
    size: int = 260  # the title's font size, px of the 1920 frame
    meta_size: int = 30


def data_url(path: str, kind: str) -> str:
    raw = pathlib.Path(path).expanduser().read_bytes()
    return f"data:{kind};base64,{base64.b64encode(raw).decode()}"


def page(look: Look, size: tuple[int, int], lines: list[str], meta: str,
         image: str | None = None, image_height: int = 760) -> str:
    """The card's HTML: a title of one or more lines (each its own line, the second indented and
    riding up into the first), the dots and the meta line; or, with `image`, the picture framed
    and the meta line under it."""
    esc = html.escape
    if image:
        body = (f'<div class="picture"><img src="{data_url(image, "image/png")}"></div>'
                f'<div class="picture-meta"><div class="meta">{esc(meta)}</div></div>')
    else:
        spans = "".join(f'<span data-word="{esc(t)}">{esc(t)}</span>' for t in lines)
        dots = '<div class="dots"><i></i><i></i><i></i></div>'
        body = (f'<div class="block"><div class="title">{spans}</div>{dots}'
                f'<div class="meta">{esc(meta)}</div></div><div class="rule"></div>')
    fields = {
        "font_display": data_url(look.font_display, "font/ttf"),
        "font_meta": data_url(look.font_meta, "font/ttf"),
        "a1": look.accents[0], "a2": look.accents[1], "a3": look.accents[2],
        "ghost_l": look.ghost_l, "ghost_r": look.ghost_r, "meta_ink": look.meta_ink,
        "width": str(size[0]), "height": str(size[1]),
        "size": str(look.size), "meta_size": str(look.meta_size),
        "image_height": str(image_height), "body": body,
    }
    out = TEMPLATE.read_text()
    for k, v in fields.items():
        out = out.replace("{{" + k + "}}", v)
    return out


def render(out: pathlib.Path | str, look: Look, size: tuple[int, int], lines: list[str],
           meta: str, image: str | None = None) -> pathlib.Path:
    """Writes the card as a PNG of exactly `size` px."""
    out = pathlib.Path(out)
    if not CHROME.exists():
        raise SystemExit(f"htmlcard needs Google Chrome at {CHROME}")
    with tempfile.TemporaryDirectory() as tmp:
        src = pathlib.Path(tmp) / "card.html"
        src.write_text(page(look, size, lines, meta, image))
        subprocess.run([str(CHROME), "--headless=new", "--disable-gpu", "--hide-scrollbars",
                        "--force-device-scale-factor=1", f"--window-size={size[0]},{size[1]}",
                        f"--screenshot={out}", "--virtual-time-budget=2000", src.as_uri()],
                       check=True, capture_output=True, timeout=60)
    return out


def main(argv=None) -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("out")
    ap.add_argument("text", help="the title; \\n between lines")
    ap.add_argument("meta")
    ap.add_argument("--font", required=True)
    ap.add_argument("--meta-font", required=True)
    ap.add_argument("--image")
    ap.add_argument("--size", default="1920x1200")
    a = ap.parse_args(argv)
    w, h = map(int, a.size.split("x"))
    render(a.out, Look(a.font, a.meta_font), (w, h), a.text.split("\\n"), a.meta, a.image)


if __name__ == "__main__":
    main()
