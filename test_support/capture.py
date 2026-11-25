"""Rasterize decoded terminal cells at their final resolution, preserving font weights."""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

COLORS = dict(
    default="#dedce4", black="#171621", brightblack="#555363", white="#dedce4",
    brightwhite="#eeeeee", red="#ff6f80", green="#6eed98", yellow="#dedb70", brown="#dedb70",
    blue="#b99afa", magenta="#ee77cc", cyan="#71c8dc",
)


BOX_DIRECTIONS = {
    "─": "lr", "│": "ud", "┌": "rd", "┐": "ld", "└": "ru", "┘": "lu",
    "├": "urd", "┤": "uld", "┬": "lrd", "┴": "lru", "┼": "lrud",
}


def color(value, default):
    return COLORS.get(value, f"#{value}" if len(value) == 6 else default)


def render_png(screen, destination, *, scale=1):
    if not isinstance(scale, int) or scale < 1:
        raise ValueError("Capture scale must be a positive integer")
    font_path = Path("/System/Library/Fonts/Menlo.ttc")
    fonts = [ImageFont.truetype(str(font_path), 16 * scale, index=i) for i in range(4)] if font_path.exists() else [ImageFont.load_default(size=16 * scale)] * 4
    symbol_path = Path("/System/Library/Fonts/Apple Symbols.ttf")
    symbols = ImageFont.truetype(str(symbol_path), 16 * scale) if symbol_path.exists() else fonts[0]
    image = Image.new("RGB", ((screen.columns * 10 + 20) * scale, (screen.lines * 22 + 20) * scale), "#171621")
    draw = ImageDraw.Draw(image)
    cells = []
    for y in range(screen.lines):
        for x in range(screen.columns):
            cell = screen.buffer[y][x]
            fg = color(cell.fg, "#dedce4")
            bg = "#171621" if cell.bg == "default" else color(cell.bg, "#171621")
            if getattr(cell, "dim", False):
                fg = "#" + "".join(f"{int(int(fg[i:i+2], 16) * 0.66):02x}" for i in (1, 3, 5))
            if cell.reverse:
                fg, bg = bg, fg
            left, top = (10 + x * 10) * scale, (10 + y * 22) * scale
            box = (left, top, left + 10 * scale, top + 22 * scale)
            draw.rectangle((box[0], box[1], box[2] - 1, box[3] - 1), fill=bg)
            cells.append((cell, box, fg))
    # Paint backgrounds first so an adjacent cell cannot clip a glyph's antialiasing.
    for cell, (left, top, right, bottom), fg in cells:
        code = ord(cell.data) if len(cell.data) == 1 else 0
        block = None
        if code == 0x2588:
            block = (left, top, right, bottom)
        elif 0x2581 <= code <= 0x2587:
            block = (left, bottom - (bottom - top) * (code - 0x2580) / 8, right, bottom)
        elif 0x2589 <= code <= 0x258f:
            block = (left, top, left + (right - left) * (0x2590 - code) / 8, bottom)
        elif code == 0x2590:
            block = ((left + right) / 2, top, right, bottom)
        if cell.data in BOX_DIRECTIONS:
            center = ((left + right) // 2, (top + bottom) // 2)
            ends = {"l": (left, center[1]), "r": (right, center[1]),
                    "u": (center[0], top), "d": (center[0], bottom)}
            # Terminal line glyphs meet cell edges regardless of font line spacing.
            for direction in BOX_DIRECTIONS[cell.data]:
                draw.line((center, ends[direction]), fill=fg, width=scale)
        elif block:
            draw.rectangle((round(block[0]), round(block[1]), round(block[2]) - 1, round(block[3]) - 1), fill=fg)
        else:
            font = fonts[int(cell.bold) + 2 * int(cell.italics)]
            if 0x2800 <= code <= 0x28ff:
                font = symbols
            baseline = top + 16 * scale
            draw.text((left, baseline), cell.data, font=font, fill=fg, anchor="ls")
            if cell.underscore:
                draw.line((left, baseline + scale, right - 1, baseline + scale), fill=fg, width=scale)
    image.save(destination)
