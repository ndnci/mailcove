#!/usr/bin/env python3
"""Compose the README's presentation image from two real screenshots.

    presentation.py LIGHT.png DARK.png OUT.png [MARK.png]

Also imported by publish.py, which calls compose(light, dark, out).

The light screenshot fills the frame; the dark one shows to the right of a diagonal cut. Around
them: the name, a headline, and a footer saying they are actual application screenshots.
Needs Pillow and the Inter font (fonts-inter).
"""
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

W, H = 1680, 1200
BACKGROUND = (238, 244, 255)
INK = (15, 37, 73)  # brand-950
BRAND = (21, 101, 216)  # brand-600
MUTED = (52, 78, 136)
FAINT = (74, 100, 152)
MARK = Path(__file__).resolve().parents[2] / "assets/mascot.png"


def font(weight: str, size: int) -> ImageFont.FreeTypeFont:
    path = subprocess.run(["fc-match", "-f", "%{file}", f"Inter:style={weight}"], capture_output=True, text=True).stdout
    return ImageFont.truetype(path, size)


def spaced(draw: ImageDraw.ImageDraw, xy, text: str, fnt, fill, spacing: float = 2.2, anchor_right: bool = False):
    """Letter-spaced capitals."""
    widths = [draw.textlength(c, font=fnt) for c in text]
    total = sum(widths) + spacing * (len(text) - 1)
    x, y = xy
    if anchor_right:
        x -= total
    for c, w in zip(text, widths):
        draw.text((x, y), c, font=fnt, fill=fill)
        x += w + spacing
    return total


def compose(light_path: str, dark_path: str, out_path: str, mark_path: str = str(MARK)) -> None:
    canvas = Image.new("RGB", (W, H), BACKGROUND)
    # A soft wash of the brand colour in the top right corner.
    glow = Image.new("L", (W, H), 0)
    ImageDraw.Draw(glow).ellipse((W - 760, -420, W + 300, 520), fill=150)
    glow = glow.filter(ImageFilter.GaussianBlur(160))
    canvas.paste(Image.new("RGB", (W, H), (214, 230, 255)), (0, 0), glow)
    draw = ImageDraw.Draw(canvas)

    # The mascot and the wordmark: "Mail" in ink, "cove" in the brand blue.
    mark = Image.open(mark_path).convert("RGBA")
    mark = mark.crop(mark.getbbox())
    mark.thumbnail((52, 52), Image.LANCZOS)
    canvas.paste(mark, (88, 88 - mark.height // 2), mark)
    word = font("Bold", 29)
    draw.text((152, 88), "Mail", font=word, fill=INK, anchor="lm")
    draw.text((152 + draw.textlength("Mail", font=word), 88), "cove", font=word, fill=BRAND, anchor="lm")
    small = font("Medium", 12)
    spaced(draw, (W - 90, 80), "CATCH · INSPECT · TEST EVERY EMAIL", small, MUTED, anchor_right=True)

    draw.text((88, 162), "Every email your apps send, in one cove.", font=font("Bold", 42), fill=INK)
    draw.text(
        (90, 222),
        "SMTP capture, realtime inbox, automation API and webhooks. One tiny Rust binary.",
        font=font("Regular", 17),
        fill=MUTED,
    )
    spaced(draw, (W - 90, 229), "LIGHT  /  DARK", small, MUTED, anchor_right=True)

    # The screenshots, cut along a diagonal.
    box = (90, 272, W - 90, 1090)
    bw, bh = box[2] - box[0], box[3] - box[1]

    def fit(path: str) -> Image.Image:
        shot = Image.open(path).convert("RGB")
        scale = max(bw / shot.width, bh / shot.height)
        shot = shot.resize((round(shot.width * scale), round(shot.height * scale)), Image.LANCZOS)
        return shot.crop((0, 0, bw, bh))

    light, dark = fit(light_path), fit(dark_path)
    cut = Image.new("L", (bw, bh), 0)
    ImageDraw.Draw(cut).polygon([(bw * 0.64, 0), (bw, 0), (bw, bh), (bw * 0.42, bh)], fill=255)
    shot = light.copy()
    shot.paste(dark, (0, 0), cut)

    corners = Image.new("L", (bw, bh), 0)
    ImageDraw.Draw(corners).rounded_rectangle((0, 0, bw - 1, bh - 1), radius=22, fill=255)
    shadow = Image.new("L", (W, H), 0)
    ImageDraw.Draw(shadow).rounded_rectangle((box[0], box[1] + 14, box[2], box[3] + 14), radius=26, fill=110)
    shadow = shadow.filter(ImageFilter.GaussianBlur(26))
    canvas.paste(Image.new("RGB", (W, H), (140, 162, 208)), (0, 0), shadow)
    canvas.paste(shot, box[:2], corners)
    draw = ImageDraw.Draw(canvas)
    draw.rounded_rectangle(box, radius=22, outline=(210, 222, 242), width=1)

    footer = font("Medium", 12)
    bold = font("Bold", 12)
    measure = ImageDraw.Draw(Image.new("RGB", (1, 1)))
    left = spaced(draw, (90, 1132), "RUST · SQLITE  /  DOCKER · LINUX · MACOS · WINDOWS", footer, FAINT)
    # On the right: "CREATED BY NDNCI" and a small north-east arrow, drawn: not every font has the glyph.
    ax, ay = W - 90 - 7, 1135
    draw.line((ax, ay + 7, ax + 7, ay), fill=FAINT, width=1)
    draw.line((ax + 2, ay, ax + 7, ay, ax + 7, ay + 5), fill=FAINT, width=1)
    end = W - 90 - 14
    name_width = spaced(measure, (0, 0), "NDNCI", bold, INK)
    spaced(draw, (end - name_width, 1132), "NDNCI", bold, INK)
    right = end - name_width - 8 - spaced(draw, (end - name_width - 8, 1132), "CREATED BY", footer, FAINT, anchor_right=True)
    # In the middle of the free space between the two.
    label = "ACTUAL APPLICATION SCREENSHOTS"
    width = spaced(measure, (0, 0), label, footer, FAINT)
    x = (90 + left + right - width) / 2
    draw.rounded_rectangle((x - 12, 1121, x + width + 12, 1155), radius=6, outline=(174, 197, 234), width=1)
    spaced(draw, (x, 1132), label, footer, FAINT)

    canvas.save(out_path, optimize=True)


if __name__ == "__main__":
    compose(*sys.argv[1:5])
