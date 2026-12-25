"""The clips of one character over the bar, in one file the app reads.

    Blender -b --factory-startup --python-exit-code 1 -P pack.py -- bars fox native/assets/pals/fox.pal

These pictures are flat: 256 colours hold them, and a clip looks a lot like itself from one picture
to the next. Kept as numbers in a palette and compressed clip by clip, they take ten times less
room than one file per picture.

The file: how long the head is (4 bytes), the head in JSON, 256 colours (blue, green, red, alpha),
then each clip compressed with zstd, one byte per pixel.
"""
import json
import struct
import subprocess
import sys

import numpy as np
import zstandard

WIDE, HIGH = 400, 440
CLIPS = "arrive breathe look own read-in read work-in typing hello sleep-in sleep duck peek".split()
# Slow enough for a picture to last twice as long.
SLOW = {"breathe", "read", "sleep"}
# Colours kept exactly: the faces. The edges between them share the others.
FLAT = 90


def clip(folder, who, name):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", f"{folder}/{who}-{name}-%03d.png", "-f", "rawvideo", "-pix_fmt", "rgba", "-"], capture_output=True, check=True).stdout
    p = np.frombuffer(raw, np.uint8).reshape(-1, HIGH, WIDE, 4)[:: 2 if name in SLOW else 1].astype(np.uint16)
    a = p[..., 3:]
    c = ((p[..., :3] * a + 127) // 255).astype(np.uint32)
    return c[..., 0] | c[..., 1] << 8 | c[..., 2] << 16 | p[..., 3].astype(np.uint32) << 24


def nearest(rgba, colours):
    return np.concatenate([((rgba[i : i + 2048, None] - colours[None]) ** 2).sum(-1).argmin(1) for i in range(0, len(rgba), 2048)])


def palette(seen, count):
    rgba = np.stack([seen >> s & 255 for s in (0, 8, 16, 24)], -1).astype(np.float32)
    flat = np.argsort(-count)[:FLAT]
    colours = np.concatenate([np.zeros((1, 4), np.float32), rgba[flat]])
    weight = np.sqrt(count.astype(np.float32))
    far = np.full(len(seen), 1e9, np.float32)
    new = colours
    while True:
        for c in range(0, len(new), 32):
            far = np.minimum(far, ((rgba[:, None] - new[None, c : c + 32]) ** 2).sum(-1).min(1))
        if len(colours) == 256:
            break
        new = rgba[np.argsort(-far * weight)[: min(5, 256 - len(colours))]]
        colours = np.concatenate([colours, new])
    for _ in range(5):
        near = nearest(rgba, colours)
        for c in range(1 + len(flat), 256):
            m = near == c
            if m.any():
                colours[c] = (rgba[m] * count[m, None]).sum(0) / count[m].sum()
    return np.round(colours), nearest(rgba, np.round(colours)).astype(np.uint8)


def main(folder, who, out):
    clips = {n: clip(folder, who, n) for n in CLIPS}
    parts = [np.unique(c[c != 0], return_counts=True) for c in clips.values()]
    seen, back = np.unique(np.concatenate([p[0] for p in parts]), return_inverse=True)
    count = np.bincount(back, np.concatenate([p[1] for p in parts]))
    colours, number = palette(seen, count)

    any_ = np.any([(c != 0).any(0) for c in clips.values()], 0)
    rows, cols = np.where(any_.any(1))[0], np.where(any_.any(0))[0]
    x, y, w, h = int(cols[0]), int(rows[0]), int(cols[-1] - cols[0] + 1), int(rows[-1] - rows[0] + 1)

    press = zstandard.ZstdCompressor(compression_params=zstandard.ZstdCompressionParameters.from_level(17, window_log=24, enable_ldm=True))
    head, body = {"box": [x, y, w, h], "clips": {}}, b""
    for name, c in clips.items():
        c = c[:, y : y + h, x : x + w]
        flat = np.zeros(c.shape, np.uint8)
        m = c != 0
        flat[m] = number[np.searchsorted(seen, c[m])]
        z = press.compress(flat.tobytes())
        head["clips"][name] = [len(body), len(z), len(c), 2 if name in SLOW else 1]
        body += z
    a = np.maximum(colours[:, 3:], 1)
    straight = np.concatenate([np.minimum(np.round(colours[:, :3] * 255 / a), 255), colours[:, 3:]], 1).astype(np.uint8)[:, [2, 1, 0, 3]]
    text = json.dumps(head, separators=(",", ":")).encode()
    with open(out, "wb") as f:
        f.write(struct.pack("<I", len(text)) + text + straight.tobytes() + body)
    tops = {n: int(np.where((c != 0).any((0, 2)))[0][0]) for n, c in clips.items()}
    side = {n: [int(v) for v in np.where((c != 0).any((0, 1)))[0][[0, -1]]] for n, c in clips.items()}
    print("CHECK", who, round((len(text) + 1028 + len(body)) / 1e6, 2), "MB, box", [x, y, w, h], "highest row", tops, "sides", side)


main(*sys.argv[sys.argv.index("--") + 1 :])
