"""Draws the app icon: the mark on a dark tile. Needs Pillow.

Every size is drawn on its own, with bars on whole pixels, so small ones stay sharp.
"""

from pathlib import Path
from PIL import Image, ImageDraw

ICONS = Path(__file__).parent.parent / "app/src-tauri/icons"
LOW, MID, HIGH = "#ff5c38", "#ffc04a", "#86dcf2"
# How tall each bar is, as a part of the tile.
BARS = [(0.62, LOW), (0.62, LOW), (0.56, MID), (0.40, MID), (0.16, HIGH)]
# Five would be a pixel wide each at 16, and too dim to read.
FEW = [(0.66, LOW), (0.66, LOW), (0.50, MID), (0.24, HIGH)]
FINE = 8


def draw(size: int) -> Image.Image:
    big = size * FINE
    image = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    pen = ImageDraw.Draw(image)
    pen.rounded_rectangle((0, 0, big - 1, big - 1), big * 0.21, fill="#17181a")
    bars = FEW if size <= 20 else BARS
    pitch = 3 if size <= 24 else round(size * 0.137)
    wide = 2 if size <= 32 else round(pitch * 0.6)
    left = (size - (pitch * (len(bars) - 1) + wide)) // 2
    for i, (tall, colour) in enumerate(bars):
        high = max(wide, round(size * tall / 2) * 2)
        x, y = (left + i * pitch) * FINE, (size - high) // 2 * FINE
        box = (x, y, x + wide * FINE - 1, y + high * FINE - 1)
        pen.rounded_rectangle(box, wide * FINE / 2 if wide > 2 else 0, fill=colour)
    return image.resize((size, size), Image.Resampling.BOX)


sizes = [256, 128, 64, 48, 32, 24, 20, 16]
images = [draw(s) for s in sizes]
images[0].save(ICONS / "icon.ico", format="ICO", sizes=[(s, s) for s in sizes], append_images=images[1:])
draw(512).save(ICONS / "icon.png")
