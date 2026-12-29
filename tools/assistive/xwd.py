"""Read TrueColor X window dumps from Xvfb, including padded 24-bit rows."""

import struct

from tools.assistive.png import png


def picture(data):
    h = struct.unpack_from(">25I", data)
    size, version, layout, depth, width, height, offset, order, unit, bit_order, _, bits, stride = h[:13]
    red, green, blue = h[14:17]
    start = size + 12 * h[19]
    if version != 7 or not width or not height or size < 100 or offset or order not in (0, 1):
        raise ValueError(f"unsupported window dump header {h}")
    if (red, green, blue) not in ((0xff0000, 0xff00, 0xff), (0xff, 0xff00, 0xff0000)):
        raise ValueError(f"unsupported X visual masks {red:x} {green:x} {blue:x}")
    pixels = memoryview(data)[start:]
    if layout == 2 and bits in (24, 32):
        step = bits // 8
        if stride < width * step or len(pixels) < stride * height:
            raise ValueError("short packed X window dump")
        raw = b"".join(pixels[y * stride:y * stride + width * step] for y in range(height))
        out = bytearray(width * height * 4)
        for i in range(3):
            out[i::4] = raw[(step - 1 - i if order else i)::step]
    elif layout == 1 and depth == 24 and unit in (8, 16, 32) and order == bit_order:
        if stride * 8 < width or len(pixels) < stride * height * depth:
            raise ValueError("short planar X window dump")
        # XYPixmap stores the most significant plane first.
        out = bytearray(width * height * 4)
        for plane in range(depth):
            bit = depth - plane - 1
            for y in range(height):
                row = (plane * height + y) * stride
                for x in range(width):
                    mask = 0x80 >> (x % 8) if bit_order else 1 << (x % 8)
                    if pixels[row + x // 8] & mask:
                        out[(y * width + x) * 4 + bit // 8] |= 1 << (bit % 8)
    else:
        raise ValueError(f"unsupported window dump layout {h}")
    if red == 0xff:
        out[0::4], out[2::4] = out[2::4], out[0::4]
    return png(width, height, out)
