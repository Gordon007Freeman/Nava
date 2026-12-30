#!/usr/bin/env python3
"""Render the Nava application icon (rounded accent tile with a music note) as a
multi-resolution ICO plus a 256px PNG for the window icon.

Usage: make_icon.py <assets-dir>
Requires Pillow.
"""
import os
import sys

from PIL import Image, ImageDraw

SIZE = 1024
ACCENT = (124, 108, 255)
WHITE = (255, 255, 255)


def rounded_tile(size, radius_ratio=0.24):
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((0, 0, size - 1, size - 1), radius=int(size * radius_ratio), fill=ACCENT + (255,))
    return image


def note(image):
    """A double eighth note on a 24-unit grid, scaled to the image."""
    size = image.size[0]
    unit = size / 24.0
    draw = ImageDraw.Draw(image)
    stroke = 2.3 * unit

    def p(x, y):
        return (x * unit, y * unit)

    # Stems and beam (Lucide "music" outline, drawn thick and with round caps).
    draw.line([p(9, 18), p(9, 5)], fill=WHITE, width=int(stroke))
    draw.line([p(9, 5), p(21, 3)], fill=WHITE, width=int(stroke))
    draw.line([p(21, 3), p(21, 16)], fill=WHITE, width=int(stroke))
    for (x, y) in ((9, 5), (21, 3)):
        r = stroke / 2
        cx, cy = p(x, y)
        draw.ellipse((cx - r, cy - r, cx + r, cy + r), fill=WHITE)
    # Note heads: slightly slanted filled ellipses.
    for (x, y) in ((6.4, 18.3), (18.4, 16.3)):
        cx, cy = p(x, y)
        w, h = 3.9 * unit, 2.9 * unit
        head = Image.new("RGBA", (int(w * 2), int(h * 2)), (0, 0, 0, 0))
        ImageDraw.Draw(head).ellipse((0, 0, w * 2 - 1, h * 2 - 1), fill=WHITE)
        head = head.rotate(-22, resample=Image.BICUBIC, expand=False)
        image.alpha_composite(head, (int(cx - w), int(cy - h)))
    return image


def main():
    assets = sys.argv[1]
    master = note(rounded_tile(SIZE))
    sizes = [16, 24, 32, 48, 64, 128, 256]
    frames = [master.resize((s, s), Image.LANCZOS) for s in sizes]
    frames[-1].save(os.path.join(assets, "icon.png"))

    # Write the ICO container by hand with uncompressed 32-bit DIB entries, the
    # form every resource compiler (including MinGW's windres) accepts.
    import struct

    def dib(frame):
        pixels = frame.load()
        width, height = frame.size
        rows = bytearray()
        for y in range(height - 1, -1, -1):
            for x in range(width):
                r, g, b, _ = pixels[x, y]
                rows += bytes((b, g, r, 255))
        mask_row_bytes = ((width + 31) // 32) * 4
        mask = bytes(mask_row_bytes * height)
        header = struct.pack("<IiiHHIIiiII", 40, width, height * 2, 1, 32, 0, len(rows) + len(mask), 0, 0, 0, 0)
        return header + bytes(rows) + mask

    blobs = [(size, dib(frame)) for size, frame in zip(sizes, frames)]
    offset = 6 + 16 * len(blobs)
    directory = struct.pack("<HHH", 0, 1, len(blobs))
    for size, blob in blobs:
        directory += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
    with open(os.path.join(assets, "icon.ico"), "wb") as handle:
        handle.write(directory + b"".join(blob for _, blob in blobs))
    print("wrote", os.path.join(assets, "icon.png"), "and icon.ico")


if __name__ == "__main__":
    main()
