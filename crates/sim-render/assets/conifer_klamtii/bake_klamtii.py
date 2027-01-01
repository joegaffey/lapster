#!/usr/bin/env python3
"""Bake the stylized Klamtii conifer card atlas quadrant.

Reads the selected Klamtii Tree Sprite source PNGs from ./source and writes
./conifer_atlas_left.rgba: a 1024x1024 RGBA quadrant laid out as the 2x2 grid
of 512x512 cells used by crates/sim-render/src/vegetation.rs. Row 0 of each
cell is the tree base (card v=0), matching the atlas UV convention.

Cell mapping (fixed):
  0: source/tree_a0001.png -> green full fir
  1: source/tree_a0002.png -> green full fir
  2: source/tree_b0001.png -> green slim spruce
  3: source/tree_a0003.png -> gold regrade (derived gold variant)

The script uses only the Python standard library so it is reproducible without
new build dependencies. Source: https://klamtii.itch.io/tree-sprites
See LICENSE.txt and README.txt for the permissive sprite license.

Usage:
  python3 bake_klamtii.py [--preview out.png]
"""

import argparse
import os
import struct
import zlib

# Soft four-stop palettes in sRGB (shadow, mid-dark, mid-light, sunlit). The
# raw Klamtii CGI renders are dark and photoreal; these lift the shadows and
# map the blurred source luminance along a gentle continuous gradient with
# natural deep/sage greens and soft amber/olive gold (not grey, not lime).
GREEN = [(30, 60, 50), (48, 88, 66), (82, 120, 80), (126, 150, 98)]
WOOD_GREEN = [(68, 46, 36), (102, 70, 50), (138, 98, 68), (178, 136, 98)]
GOLD = [(86, 70, 40), (132, 108, 52), (174, 146, 72), (206, 178, 102)]
WOOD_GOLD = [(74, 50, 34), (106, 76, 46), (142, 104, 62), (186, 148, 96)]

CELL_SIZE = 512
BLUR_RADIUS = 10
# Four palette stops across normalized luminance, blended with smoothstep
# segments over wide ramps so there are no hard/flat cel plateaus or patchy
# bright clumps.
TONE_STOPS = (0.0, 0.34, 0.67, 1.0)
DETAIL_SCALE = 0.0015
ALPHA_LO = 0.10
ALPHA_HI = 0.72
BLEED_PIXELS = 24

CELLS = [
    ("source/tree_a0001.png", GREEN, WOOD_GREEN),
    ("source/tree_a0002.png", GREEN, WOOD_GREEN),
    ("source/tree_b0001.png", GREEN, WOOD_GREEN),
    ("source/tree_a0003.png", GOLD, WOOD_GOLD),
]


def read_png(path):
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG: " + path)
    pos = 8
    idat = bytearray()
    width = height = None
    while pos < len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        kind = data[pos + 4 : pos + 8]
        chunk = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, depth, color, _, _, interlace = struct.unpack(
                ">IIBBBBB", chunk
            )
            if depth != 8 or color != 6 or interlace != 0:
                raise ValueError("expected 8-bit RGBA non-interlaced PNG")
        elif kind == b"IDAT":
            idat += chunk
        elif kind == b"IEND":
            break
    raw = zlib.decompress(bytes(idat))
    stride = width * 4
    out = bytearray(height * stride)
    prev = bytearray(stride)
    offset = 0
    for y in range(height):
        filter_type = raw[offset]
        offset += 1
        line = bytearray(raw[offset : offset + stride])
        offset += stride
        if filter_type == 1:
            for x in range(4, stride):
                line[x] = (line[x] + line[x - 4]) & 255
        elif filter_type == 2:
            for x in range(stride):
                line[x] = (line[x] + prev[x]) & 255
        elif filter_type == 3:
            for x in range(stride):
                left = line[x - 4] if x >= 4 else 0
                line[x] = (line[x] + ((left + prev[x]) >> 1)) & 255
        elif filter_type == 4:
            for x in range(stride):
                a = line[x - 4] if x >= 4 else 0
                b = prev[x]
                c = prev[x - 4] if x >= 4 else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[x] = (line[x] + pred) & 255
        elif filter_type != 0:
            raise ValueError("unsupported PNG filter")
        out[y * stride : (y + 1) * stride] = line
        prev = line
    return width, height, out


def write_png(path, width, height, rgba):
    stride = width * 4
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw += rgba[y * stride : (y + 1) * stride]

    def chunk(kind, payload):
        return (
            struct.pack(">I", len(payload))
            + kind
            + payload
            + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF)
        )

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    open(path, "wb").write(png)


def clamp(value, low, high):
    return low if value < low else high if value > high else value


def smoothstep(edge0, edge1, value):
    if edge1 <= edge0:
        return 1.0 if value >= edge1 else 0.0
    t = clamp((value - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def masked_blur(values, valid, width, height, radius):
    """Separable box blur that ignores transparent/invalid texels."""
    tmp_value = [0.0] * (width * height)
    tmp_weight = [0.0] * (width * height)
    for y in range(height):
        row = y * width
        for x in range(width):
            total = weight = 0.0
            for dx in range(-radius, radius + 1):
                xx = x + dx
                if 0 <= xx < width:
                    index = row + xx
                    if valid[index]:
                        total += values[index]
                        weight += 1.0
            index = row + x
            tmp_value[index] = total
            tmp_weight[index] = weight
    out = [0.0] * (width * height)
    for y in range(height):
        for x in range(width):
            total = weight = 0.0
            for dy in range(-radius, radius + 1):
                yy = y + dy
                if 0 <= yy < height:
                    index = yy * width + x
                    total += tmp_value[index]
                    weight += tmp_weight[index]
            if weight > 0.0:
                out[y * width + x] = total / weight
    return out


def bake_cell(path, palette, wood_palette):
    width, height, source = read_png(path)
    if (width, height) != (CELL_SIZE, CELL_SIZE):
        raise ValueError("expected 512x512 source cell: " + path)
    count = width * height
    red = [0] * count
    green = [0] * count
    blue = [0] * count
    alpha = [0.0] * count
    for index in range(count):
        offset = index * 4
        red[index] = source[offset]
        green[index] = source[offset + 1]
        blue[index] = source[offset + 2]
        alpha[index] = source[offset + 3] / 255.0

    min_valid_alpha = 12.0 / 255.0
    lum = [0.0] * count
    valid = [False] * count
    for index in range(count):
        if alpha[index] >= min_valid_alpha:
            lum[index] = (
                0.2126 * red[index] + 0.7152 * green[index] + 0.0722 * blue[index]
            )
            valid[index] = True
    smooth = masked_blur(lum, valid, width, height, BLUR_RADIUS)

    opaque_lum = sorted(
        lum[index] for index in range(count) if alpha[index] >= 0.8
    )
    low = opaque_lum[min(len(opaque_lum) - 1, int(len(opaque_lum) * 0.10))]
    high = opaque_lum[min(len(opaque_lum) - 1, int(len(opaque_lum) * 0.92))]
    span = max(high - low, 1.0)

    out = [0.0] * (count * 4)
    colored = [False] * count
    sum_rgb = [0.0, 0.0, 0.0]
    sum_count = 0.0
    for index in range(count):
        if alpha[index] < 0.02:
            continue
        lum_smooth = smooth[index] if smooth[index] > 0.0 else lum[index]
        normalized = clamp((lum_smooth - low) / span, 0.0, 1.0)
        detail = (lum[index] - lum_smooth) if valid[index] else 0.0
        modulate = clamp(1.0 + detail * DETAIL_SCALE, 0.94, 1.06)
        is_wood = red[index] >= green[index] * 0.98
        tones = wood_palette if is_wood else palette
        segment = 0
        if normalized >= TONE_STOPS[2]:
            segment = 2
        elif normalized >= TONE_STOPS[1]:
            segment = 1
        blend = smoothstep(
            TONE_STOPS[segment], TONE_STOPS[segment + 1], normalized
        )
        offset = index * 4
        for channel in range(3):
            low_tone = tones[segment][channel]
            high_tone = tones[segment + 1][channel]
            value = low_tone + (high_tone - low_tone) * blend
            out[offset + channel] = clamp(value * modulate, 0.0, 255.0)
        out[offset + 3] = alpha[index] * 255.0
        colored[index] = True
        if alpha[index] >= 0.5:
            for channel in range(3):
                sum_rgb[channel] += out[offset + channel]
            sum_count += 1.0
    average = [component / max(sum_count, 1.0) for component in sum_rgb]

    # Bleed graded edge colours outward into transparent texels so mip
    # filtering averages foliage/trunk colour instead of black (no dark fringe).
    for _ in range(BLEED_PIXELS):
        updates = []
        for y in range(height):
            row = y * width
            for x in range(width):
                index = row + x
                if colored[index]:
                    continue
                total_r = total_g = total_b = 0.0
                neighbours = 0
                for dy in (-1, 0, 1):
                    yy = y + dy
                    if yy < 0 or yy >= height:
                        continue
                    for dx in (-1, 0, 1):
                        if dx == 0 and dy == 0:
                            continue
                        xx = x + dx
                        if xx < 0 or xx >= width:
                            continue
                        neighbour = yy * width + xx
                        if colored[neighbour]:
                            n = neighbour * 4
                            total_r += out[n]
                            total_g += out[n + 1]
                            total_b += out[n + 2]
                            neighbours += 1
                if neighbours:
                    updates.append(
                        (
                            index,
                            total_r / neighbours,
                            total_g / neighbours,
                            total_b / neighbours,
                        )
                    )
        if not updates:
            break
        for index, r, g, b in updates:
            offset = index * 4
            out[offset] = r
            out[offset + 1] = g
            out[offset + 2] = b
            colored[index] = True
    for index in range(count):
        if not colored[index]:
            offset = index * 4
            out[offset] = average[0]
            out[offset + 1] = average[1]
            out[offset + 2] = average[2]
            colored[index] = True

    # Tighten the cutout alpha: drop low-alpha render haze and saturate the
    # interior while keeping a short smoothstep anti-aliased edge.
    for index in range(count):
        value = alpha[index]
        if value <= ALPHA_LO:
            cleaned = 0.0
        elif value >= ALPHA_HI:
            cleaned = 1.0
        else:
            t = (value - ALPHA_LO) / (ALPHA_HI - ALPHA_LO)
            cleaned = t * t * (3.0 - 2.0 * t)
        out[index * 4 + 3] = cleaned * 255.0

    return bytearray(
        int(clamp(value, 0.0, 255.0) + 0.5) for value in out
    )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--preview", help="optional path for a 1024x1024 preview PNG")
    args = parser.parse_args()
    root = os.path.dirname(os.path.abspath(__file__))
    quadrant = bytearray(1024 * 1024 * 4)
    preview = bytearray(1024 * 1024 * 4)
    for cell, (relative, palette, wood_palette) in enumerate(CELLS):
        baked = bake_cell(os.path.join(root, relative), palette, wood_palette)
        cell_x = (cell % 2) * CELL_SIZE
        cell_y = (cell // 2) * CELL_SIZE
        for row in range(CELL_SIZE):
            dst_row = cell_y + (CELL_SIZE - 1 - row)
            src = row * CELL_SIZE * 4
            dst = (dst_row * 1024 + cell_x) * 4
            quadrant[dst : dst + CELL_SIZE * 4] = baked[
                src : src + CELL_SIZE * 4
            ]
            # Preview is normal top-down image orientation, alpha composited
            # over a neutral checker so the silhouette and grading are readable.
            src_row = cell_y + row
            for column in range(CELL_SIZE):
                sx = column * 4
                di = (src_row * 1024 + cell_x + column) * 4
                a = baked[src + sx + 3] / 255.0
                bg = 205 if ((column // 24 + row // 24) % 2) == 0 else 160
                for channel in range(3):
                    value = baked[src + sx + channel] * a + bg * (1.0 - a)
                    preview[di + channel] = int(clamp(value, 0.0, 255.0) + 0.5)
                preview[di + 3] = 255
        print("baked cell", cell, relative)
    target = os.path.join(root, "conifer_atlas_left.rgba")
    with open(target, "wb") as handle:
        handle.write(quadrant)
    print("wrote", target, len(quadrant), "bytes")
    if args.preview:
        write_png(args.preview, 1024, 1024, preview)
        print("wrote preview", args.preview)


if __name__ == "__main__":
    main()
