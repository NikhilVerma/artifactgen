#!/usr/bin/env python3
"""How much a picture repeats. Needs numpy.
  repeats.py METRES_ACROSS TILES picture.ppm...      TILES: one or more sizes in metres, such as 16,32 or 5,20x5
along, down: how strongly the picture matches itself one tile further that way (0 none, 1 a perfect copy). Measure every
size that a tile has or had: a wall that repeats every 20 m scores nothing at 5.
worst: the strongest match at any shift longer than 2 m that leaves a quarter of the picture overlapping, and where it is.
twins: share of 150 square cut-outs that turn up a second time anywhere in the picture (a match above 0.7). A cut-out is a
seventh of the first tile wide, at least 30 pixels. It counts squares, not stones.
loud: how far light and dark spots of 1 to 4 m stray from the average, in percent of it. top: the strongest of them against the
usual one. A single tile always scores 1 along and down. There these two say how easily the eye finds the spot that returns."""
import sys
import numpy as np

def load(path):
    b = open(path, "rb").read()
    head = b.split(None, 4)
    w, h = int(head[1]), int(head[2])
    return np.frombuffer(b[-w * h * 3:], np.uint8, w * h * 3).reshape(h, w, 3).astype(float).mean(2)

def flat(g, r):
    """Takes away everything broader than r pixels, so only the pattern counts."""
    f = np.fft.rfft2(np.pad(g, r, "reflect"))
    y, x = np.fft.fftfreq(g.shape[0] + 2 * r)[:, None], np.fft.rfftfreq(g.shape[1] + 2 * r)[None]
    low = np.fft.irfft2(f * np.exp(-2 * (np.pi * r / 2) ** 2 * (x * x + y * y)), s=(g.shape[0] + 2 * r, g.shape[1] + 2 * r))
    return g - low[r:-r, r:-r]

def shifts(g):
    h, w = g.shape
    f = lambda a: np.fft.rfft2(a, s=(2 * h, 2 * w))
    a, one, sq = f(g), f(np.ones_like(g)), f(g * g)
    back = lambda k: np.fft.irfft2(k, s=(2 * h, 2 * w))
    e, e2 = back(sq * one.conj()), back(one * sq.conj())
    return back(a * a.conj()) / np.sqrt(np.maximum(e * e2, 1e-6))

def twins(g, n, count=150):
    h, w = g.shape
    rng = np.random.default_rng(1)
    f = np.fft.rfft2(g)
    c = np.pad(g, ((1, 0), (1, 0))).cumsum(0).cumsum(1)
    c2 = np.pad(g * g, ((1, 0), (1, 0))).cumsum(0).cumsum(1)
    box = lambda c: c[n:, n:] - c[:-n, n:] - c[n:, :-n] + c[:-n, :-n]
    dev = np.sqrt(np.maximum(box(c2) - box(c) ** 2 / n / n, 1e-6))
    best = []
    for _ in range(count):
        y, x = rng.integers(0, h - n), rng.integers(0, w - n)
        t = g[y:y + n, x:x + n]
        t = t - t.mean()
        m = np.fft.irfft2(f * np.fft.rfft2(t, s=g.shape).conj(), s=g.shape)[:h - n + 1, :w - n + 1] / dev / np.sqrt((t * t).sum())
        m[max(0, y - n):y + n, max(0, x - n):x + n] = 0
        best.append(m.max())
    return np.mean(np.array(best) > 0.7)

def loud(g, px):
    blur = lambda m: g - flat(g, max(2, round(m / px)))
    d = (blur(1) - blur(4)) / g.mean()
    return 100 * d.std(), np.abs(d).max() / d.std()

metres = float(sys.argv[1])
tiles = [tuple(map(float, (s.split("x") * 2)[:2])) for s in sys.argv[2].split(",")]
for path in sys.argv[3:]:
    g = load(path)
    h, w = g.shape
    px = metres / w
    r = max(8, round(tiles[0][0] / px / 4))
    strength, top = loud(g, px)
    g = flat(g, r)
    s = shifts(g)
    # Shifts in both directions along, so slanting copies count both ways. Up to two pixels off still counts.
    s = np.concatenate([s[:h, -w:], s[:h, :w]], 1)
    # The same shift backwards scores the same, which matters next to zero.
    near = lambda y, x: max(s[abs(j), w + (i if j >= 0 else -i)] for j in range(y - 2, y + 3) for i in range(x - 2, x + 3))
    line = f"{path.split('/')[-1]:26}"
    for a, b in tiles:
        x, y = round(a / px), round(b / px)
        line += f" {a:g}x{b:g} m: along {near(0, x):.3f}" if x < w * 0.8 else f" {a:g}x{b:g} m: along -"
        line += f" down {near(y, 0):.3f} |" if y < h * 0.8 else " down - |"
    yy, xx = np.mgrid[0:h, -w:w]
    s[(np.hypot(yy, xx) * px < 2) | ((h - yy) * (w - abs(xx)) < h * w / 4)] = 0
    at = np.unravel_index(s.argmax(), s.shape)
    n = max(30, round(tiles[0][0] / px / 7))
    tw = twins(g, n) if n < h / 3 else float("nan")
    print(f"{line} worst {s.max():.3f} at {(at[1] - w) * px:.1f},{at[0] * px:.1f} m | twins {tw * 100:.0f}% | loud {strength:.1f}% top {top:.1f}")
