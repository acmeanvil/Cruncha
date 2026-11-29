# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes cjk-fixture.ttf: a tiny TrueType font, "Cruncha Test CJK", for ADR-0041's tests.

It stands in for the downloaded Noto Sans CJK (40 MB, never fetched by tests): each of the
characters below is a filled square, so a test can tell it was set with this font and not
printed as a box. Made by this script alone (Python's standard library), so it has no
licence of its own beyond Cruncha's.

    python3 -I make_cjk_fixture.py cjk-fixture.ttf
"""
import struct
import sys

CHARS = "钢结构鉄骨かな강구조東京漢字한국어日本語中文"
FAMILY = "Cruncha Test CJK"
UPM = 1000


def checksum(data):
    data += b"\0" * (-len(data) % 4)
    return sum(struct.unpack(">%dI" % (len(data) // 4), data)) & 0xFFFFFFFF


def square():
    # One contour, four on-curve points: (100,-80) (900,-80) (900,720) (100,720).
    pts = [(100, -80), (900, -80), (900, 720), (100, 720)]
    out = struct.pack(">hhhhh", 1, 100, -80, 900, 720)
    out += struct.pack(">H", 3)  # end point of contour 0
    out += struct.pack(">H", 0)  # no instructions
    out += bytes([1] * 4)  # flags: on curve, 2-byte coordinates
    x = y = 0
    xs = ys = b""
    for px, py in pts:
        xs += struct.pack(">h", px - x)
        ys += struct.pack(">h", py - y)
        x, y = px, py
    out += xs + ys
    return out + b"\0" * (-len(out) % 4)


def main(path):
    codes = sorted({ord(c) for c in CHARS})
    n = len(codes) + 1  # .notdef first
    glyph = square()
    glyf = glyph * n
    loca = struct.pack(">%dI" % (n + 1), *[i * len(glyph) for i in range(n + 1)])
    hmtx = struct.pack(">Hh", 1000, 100) * n

    # cmap format 12 (all of Unicode), one group per code point.
    groups = b"".join(struct.pack(">III", c, c, i + 1) for i, c in enumerate(codes))
    sub = struct.pack(">HHIII", 12, 0, 16 + len(groups), 0, len(codes)) + groups
    cmap = struct.pack(">HHHHI", 0, 1, 3, 10, 12) + sub

    head = struct.pack(">IIIIHHqqhhhhHHhhh", 0x00010000, 0x00010000, 0, 0x5F0F3CF5, 0x000B, UPM,
                       0, 0, 100, -80, 900, 720, 0, 8, 2, 1, 0)
    hhea = struct.pack(">IhhhHhhhhhhhhhhhH", 0x00010000, 880, -120, 0, 1000, 100, 100, 900,
                       1, 0, 0, 0, 0, 0, 0, 0, n)
    maxp = struct.pack(">IHHHHHHHHHHHHHH", 0x00010000, n, 4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0)
    os2 = struct.pack(">HhHHHhhhhhhhhhhh", 4, 1000, 400, 5, 0, 650, 700, 0, 140, 650, 700, 0, 480, 50, 300, 0)
    os2 += bytes(10)  # panose
    os2 += struct.pack(">IIII", 0, 0, 0, 0)  # unicode ranges
    os2 += b"CRNC" + struct.pack(">HHH", 0x40, codes[0] if codes[0] < 0x10000 else 0xFFFF, min(codes[-1], 0xFFFF))
    os2 += struct.pack(">hhhHH", 880, -120, 0, 880, 120)
    os2 += struct.pack(">II", 0, 0)  # code page ranges
    os2 += struct.pack(">hhHHH", 500, 700, 0, 0x20, 0)
    post = struct.pack(">IIhhIIIII", 0x00030000, 0, -100, 50, 0, 0, 0, 0, 0)

    names = [(1, FAMILY), (2, "Regular"), (4, FAMILY + " Regular"), (6, "CrunchaTestCJK-Regular"), (16, FAMILY), (17, "Regular")]
    recs = b""
    strs = b""
    for nid, s in names:
        b = s.encode("utf-16-be")
        recs += struct.pack(">HHHHHH", 3, 1, 0x409, nid, len(b), len(strs))
        strs += b
    name = struct.pack(">HHH", 0, len(names), 6 + len(recs)) + recs + strs

    tables = {b"OS/2": os2, b"cmap": cmap, b"glyf": glyf, b"head": head, b"hhea": hhea,
              b"hmtx": hmtx, b"loca": loca, b"maxp": maxp, b"name": name, b"post": post}
    tags = sorted(tables)
    num = len(tags)
    out = struct.pack(">IHHHH", 0x00010000, num, 128, 3, num * 16 - 128)
    offset = 12 + 16 * num
    dir_, body = b"", b""
    for t in tags:
        data = tables[t]
        dir_ += struct.pack(">4sIII", t, checksum(data), offset + len(body), len(data))
        body += data + b"\0" * (-len(data) % 4)
    font = bytearray(out + dir_ + body)
    # head.checkSumAdjustment
    head_at = offset + sum(len(tables[t]) + (-len(tables[t]) % 4) for t in tags[: tags.index(b"head")])
    struct.pack_into(">I", font, head_at + 8, (0xB1B0AFBA - checksum(bytes(font))) & 0xFFFFFFFF)
    open(path, "wb").write(bytes(font))


if __name__ == "__main__":
    main(sys.argv[1])
