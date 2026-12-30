"""Renders the app icon: a jacketed bullet coming through a steel plate. Ray marching with metal shading, in numpy.
python tools/icon.py [size]   writes assets/icon.png, assets/icon.ico and docs/icon.png"""
import sys, numpy as np
from PIL import Image, ImageFilter, ImageDraw
N = int(sys.argv[1]) if len(sys.argv) > 1 else 1024; rng = np.random.default_rng(7); F = np.float32
def unit(v): return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)
# the bullet flies along +z, towards the viewer and to the upper right
cam = np.array([-4.3, 2.3, 4.6]); aim = np.array([.02, .02, .86]); f = unit(aim - cam); r_ = unit(np.cross(f, [0, 1, 0])); u_ = np.cross(r_, f); zoom = 3.35
R, L = .50, 3.1; NOSE = 1.75; TIP = 2.30
def ogive(s): rho = (R * R + NOSE * NOSE) / (2 * R); return np.maximum(np.sqrt(np.maximum(rho * rho - np.maximum(NOSE - s, 0) ** 2, 0)) + R - rho, 0)
def radius(s): return ogive(s + .05) * np.sqrt(np.clip(s / .11, 0, 1) * (2 - np.clip(s / .11, 0, 1)))   # s behind the tip; slightly blunt
def bullet(p):
    rr = np.hypot(p[..., 0], p[..., 1]); s = TIP - p[..., 2]; body = rr - radius(np.clip(s, 0, L)); groove = .018 * np.exp(-((s - 2.12) / .045) ** 2); return np.maximum(np.maximum(body + groove, -s), s - L) * .8
def edge(a): return .60 + .085 * np.cos(6 * a + .5) + .035 * np.cos(11 * a + 1.3) + .02 * np.cos(17 * a)
def lift(rr, a): x = np.maximum(rr - edge(a), 0); return (.62 + .13 * np.cos(6 * a + .5) + .07 * np.cos(5 * a + 2.)) * np.exp(-x / .27) + .05 * np.exp(-((x - .95) / .3) ** 2)
def plate(p):
    rr = np.hypot(p[..., 0], p[..., 1]); a = np.arctan2(p[..., 1], p[..., 0]); x = np.maximum(rr - edge(a), 0); t = .17 - .115 * np.exp(-x / .22); return np.maximum(np.abs(p[..., 2] - lift(rr, a)) - t, edge(a) - rr) * .42
def scene(p): b, q = bullet(p), plate(p); return np.minimum(b, q), b < q
def normal(p):
    e = .0016; n = np.zeros_like(p)
    for i in range(3): d = np.zeros(3); d[i] = e; n[..., i] = scene(p + d)[0] - scene(p - d)[0]
    return unit(n)
def box(d, c, w, h, soft):          # a soft rectangular lamp seen in direction d
    c = unit(np.array(c, float)); x = unit(np.cross([0, 1, 0], c)); y = np.cross(c, x); k = d @ c; X, Y = (d @ x) / np.maximum(k, 1e-3), (d @ y) / np.maximum(k, 1e-3); g = lambda v, w: 1 / (1 + np.exp(np.minimum((np.abs(v) - w) / soft, 50))); return np.where(k > 0, g(X, w) * g(Y, h), 0)
def room(d, soft=.05):
    y = d[..., 1:2]; c = np.array([.030, .036, .046]) + np.array([.10, .12, .15]) * np.clip(y * .5 + .5, 0, 1) ** 3
    c = c + box(d, [-.9, 1.5, .7], .34, 1.1, soft)[..., None] * np.array([2.5, 2.5, 2.45]); c = c + box(d, [1.5, .55, .25], .26, 1.3, soft)[..., None] * np.array([.35, .80, 1.7]); c = c + box(d, [-.2, -.9, 1.4], .9, .13, soft)[..., None] * np.array([.9, .50, .25]); return c
def shade(p, n, v, isb):
    rr = np.hypot(p[..., 0], p[..., 1]); a = np.arctan2(p[..., 1], p[..., 0]); hot = np.where(isb, np.exp(-np.abs(p[..., 2] - .42) / .30) * .8, np.exp(-np.maximum(rr - edge(a), 0) / .10))
    refl = unit(v - 2 * (v * n).sum(-1, keepdims=True) * n); fres = (1 - np.clip(-(v * n).sum(-1, keepdims=True), 0, 1)) ** 5
    base = np.where(isb[..., None], np.array([.95, .47, .22]), np.array([.20, .225, .26])); col = np.zeros_like(p); k = 14
    for i in range(k): j = rng.normal(size=p.shape) * np.where(isb, .045, .20)[..., None]; col += room(unit(refl + j), .07) / k
    out = col * (base + (1 - base) * fres); lamp = unit(np.array([-.55, .85, .6])); out += base * (.02 + .22 * np.clip(n @ lamp, 0, 1)[..., None] * np.where(isb, .5, 1.)[..., None])
    # light from the hot rim, and its own glow
    w = np.array([0, 0, .30]) - p; dist = np.linalg.norm(w, axis=-1, keepdims=True); out += base * np.array([1.9, .62, .13]) * np.clip((unit(w) * n).sum(-1, keepdims=True) * .5 + .5, 0, 1) * np.where(isb, .16, .50)[..., None] / (dist ** 2 + .18)
    h = hot[..., None]; return out + np.array([3.4, .74, .06]) * h ** 1.4 * np.where(isb, .05, 1.)[..., None] + np.array([1.6, 1.1, .35]) * h ** 6 * np.where(isb, .0, 1.)[..., None]
def march(o, d, steps=150):
    t = np.full(o.shape[:-1], 2.6, F); live = np.ones(t.shape, bool)
    for _ in range(steps):
        if not live.any(): break
        q = scene(o[live] + d[live] * t[live][..., None])[0]; tt = t[live] + q; t[live] = tt; l = live.copy(); l[live] = (np.abs(q) > 4e-4) & (tt < 14); live = l
    return t
y, x = np.mgrid[0:N, 0:N].astype(F); X = ((x + .5) / N * 2 - 1); Y = 1 - (y + .5) / N * 2; d = unit(f + (X[..., None] * r_ + Y[..., None] * u_) / zoom); o = np.broadcast_to(cam, d.shape).astype(float)
t = march(o, d); hit = t < 13; p = o + d * t[..., None]; back = np.array([.040, .052, .070]) + np.array([.10, .15, .22]) * np.exp(-((X - .25) ** 2 + (Y - .25) ** 2) / .5)[..., None]; img = back.copy()
P, D = p[hit], d[hit]; n = normal(P); isb = scene(P)[1]; g = rng.normal(size=(P.shape[0], 1)) * .0; 
fine = np.sin(P[:, 0] * 61 + 9 * np.sin(P[:, 1] * 3.1)) * np.sin(P[:, 1] * 53 + 7 * np.sin(P[:, 0] * 2.3)); n = unit(n + np.where(isb, 0, .010)[:, None] * np.stack([fine, np.roll(fine, 7), 0 * fine], -1))
c = shade(P, n, D, isb); lamp = unit(np.array([-.55, .85, .6])); s = P + n * .012; q = np.ones(len(P)); tt = np.full(len(P), .02)
for _ in range(34): h = scene(s + lamp * tt[:, None])[0]; q = np.minimum(q, np.clip(14 * h / tt, 0, 1)); tt += np.clip(h, .02, .25)
occ = np.ones(len(P))
for k in (.05, .12, .25): occ -= np.clip(k - scene(P + n * k)[0] / .55, 0, 1) * .8
img[hit] = c * (.42 + .58 * q)[:, None] * np.clip(occ, .25, 1)[:, None]
fade = np.exp(-np.maximum(np.hypot(p[..., 0], p[..., 1]) - 2.0, 0) / 1.0)[..., None]; img = np.where(hit[..., None], img * fade + back * (1 - fade), img)
# sparks: streaks flying out of the hole, drawn in light
def put(v): w = v - cam; k = w @ f; return np.array([(w @ r_) / k * zoom, (w @ u_) / k * zoom])
glow = Image.new("L", (N, N)); core = Image.new("L", (N, N)); G, C = ImageDraw.Draw(glow), ImageDraw.Draw(core)
for _ in range(64):
    a = rng.uniform(0, 2 * np.pi); e = rng.uniform(.25, 1.0); v = np.array([np.cos(a) * e, np.sin(a) * e, rng.uniform(.25, 1.15)]); s0 = rng.uniform(.25, 1.9); s1 = s0 + rng.uniform(.10, .55) * (.5 + s0 * .5); st = np.array([np.cos(a) * .6, np.sin(a) * .6, .55]); A, B = [((q[0] + 1) / 2 * N, (1 - q[1]) / 2 * N) for q in (put(st + v * s0), put(st + v * s1))]; w = rng.uniform(.0012, .0040) * N; b = int(255 * rng.uniform(.45, 1)); G.line([A, B], fill=b, width=max(1, int(w * 2.4))); C.line([A, B], fill=b, width=max(1, int(w)))
gl = np.asarray(glow.filter(ImageFilter.GaussianBlur(N * .006)), F)[..., None] / 255; co = np.asarray(core.filter(ImageFilter.GaussianBlur(N * .0011)), F)[..., None] / 255; img = img + gl * np.array([1.1, .33, .05]) + co * np.array([2.6, 1.35, .42])
def blur(a, s):                     # Gaussian, by way of the frequencies
    g = np.exp(-2 * (np.pi * s) ** 2 * (np.fft.fftfreq(2 * N)[:, None] ** 2 + np.fft.rfftfreq(2 * N)[None] ** 2)); return np.stack([np.fft.irfft2(np.fft.rfft2(np.pad(a[..., i], ((0, N), (0, N)))) * g, (2 * N, 2 * N))[:N, :N] for i in range(3)], -1)
# bloom, tone curve, rounded square
lum = np.clip(img - 1.0, 0, 6); bl = np.zeros_like(img)
for s_, w in ((.008, .30), (.03, .18), (.08, .12)): bl += w * blur(lum, N * s_)
img = (img + bl) * .80; img = img * (2.51 * img + .03) / (img * (2.43 * img + .59) + .14); img = np.clip(img, 0, 1) ** (1 / 2.2); img *= (1 - .33 * np.clip(np.hypot(X, Y) - .55, 0, 1))[..., None]
rad, m = .225 * 2, .985; qx, qy = np.abs(X) - (m - rad), np.abs(Y) - (m - rad); sd = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - rad; alpha = np.clip(.5 - sd * N / 2, 0, 1); rim = np.exp(-(sd / .010 + 1.2) ** 2)[..., None]; img = np.clip(img + rim * np.array([.26, .31, .38]) * (.45 + .55 * np.clip(Y, -1, 1))[..., None], 0, 1)
im = Image.fromarray((np.dstack([img, alpha]) * 255 + .5).astype(np.uint8), "RGBA"); big = im.resize((512, 512), Image.LANCZOS); big.save("docs/icon.png", optimize=True); im.resize((256, 256), Image.LANCZOS).save("assets/icon.png", optimize=True)
sizes = [256, 128, 64, 48, 32, 24, 16]; ims = [im.resize((s, s), Image.LANCZOS).filter(ImageFilter.UnsharpMask(.6, 60 if s < 64 else 0, 0)) for s in sizes]; ims[0].save("assets/icon.ico", sizes=[(s, s) for s in sizes], append_images=ims[1:])
sheet = Image.new("RGB", (860, 540), (32, 36, 42)); sheet.paste(big, (10, 14), big); xx = 540
for s, q in zip(sizes, ims): sheet.paste(q, (xx if s >= 128 else 540 + sum(t + 14 for t in sizes[2:sizes.index(s)]), {256: 14, 128: 284}.get(s, 430)), q)
sheet.save("target/t/icon_sheet.png")
