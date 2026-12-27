"""Draws the README's "How it works" graphic, and the logo.

Writes docs/media/how-it-works-dark.svg, how-it-works-light.svg and logo.svg.
The README picks one with <picture> and prefers-color-scheme.

Run from anywhere: python docs/media/source/how_it_works.py
"""
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent
APP = OUT.parents[1] / "app" / "ui" / "public"

LO, MID, HI = "#ff5c38", "#ffc04a", "#86dcf2"
SCREEN, SCREEN_LINE = "#101113", "#26272b"
FONT = "-apple-system,BlinkMacSystemFont,'Segoe UI','Noto Sans',Helvetica,Arial,sans-serif"

PALETTES = {
    "dark": dict(card="#1b1c1e", raised="#2e2f33", line="#34353a", text="#f2f0ea", sub="#9a9994", flow="#75767d",
                 key="#f2f0ea", key_text="#17181a", good="#7fd49a"),
    "light": dict(card="#f3f3ef", raised="#ffffff", line="#d0d0ca", text="#1a1b1d", sub="#55565a", flow="#8a8a83",
                  key="#1a1b1d", key_text="#f4f2ec", good="#1f7a3f"),
}

W, H = 960, 312
TOP, TALL = 24, 190


def shape(i, n, seed=0.0):
    """Low, middle and high of a shot at bar i, each 0 to 1: a hard start and a long, dark tail."""
    t = i / n
    wobble = 0.82 + 0.18 * math.sin(i * 1.9 + seed) * math.cos(i * 0.73 + seed * 2)
    return (wobble * math.exp(-3.0 * t), wobble * math.exp(-4.6 * t) * 0.78, wobble * math.exp(-8.5 * t) * 0.62)


def wave(x, y, w, h, n, seed=0.0, moving=False):
    step, out = w / n, []
    for i in range(n):
        for level, colour in zip(shape(i, n, seed), (LO, MID, HI)):
            half = max(0.6, level * h / 2)
            moves = f' class="bar" style="animation-delay:{i * 0.022:.2f}s"' if moving else ""
            out.append(f'<rect{moves} x="{x + i * step:.1f}" y="{y - half:.1f}" '
                       f'width="{step * 0.62:.1f}" height="{2 * half:.1f}" rx="{step * 0.3:.1f}" fill="{colour}"/>')
    return "".join(out)


def text(x, y, words, size, fill, weight=400, anchor="middle"):
    return (f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-family="{FONT}" font-size="{size}" '
            f'font-weight="{weight}" fill="{fill}">{words}</text>')


def card(x, w, p):
    return f'<rect x="{x}" y="{TOP}" width="{w}" height="{TALL}" rx="12" fill="{p["card"]}" stroke="{p["line"]}"/>'


def screen(x, y, w, h):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="7" fill="{SCREEN}" stroke="{SCREEN_LINE}"/>'


def caption(cx, title, sub, p):
    return text(cx, TOP + TALL + 32, title, 16, p["text"], 650) + text(cx, TOP + TALL + 53, sub, 13, p["sub"])


def arrow(x1, x2, p):
    y = TOP + TALL / 2
    return (f'<path class="flow" d="M{x1} {y}H{x2 - 3}" stroke="{p["flow"]}" stroke-width="2" stroke-linecap="round"/>'
            f'<path d="M{x2 - 8} {y - 5}L{x2 - 2} {y}L{x2 - 8} {y + 5}" stroke="{p["flow"]}" stroke-width="2" '
            f'stroke-linecap="round" stroke-linejoin="round" fill="none"/>')


def pick(x, w, p):
    out = [card(x, w, p)]
    for i, name in enumerate(["Popular packs", "Built-in sounds", "Your own files", "Cuts from a video"]):
        y = TOP + 12 + i * 42.5
        first = i == 0
        out.append(f'<rect x="{x + 10}" y="{y}" width="{w - 20}" height="38" rx="7" fill="{p["raised"] if first else "none"}"'
                   + (f' stroke="{p["line"]}"' if first else "") + "/>")
        out.append(screen(x + 17, y + 7, 44, 24) + wave(x + 21, y + 19, 37, 18, 12, i * 1.7))
        out.append(text(x + 70, y + 23.5, name, 12.5, p["text"], 600 if first else 450, "start"))
    return "".join(out)


def knob(x, y, turn, p):
    a = math.radians(-225 + 270 * turn)
    return (f'<circle cx="{x}" cy="{y}" r="12" fill="{p["raised"]}" stroke="{p["flow"]}" stroke-width="1.6"/>'
            f'<path d="M{x + 3 * math.cos(a):.1f} {y + 3 * math.sin(a):.1f}L{x + 9 * math.cos(a):.1f} {y + 9 * math.sin(a):.1f}" '
            f'stroke="{p["text"]}" stroke-width="2.2" stroke-linecap="round"/>')


def tune(x, w, p):
    out = [card(x, w, p), screen(x + 12, TOP + 12, w - 24, 104), wave(x + 20, TOP + 64, w - 40, 84, 42, 0.6, True)]
    for i, (name, turn) in enumerate([("Punch", 0.7), ("Bass", 0.82), ("Treble", 0.4), ("Room", 0.2)]):
        cx = x + 12 + (w - 24) * (i + 0.5) / 4
        out.append(knob(cx, TOP + 141, turn, p) + text(cx, TOP + 172, name, 11, p["sub"], 500))
    return "".join(out)


def hear(x, w, p):
    l, t, r, b = x + 12, TOP + 12, x + w - 12, TOP + TALL - 12
    cx, cy = (l + r) / 2, t + 78
    out = [card(x, w, p), screen(l, t, r - l, b - t), f'<clipPath id="room"><rect x="{l}" y="{t}" width="{r - l}" height="{b - t}" rx="7"/></clipPath>', '<g clip-path="url(#room)">']
    back = (cx - 26, cy - 20, cx + 26, cy + 20)
    for px, py, bx, by in [(l, t, back[0], back[1]), (r, t, back[2], back[1]), (l, b, back[0], back[3]), (r, b, back[2], back[3])]:
        out.append(f'<path d="M{px} {py}L{bx} {by}" stroke="#3b3c41" stroke-width="1.2"/>')
    # The low, middle and high of the shot, on their way down the walls.
    for i, colour in enumerate((LO, MID, HI)):
        k = 0.30 + 0.24 * i
        side = lambda a, z: a + (z - a) * k
        x1, y1, x2, y2 = side(l, back[0]), side(t, back[1]), side(r, back[2]), side(b, back[3])
        out.append(f'<rect class="ring" style="animation-delay:{0.16 * i:.2f}s" x="{x1:.1f}" y="{y1:.1f}" width="{x2 - x1:.1f}" '
                   f'height="{y2 - y1:.1f}" fill="none" stroke="{colour}" stroke-width="{3.4 - i * 0.7:.1f}"/>')
    out.append(f'<rect x="{back[0]}" y="{back[1]}" width="52" height="40" fill="#18191c" stroke="#3b3c41"/>')
    out.append(f'<circle cx="{cx}" cy="{cy - 7}" r="4.5" fill="#f2f0ea"/><path d="M{cx - 8} {cy + 17}v-10a8 8 0 0 1 16 0v10z" fill="#f2f0ea"/>')
    # The gun, low and to the right.
    out.append(f'<g transform="translate({cx + 17} {cy + 27}) rotate(33)" fill="#5d5e65" stroke="{SCREEN}" stroke-width="1.5" stroke-linejoin="round">'
               '<path d="M0 3h30v7H0z"/><path d="M28 0h62l14 6v14H28z"/><path d="M34-8h7l3 8H31zM74-7h10v7H70z"/>'
               '<path d="M48 20h15l5 26-14 3z"/></g></g>')
    return "".join(out)


def play(x, w, p):
    cx = x + w / 2
    return "".join([
        card(x, w, p),
        f'<rect class="press" x="{x + 22}" y="{TOP + 34}" width="{w - 44}" height="42" rx="8" fill="{p["key"]}"/>',
        text(cx, TOP + 60, "Install", 15, p["key_text"], 650),
        f'<circle class="dot" cx="{x + 28}" cy="{TOP + 101}" r="4.5" fill="{p["good"]}"/>',
        text(x + 40, TOP + 105.5, "This pack is in the game", 12, p["text"], 500, "start"),
        f'<rect x="{x + 22}" y="{TOP + 128}" width="{w - 44}" height="36" rx="8" fill="{p["raised"]}" stroke="{p["line"]}"/>',
        text(cx, TOP + 150.5, "Restore original", 13, p["text"], 550),
    ])


STYLE = """
.flow{stroke-dasharray:5 6;animation:run 1.1s linear infinite}
.bar{transform-box:fill-box;transform-origin:center;animation:beat 3.6s cubic-bezier(.23,1,.32,1) infinite}
.ring{transform-box:fill-box;transform-origin:center;animation:away 3.6s cubic-bezier(.23,1,.32,1) infinite}
.dot{animation:glow 3.6s ease-in-out infinite}
@keyframes run{to{stroke-dashoffset:-11}}
@keyframes beat{0%{transform:scaleY(.12)}9%,100%{transform:scaleY(1)}}
@keyframes away{0%{transform:scale(1.5);opacity:0}16%{opacity:1}70%,100%{transform:scale(1);opacity:.9}}
@keyframes glow{0%,100%{opacity:1}50%{opacity:.45}}
@media (prefers-reduced-motion:reduce){*{animation:none!important}}
"""


def draw(p):
    # Left edge and width of each step.
    a, b, c, d = (8, 196), (240, 252), (528, 200), (764, 188)
    mid = lambda s: s[0] + s[1] / 2
    parts = [
        pick(*a, p), arrow(a[0] + a[1] + 6, b[0] - 4, p), tune(*b, p), arrow(b[0] + b[1] + 6, c[0] - 4, p),
        hear(*c, p), arrow(c[0] + c[1] + 6, d[0] - 4, p), play(*d, p),
        caption(mid(a), "Pick a sound", "Popular, built-in or your own", p),
        caption(mid(b), "Shape it", "Trim, tone, punch, layers and room", p),
        caption(mid(c), "Hear it", "At the gun's real speed", p),
        caption(mid(d), "Play it", "One click in, one click back", p),
    ]
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" fill="none"><style>{STYLE}</style>' + "".join(parts) + "</svg>\n")


for name, palette in PALETTES.items():
    (OUT / f"how-it-works-{name}.svg").write_text(draw(palette), encoding="utf-8", newline="\n")
(OUT / "logo.svg").write_text((APP / "mark.svg").read_text(encoding="utf-8"), encoding="utf-8", newline="\n")
