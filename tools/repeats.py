#!/usr/bin/env python3
"""How much a picture repeats. Needs numpy.
  repeats.py METRES_ACROSS TILE_METRES picture.ppm...
shift: how strongly the picture matches itself one tile further along, and one tile further down (0 none, 1 a perfect copy).
worst: the strongest match at any shift longer than 2 m.
twins: share of pieces that turn up a second time within the picture, at any place (a match above 0.7). Pieces are a seventh
of a tile wide, at least 30 pixels."""
import sys
import numpy as np

def load(path):
    b = open(path, "rb").read()
    head, rest = b.split(b"\n", 1)
    w, h = map(int, head.split()[1:3])
    return np.frombuffer(rest, np.uint8, w * h * 3).reshape(h, w, 3).astype(float).mean(2)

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

metres, tile = float(sys.argv[1]), float(sys.argv[2])
for path in sys.argv[3:]:
    g = load(path)
    h, w = g.shape
    px = metres / w
    t = round(tile / px)
    s = shifts(flat(g, max(8, round(tile / px / 4))))
    # Up to two pixels off still counts.
    near = lambda y, x: s[np.ix_(np.arange(y - 2, y + 3), np.arange(x - 2, x + 3))].max()
    ok = lambda n, y, x: f"{near(y, x):.3f}" if n else "-"
    far = s[:h * 3 // 4, :w * 3 // 4].copy()
    k = max(3, round(2 / px))
    far[:k, :k] = 0
    n = max(30, round(tile / px / 7))
    tw = twins(flat(g, max(8, round(tile / px / 4))), n) if n < h / 3 else float("nan")
    print(f"{path.split('/')[-1]:26} along {ok(t < w * 3 // 4, 0, t)}  down {ok(t < h * 3 // 4, t, 0)}  worst {far.max():.3f}  twins {tw * 100:.0f}%")
