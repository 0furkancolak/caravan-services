#!/usr/bin/env python3
"""Puts square PNG files into an ICNS file: make-icns.py OUT.icns IN.png...

The file is "icns" and its length, then a type, a length and a PNG for each size.
"""
import struct
import sys

# The second type of a size is the same picture for screens with twice the pixels.
TYPES = {
    16: [b"icp4"],
    32: [b"icp5", b"ic11"],
    64: [b"icp6", b"ic12"],
    128: [b"ic07"],
    256: [b"ic08", b"ic13"],
    512: [b"ic09", b"ic14"],
    1024: [b"ic10"],
}
HEADER_BYTES = 8


def read_png(path):
    with open(path, "rb") as file:
        png = file.read()
    width, height = struct.unpack(">II", png[16:24])
    if not png.startswith(b"\x89PNG") or width != height or width not in TYPES:
        sys.exit(f"{path} is not a square PNG of a known size")
    return width, png


def block(kind, content):
    return kind + struct.pack(">I", HEADER_BYTES + len(content)) + content


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    pictures = [read_png(path) for path in sys.argv[2:]]
    blocks = [block(kind, png) for width, png in pictures for kind in TYPES[width]]
    with open(sys.argv[1], "wb") as file:
        file.write(block(b"icns", b"".join(blocks)))


main()
