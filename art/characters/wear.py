"""What the characters share: how they stand, the head, clothes, the tests and the light.

Heights are absolute (soles at 0, skull at 5.8). The head has its own origin at the neck.
Everything symmetrical is built from its right half, so both sides are cut the same way.
"""

import math
import os
import sys

import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import kit  # noqa: E402
from kit import Character, Half, Shape, audit, flat, scene, shoot, toon  # noqa: E402,F401

kit.SUN = Vector((-0.74, -0.42, 0.56)).normalized()
kit.STEPS = (0.24, 0.60, 0.92)
NECK = 4.27
BASE = {"hips": 2.2, "chest": 2.6, "head": 0.0}


def stand(name, col):
    c = Character(name, col)
    for joint, at in (("hips", (0, 0, 2.2)), ("chest", (0, 0, 0.4)), ("head", (0, 0, NECK - 2.6))):
        c.rest[joint] = Vector(at)
        c.joints[joint].location = at
    c.report, c.meet, c.own = {}, set(), [("tail",)]
    return c


def put(c, joint, shape, name, local=False):
    """A part of the body or of the clothes, given in absolute heights (or from the neck, for the head).
    `local`: already measured from the joint, as what is laid on another part."""
    for v in shape.v:
        v.z -= 0 if local else BASE[joint]
    c.report[name] = audit(shape)
    return c.part(joint, shape, name)


def pair(c, joint, shape, name):
    put(c, joint, shape.mirrored(), name + " R")
    put(c, joint, shape, name + " L")


def plane_y(a, b, d, x, z):
    """y of the point (x, z) on the plane of three points."""
    a, b, d = Vector(a), Vector(b), Vector(d)
    n = (b - a).cross(d - a)
    return a.y - (n.x * (x - a.x) + n.z * (z - a.z)) / n.y


def limb(path, mat, n=6, twist=0.5, flat_=1.0):
    """A tube along points, each with its radius; the rings follow the bend."""
    pts = [Vector(p) for p, _ in path]
    rings = []
    for i, (_, r) in enumerate(path):
        way = (pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]).normalized()
        side = way.cross(Vector((0, 1, 0))).normalized()
        front = side.cross(way)
        rings.append([pts[i] + side * r * math.cos(math.tau * (j + twist) / n) * flat_ + front * r * math.sin(math.tau * (j + twist) / n) for j in range(n)])
    return Shape().loft(rings, mat)


# ---------------------------------------------------------------- the head


def cut(poly, a, b):
    """The part of a drawing on the left of the line ab."""
    side = lambda p: (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    out = []
    for i, p in enumerate(poly):
        q = poly[(i + 1) % len(poly)]
        sp, sq = side(p), side(q)
        if sp >= 0:
            out.append(p)
        if sp * sq < 0:
            t = sp / (sp - sq)
            out.append((p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t))
    return out


class Face:
    """Each half of the face is one flat plane, folded along the nose: eyes are drawn on it."""

    LINE = "#28284a"

    def __init__(self, c):
        self.c = c

    def y(self, x, z):
        return -0.90 + 0.70 * x + 0.33 * (z - 0.70)

    def at(self, x, z, out=0.0):
        return Vector((x, self.y(x, z), z)) + Vector((0.70, -1, 0.33)).normalized() * out

    def draw(self, points, paint, lift, state, s):
        pts = [self.at(x, z, lift) for x, z in points]
        self.lay([Vector((s * p.x, p.y, p.z)) for p in pts], paint, state)

    def lay(self, pts, paint, state, joint="head"):
        c = self.c
        sh = Shape().add(pts, [list(range(len(pts)))], flat(paint) if isinstance(paint, str) else paint)
        o = sh.build(f"{c.name} face {state}", c.joints[joint], c.col)
        o.visible_shadow = False
        for p in o.data.polygons:
            if p.normal.y > 0:
                p.flip()
        if state in c.faces:
            c.faces[state].append(o)
        return o

    def eyes(self, ball, iris, bands, pupil, shine, lid, under=None):
        """`bands`: two lines across the ball, dark over the first one and light under the second."""
        dark, mid, light = iris
        for s in (1, -1):
            self.draw(ball, mid, 0.006, "open", s)
            self.draw(cut(ball, *bands[0][::-1]), dark, 0.009, "open", s)
            self.draw(cut(ball, *bands[1]), light, 0.009, "open", s)
            self.draw(pupil, "#0b0a16", 0.012, "open", s)
            for x, z, w, h in shine:
                # The light comes from the same side for both eyes.
                x = x if s == 1 else 2 * (sum(p[0] for p in pupil) / len(pupil)) - x - w
                self.draw([(x, z), (x + w * 0.1, z + h), (x + w, z + h * 1.05), (x + w * 0.9, z + h * 0.05)], "#ffffff", 0.015, "open", s)
            self.draw(lid, self.LINE, 0.018, "open", s)
            if under:
                self.draw(under, self.LINE, 0.018, "open", s)
        self.shut()

    def shut(self):
        for s in (1, -1):
            lid = [(0.17, 0.74), (0.32, 0.66), (0.50, 0.67), (0.68, 0.78), (0.80, 0.88)]
            self.draw(lid + [(x, z - 0.055) for x, z in lid[::-1]], self.LINE, 0.015, "closed", s)
            lid = [(0.17, 0.68), (0.32, 0.86), (0.48, 0.90), (0.62, 0.84), (0.74, 0.70)]
            self.draw(lid + [(x * 0.99 + 0.004, z - 0.065) for x, z in lid[::-1]], self.LINE, 0.015, "happy", s)

    def mouth(self, muzzle, line, thick=0.030, color="#6c6890"):
        """A line folded with the muzzle, whose three points give the plane."""
        a, b, d = (Vector(p) for p in muzzle)
        n = (b - a).cross(d - a).normalized()
        n = n if n.y < 0 else -n
        for s in (1, -1):
            for (x0, z0), (x1, z1) in zip(line, line[1:]):
                q = [Vector((x, plane_y(a, b, d, x, z), z)) + n * 0.012 for x, z in ((x0, z0), (x1, z1), (x1, z1 - thick), (x0, z0 - thick))]
                self.lay([Vector((s * v.x, v.y, v.z)) for v in q], color, "smile")


def skull(face, fur, mask, nose, muzzle=None, jowl=None, jaw=None, ear=None, rim=None, tip=None, pink=None, neck=None, **moved):
    """The head, in one mesh. `ear` is where its point is, `rim` (x, z) the bend of its outer edge;
    without it the skull is closed.
    A moved point given as (x, z) stays on the plane of the face."""
    jowl = jowl or mask
    muzzle, jaw, neck, tip = muzzle or mask, jaw or mask, neck or jaw or mask, tip or fur
    pts = dict(
        throat=(0, -0.19, -0.18), chin=(0, -0.62, 0.06), lip=(0, -1.08, 0.22), nose2=(0, -1.17, 0.40), nose1=(0, -1.15, 0.51),
        bridge=(0, 0.76), fore=(0, 1.20), crown1=(0, -0.36, 1.585), crown2=(0, 0.06, 1.575),
        back1=(0, 0.52, 1.44), back2=(0, 0.66, 1.02), back3=(0, 0.58, 0.40), nape=(0, 0.27, 0.16), nape2=(0, 0.18, -0.18),
        m1=(0.15, 0.74), under=(0.42, 0.60), m2=(0.30, 0.42), m3=(0.24, -0.62, 0.20),
        t1=(0.085, -1.11, 0.50), t2=(0.165, -1.06, 0.375), t3=(0.14, -0.99, 0.23),
        fo=(0.42, 1.20), ch=(0.82, 0.68), jw=(0.58, 0.27),
        tip1=(1.22, 0.02, 0.46), dip1=(0.76, -0.24, 0.36), tip2=(0.86, 0.04, 0.10), dip2=(0.48, -0.26, 0.08),
        sa=(0.86, 0.18, 0.62), low=(0.46, 0.24, 0.16),
        b1=(0.44, 0.50, 1.32), b2=(0.62, 0.56, 0.92), b3=(0.50, 0.48, 0.36),
        n1=(0.20, -0.13, 0.05), n2=(0.20, 0.15, 0.10), n3=(0.17, -0.11, -0.18), n4=(0.16, 0.11, -0.18),
        A=(0.32, -0.30, 1.55), B=(0.80, 0.98), C=(0.40, 0.22, 1.48), D=(0.86, 0.20, 1.02),
    )
    pts.update(moved)
    pts = {k: tuple(face.at(*v)) if len(v) == 2 else v for k, v in pts.items()}
    if ear:
        A, B, C, D, T = pts["A"], pts["B"], pts["C"], pts["D"], ear
        x, z = rim or (B[0] + (T[0] - B[0]) * 0.41 + 0.073, B[2] + (T[2] - B[2]) * 0.41)
        M = (x, plane_y(A, B, T, x, z), z)
        mix = lambda a, b, t: tuple(Vector(a).lerp(Vector(b), t))
        mid = (Vector(A) + Vector(B) + Vector(M) + Vector(T)) / 4
        small = lambda q, k=0.70: tuple(mid + (Vector(q) - mid) * k)
        pts.update(T=T, M=M, A2=mix(A, T, 0.70), M2=mix(M, T, 0.45), C2=mix(C, T, 0.70), D2=mix(D, T, 0.70), a=small(A), b=small(B), m=small(M), t=small(T))
    h = Half(**pts)
    f = h.face
    # face: the two colors share the same plane
    f(fur, "bridge m1 under ch B fo fore")
    f(mask, "under m1 m2 jw ch")
    # muzzle
    f(fur, "bridge nose1 t1 m1")
    f(muzzle, "m1 t1 t2 m2")
    f(muzzle, "m2 t2 t3 m3")
    f(muzzle, "t3 lip chin m3")
    f(muzzle, "t3 lip nose2 t2")
    f(nose, "nose1 nose2 t2 t1")
    f(jowl, "m2 m3 jw")
    # cheeks and jaw
    f(mask, "ch jw dip1 tip1")
    f(mask, "ch tip1 sa")
    f(mask, "tip1 dip1 low sa")
    f(jowl, "jw m3 dip2")
    f(jaw, "jw dip2 tip2 dip1")
    f(jaw, "dip1 tip2 low")
    f(jaw, "tip2 dip2 low")
    if "gorge" in pts:
        f(jaw, "dip2 m3 chin gorge n1")
        f(neck, "gorge throat n3 n1")
    else:
        f(jaw, "dip2 m3 chin throat n3 n1")
    f(jaw, "dip2 n1 n2 low")
    f(neck, "n1 n3 n4 n2")
    f(fur, "n2 n4 nape2 nape")
    f(fur, "throat nape2 n4 n3")
    # skull
    f(fur, "fore fo A crown1")
    f(fur, "fo B A")
    f(fur, "crown1 A C crown2")
    f(fur, "crown2 C b1 back1")
    f(fur, "C D b1")
    f(fur, "D sa b2 b1")
    f(fur, "B ch sa D")
    f(fur, "sa low b3 b2")
    f(fur, "back1 b1 b2 back2")
    f(fur, "back2 b2 b3 back3")
    f(fur, "back3 b3 low n2 nape")
    if not ear:
        f(fur, "A B D C")
        return h
    # ears: a flat front with a border, another color at the tip
    f(fur, "A a t A2")
    f(tip, "A2 t T")
    f(tip, "T t M2")
    f(fur, "M2 t m M")
    f(fur, "M m b B")
    f(fur, "B b a A")
    f(pink, "a b m t")
    f(fur, "A A2 C2 C")
    f(tip, "A2 T C2")
    f(fur, "C C2 D2 D")
    f(tip, "C2 T D2")
    f(fur, "D D2 M2 M B")
    f(tip, "D2 T M2")
    return h


def flap(path, side, fur, inner=None, first=0, last=None):
    """An ear: a flat strip that bends around `side`. Every step is (center, half width, half depth);
    the front is painted `inner` from step `first` to step `last`."""
    pts, side = [Vector(p) for p, _, _ in path], Vector(side).normalized()
    rings, front = [], None
    for i, (_, w, d) in enumerate(path):
        way = (pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]).normalized()
        front = side.cross(way).normalized()
        across = way.cross(front).normalized()
        p = pts[i]
        rings.append([p - across * w, p - across * w * 0.55 + front * d * 0.6, p + across * w * 0.55 + front * d * 0.6, p + across * w, p + across * w * 0.5 - front * d, p - across * w * 0.5 - front * d])
    sh = Shape().loft(rings, fur)
    if inner:
        for r in range(first, (len(path) - 1 if last is None else last)):
            sh.m[r * 6 + 1] = inner
    return sh


# ---------------------------------------------------------------- clothes


def pants(mat, end=0.47, stripe=None, cuff=None, wide=1.0, hip=1.0):
    """Wide pants, in one piece. `stripe`: a band down the outside. `cuff`: a band at the ankle.
    `hip`: narrower at the top, under a jacket gathered at the hem."""
    k = lambda x: 0.52 + (x - 0.52) * wide
    # Shorter legs keep the same lines, cut higher.
    t = (end - 0.47) / (2.20 - 0.47)
    leg = lambda hip, foot: tuple(f + (h - f) * t for h, f in zip(hip, foot)) + (end,)
    p = dict(
        w1=(0, -0.40, 2.58), w2=(0.46, -0.32, 2.58), w3=(0.62, 0.04, 2.58), w4=(0.44, 0.40, 2.58), w5=(0, 0.46, 2.58),
        c1=(0, -0.42, 2.12), c2=(0, 0.02, 2.00), c3=(0, 0.50, 2.12),
        h2=(0.52, -0.42, 2.20), h3=(0.80, 0.02, 2.20), h4=(0.56, 0.52, 2.20),
        i1=(0.13, -0.36, 1.92), i2=(0.12, 0.04, 1.90), i3=(0.13, 0.42, 1.92),
        l1=leg((0.13, -0.36), (k(0.18), -0.42)), l2=leg((0.52, -0.42), (k(0.62), -0.47)), l3=leg((0.80, 0.02), (k(0.93), -0.04)),
        l4=leg((0.56, 0.52), (k(0.70), 0.42)), l5=leg((0.13, 0.42), (k(0.20), 0.40)), l6=leg((0.12, 0.04), (k(0.13), 0.0)),
    )
    for n in ("w1", "w2", "w3", "w4", "w5", "h2", "h3", "h4") if hip != 1 else ():
        p[n] = (p[n][0] * hip, p[n][1] * hip, p[n][2])
    mix = lambda a, b, t: tuple(Vector(p[a]).lerp(Vector(p[b]), t))
    if stripe:
        p.update(hf=mix("h3", "h2", 0.22), lf=mix("l3", "l2", 0.22), hb=mix("h3", "h4", 0.20), lb=mix("l3", "l4", 0.20))
    w = Half(**p)
    f = w.face
    f(mat, "w1 w2 h2 c1")
    f(mat, "w2 w3 h3 hf h2" if stripe else "w2 w3 h3 h2")
    f(mat, "w3 w4 h4 hb h3" if stripe else "w3 w4 h4 h3")
    f(mat, "w4 w5 c3 h4")
    f(mat, "w1 w5 w4 w3 w2")
    f(mat, "c1 h2 i1")
    f(mat, "c3 i3 h4")
    f(mat, "c1 i1 i2 c2")
    f(mat, "c2 i2 i3 c3")
    f(mat, "h2 l2 l1 i1")
    if stripe:
        f(mat, "h2 hf lf l2")
        f(stripe, "hf h3 l3 lf")
        f(stripe, "h3 hb lb l3")
        f(mat, "hb h4 l4 lb")
    else:
        f(mat, "h2 h3 l3 l2")
        f(mat, "h3 h4 l4 l3")
    f(mat, "h4 i3 l5 l4")
    f(mat, "i1 l1 l6 i2")
    f(mat, "i2 l6 l5 i3")
    ring = "l1 l2 lf l3 lb l4 l5 l6" if stripe else "l1 l2 l3 l4 l5 l6"
    if not cuff:
        f(mat, ring)
        return w.shape()
    # The leg is gathered over a tight band.
    names = ring.split()
    mid = sum((Vector(p[n]) for n in names), Vector()) / len(names)
    for n in names:
        q = Vector(p[n])
        for new, z in (("u" + n, end - 0.03), ("v" + n, end - cuff[1])):
            w.p[new] = Vector((mid.x + (q.x - mid.x) * 0.80, mid.y + (q.y - mid.y) * 0.80, z))
    for a, b in zip(names, names[1:] + names[:1]):
        f(mat, f"{a} {b} u{b} u{a}")
        f(cuff[0], f"u{a} u{b} v{b} v{a}")
    f(cuff[0], " ".join("v" + n for n in names))
    return w.shape()


def shoes(c, upper, sole, toe=None, side=None, x=0.53, turn=9, high=False):
    """A block with a slope, on a colored sole. `high`: with a wide top, for a leg that shows."""
    toe, side = toe or upper, side or upper
    k = Half(
        a=(0, -0.72, 0.0), b=(0.24, -0.68, 0.0), d=(0.35, -0.30, 0.0), e=(0.33, 0.36, 0.0), g=(0, 0.44, 0.0),
        a1=(0, -0.74, 0.13), b1=(0.25, -0.70, 0.13), d1=(0.37, -0.30, 0.13), e1=(0.34, 0.38, 0.13), g1=(0, 0.46, 0.13),
        a2=(0, -0.66, 0.27), b2=(0.20, -0.62, 0.27), d2=(0.30, -0.22, 0.34), e2=(0.27, 0.28, 0.42), g2=(0, 0.36, 0.42),
        a3=(0, -0.24, 0.50), b3=(0.17, -0.22, 0.50), a4=(0, -0.06, 0.62), b4=(0.13, -0.05, 0.62), e4=(0.13, 0.20, 0.62), g4=(0, 0.24, 0.62),
    )
    if high:
        for n, q in dict(a3=(0, -0.36, 0.50), b3=(0.23, -0.31, 0.50), a4=(0, -0.29, 0.70), b4=(0.25, -0.24, 0.70), e4=(0.25, 0.27, 0.70), g4=(0, 0.33, 0.70), e2=(0.29, 0.32, 0.42), g2=(0, 0.39, 0.42)).items():
            k.p[n] = Vector(q)
    f = k.face
    f(sole, "a g e d b")
    f(sole, "a b b1 a1")
    f(sole, "b d d1 b1")
    f(sole, "d e e1 d1")
    f(sole, "e g g1 e1")
    f(toe, "a1 b1 b2 a2")
    f(toe, "b1 d1 d2 b2")
    f(side, "d1 e1 e2 d2")
    f(side, "e1 g1 g2 e2")
    f(upper, "a2 b2 b3 a3")
    f(upper, "b2 d2 b3")
    f(upper, "a3 b3 b4 a4")
    f(upper, "b3 d2 e2 e4 b4")
    f(upper, "e2 g2 g4 e4")
    f(upper, "a4 b4 e4 g4")
    for s in (1, -1):
        sh = k.shape()
        for v in sh.v:
            vx, vy = v.x, v.y
            a = math.radians(turn * s)
            v.x, v.y = vx * math.cos(a) - vy * math.sin(a) + x * s, vx * math.sin(a) + vy * math.cos(a)
        put(c, "hips", sh, f"shoe {'L' if s == 1 else 'R'}")


def hand(mat, x=0.0, z=0.0, sleeve=False):
    """A mitten; under a long sleeve it starts thinner, inside the cuff."""
    start = [((1.23, -0.04, 2.76), 0.08), ((1.235, -0.045, 2.62), 0.12)] if sleeve else [((1.16, -0.03, 2.74), 0.12)]
    fist = limb(start + [((1.22, -0.06, 2.50), 0.20), ((1.22, -0.10, 2.28), 0.195), ((1.18, -0.12, 2.10), 0.10)], mat)
    thumb = min(range(len(fist.f)), key=lambda i: (sum((fist.v[j] for j in fist.f[i]), Vector()) / len(fist.f[i]) - Vector((1.17, -0.30, 2.40))).length)
    fist.pull(thumb, (-0.07, -0.08, 0.02), 0.6)
    for v in fist.v:
        v.x += x
        v.z += z
    return fist


def tail(c, path, fur, tip=None, last=0, n=6):
    """A tube whose `last` pieces have another color."""
    c.joint("tail0", "hips", (0, 0.34, 0.0))
    sh = limb(path, fur, n)
    if tip:
        for i in range((len(path) - 1 - last) * n, (len(path) - 1) * n):
            sh.m[i] = tip
        sh.m[-1] = tip
    for v in sh.v:
        v.y -= 0.34
        v.z -= 2.2
    c.report["tail"] = audit(sh)
    c.part("tail0", sh, "tail")


class Top:
    """A jacket or a hoodie: chest, long sleeves gathered on cuffs, a band at the hem.
    The front of each half is one plane; `open` shows what is worn under it."""

    def __init__(self, hem=2.42, front=(0.32, 0.74, 0.36), side=0.88, back=0.60, puff=0.0):
        self.hem = hem
        at, low, corner = front
        self.f0, self.f1, self.f2 = (0, -at, 4.06), (0, -low, hem), (0.78, -corner, hem)
        F = self.on
        self.p = dict(
            neck1=(0, -at, 4.06), neck2=(0, 0.34, 4.14), s1=(0.40, -0.05, 4.12),
            in1=(0, -0.27, 3.80), in2=(0, 0.27, 3.82), in3=(0.32, 0.0, 3.82),
            y1=F(0, 3.52), y5=(0, 0.34 + (back - 0.34) * 0.36, 3.52),
            hem1=F(0, hem), hem2=F(0.78, hem), hem3=(side, 0.0, hem), hem4=(0.76, back - 0.10, hem), hem5=(0, back, hem),
            pit1=F(0.66, 3.34), pit2=(0.72, 0.02, 3.24), pit3=(0.66, 0.33, 3.34),
            top0=(0.98 + puff, 0.02, 3.68), fr0=(0.89, -0.29, 3.45), bot0=(0.79, 0.02, 3.26), bk0=(0.89, 0.33, 3.45),
            top1=(1.29 + puff, 0.03, 3.10), fr1=(1.11, -0.27, 3.02), bot1=(0.94, 0.03, 2.96), bk1=(1.11, 0.31, 3.02),
            top2=(1.45, -0.02, 2.73), fr2=(1.22, -0.30, 2.68), bot2=(1.00, -0.02, 2.65), bk2=(1.22, 0.26, 2.68),
            top3=(1.40, -0.03, 2.63), fr3=(1.23, -0.21, 2.60), bot3=(1.06, -0.03, 2.58), bk3=(1.23, 0.15, 2.60),
            top4=(1.40, -0.04, 2.47), fr4=(1.23, -0.22, 2.45), bot4=(1.06, -0.04, 2.43), bk4=(1.23, 0.14, 2.45),
        )

    def on(self, x, z, out=0.0):
        """Point of the front."""
        n = (Vector(self.f1) - Vector(self.f0)).cross(Vector(self.f2) - Vector(self.f0)).normalized()
        n = n if n.y < 0 else -n
        return tuple(Vector((x, plane_y(self.f0, self.f1, self.f2, x, z), z)) + n * out)

    def shape(self, body, hollow, sleeve=None, cuff=None, rib=None, yoke=None, stripe=None, under=None, gap=(0.13, 0.24), collar=None, lining=None):
        sleeve, cuff, rib, yoke = sleeve or body, cuff or body, rib or body, yoke or body
        p = dict(self.p)
        low = self.hem
        for i in range(1, 6):
            x, y, _ = p[f"hem{i}"]
            p[f"r{i}"], p[f"q{i}"] = (x * 0.92, y * 0.90, low - 0.05), (x * 0.90, y * 0.88, low - 0.24)
        if under:
            # The two edges of the opening, and what is seen between them, a little deeper.
            F, d = self.on, 0.07
            w = lambda z: gap[0] + (gap[1] - gap[0]) * (4.06 - z) / (4.06 - low)
            wy = w(3.52)
            deep = lambda q: (q[0], q[1] + d, q[2])
            p.update(e0=F(w(4.06), 4.06), ey=F(wy, 3.52), e1=F(w(low), low))
            for a, b in (("r1", "er"), ("q1", "eq")):
                x0, y0, z0 = p[a]
                x2, y2, _ = p[a[0] + "2"]
                t = w(low) / x2
                p[b] = (w(low), y0 + (y2 - y0) * t, z0)
            for k in ("e0", "ey", "e1", "er", "eq"):
                p["d" + k] = deep(p[k])
            for k in ("neck1", "y1", "hem1", "r1", "q1"):
                p[k] = deep(p[k])
            # The tee hangs straight behind the band of the hem.
            for a, m, b in (("y1", ("hem1", "r1"), "q1"), ("dey", ("de1", "der"), "deq")):
                for k in m:
                    t = (p[a][2] - p[k][2]) / (p[a][2] - p[b][2])
                    p[k] = (p[k][0], p[a][1] + (p[b][1] - p[a][1]) * t, p[k][2])
        if stripe:
            mix = lambda a, b, t: tuple(Vector(p[a]).lerp(Vector(p[b]), t))
            for i in range(3):
                p[f"tf{i}"], p[f"tb{i}"] = mix(f"top{i}", f"fr{i}", 0.30), mix(f"top{i}", f"bk{i}", 0.30)
        if collar:
            p.update(k1=(0, -0.43, 4.19), k2=(0.41, 0.0, 4.24), k3=(0, 0.42, 4.27), j1=(0, -0.33, 4.19), j2=(0.33, 0.02, 4.23), j3=(0, 0.33, 4.26))
        t = Half(**p)
        f = t.face
        if under:
            f(yoke, "e0 s1 pit1 ey")
            f(body, "ey pit1 hem2 e1")
            f(rib, "e1 hem2 r2 er")
            f(rib, "er r2 q2 eq")
            for a, b in (("e0", "ey"), ("ey", "e1"), ("e1", "er"), ("er", "eq")):
                f(lining or body, f"{a} {b} d{b} d{a}")
            for a, b, a0, b0 in (("de0", "dey", "neck1", "y1"), ("dey", "de1", "y1", "hem1"), ("de1", "der", "hem1", "r1"), ("der", "deq", "r1", "q1")):
                f(under, f"{a0} {a} {b} {b0}")
            f(body, "e0 de0 neck1 in1 in3 s1")
        else:
            f(yoke, "neck1 s1 pit1 y1")
            f(body, "y1 pit1 hem2 hem1")
            f(rib, "hem1 hem2 r2 r1")
            f(rib, "r1 r2 q2 q1")
            if not collar:
                f(body, "neck1 in1 in3 s1")
        f(yoke, "neck2 y5 pit3 s1")
        f(body, "y5 hem5 hem4 pit3")
        f(body, "pit1 pit2 hem3 hem2")
        f(body, "pit2 pit3 hem4 hem3")
        for a, b in ((2, 3), (3, 4), (4, 5)):
            f(rib, f"hem{a} hem{b} r{b} r{a}")
            f(rib, f"r{a} r{b} q{b} q{a}")
        f(hollow, "q1 deq eq q2 q3 q4 q5" if under else "q1 q2 q3 q4 q5")
        if collar:
            f(collar, "neck1 s1 k2 k1")
            f(collar, "s1 neck2 k3 k2")
            f(collar, "k1 k2 j2 j1")
            f(collar, "k2 k3 j3 j2")
            f(hollow, "j1 j2 in3 in1")
            f(hollow, "j2 j3 in2 in3")
        else:
            f(body, "s1 in3 in2 neck2")
        f(hollow, "in1 in2 in3")
        # shoulders and sleeves
        f(sleeve, "s1 top0 fr0 pit1") if not stripe else (f(sleeve, "s1 tf0 fr0 pit1"), f(stripe, "s1 top0 tf0"))
        f(sleeve, "pit1 fr0 bot0 pit2")
        f(sleeve, "pit2 bot0 bk0 pit3")
        f(sleeve, "s1 pit3 bk0 top0") if not stripe else (f(sleeve, "s1 pit3 bk0 tb0"), f(stripe, "s1 tb0 top0"))
        for i in (0, 1):
            j = i + 1
            if stripe:
                f(stripe, f"top{i} top{j} tf{j} tf{i}")
                f(sleeve, f"tf{i} tf{j} fr{j} fr{i}")
                f(sleeve, f"bk{i} bk{j} tb{j} tb{i}")
                f(stripe, f"tb{i} tb{j} top{j} top{i}")
            else:
                f(sleeve, f"top{i} top{j} fr{j} fr{i}")
                f(sleeve, f"bk{i} bk{j} top{j} top{i}")
            f(sleeve, f"fr{i} fr{j} bot{j} bot{i}")
            f(sleeve, f"bot{i} bot{j} bk{j} bk{i}")
        ring = ["top", "tf", "fr", "bot", "bk", "tb"] if stripe else ["top", "fr", "bot", "bk"]
        for a, b in zip(ring, ring[1:] + ring[:1]):
            # The stripe stops at the cuff: its two edges join the corner next to them.
            a3, b3 = {"tf": "top", "tb": "top"}.get(a, a), {"tf": "top", "tb": "top"}.get(b, b)
            f(sleeve, f"{a}2 {b}2 {b3}3 {a3}3" if a3 != b3 else f"{a}2 {b}2 {a3}3")
        for a, b in (("top", "fr"), ("fr", "bot"), ("bot", "bk"), ("bk", "top")):
            f(cuff, f"{a}3 {b}3 {b}4 {a}4")
        f(cuff, "top4 bk4 bot4 fr4")
        return t.shape()


# ---------------------------------------------------------------- a strap around the body


def taut(mesh, o, along, deep, across, half):
    """What a strap pulled around the mesh follows: the convex outline of the slice it covers.
    Everything of the mesh under the strap is inside, so the strap cannot go through it."""
    pts, slices = [], {-half: [], half: []}
    d = [(v.co - o).dot(across) for v in mesh.vertices]
    pts += [v.co for v, k in zip(mesh.vertices, d) if abs(k) <= half]
    edges = {tuple(sorted((p.vertices[i], p.vertices[(i + 1) % len(p.vertices)]))) for p in mesh.polygons for i in range(len(p.vertices))}
    for a, b in edges:
        for level in (-half, half):
            if (d[a] - level) * (d[b] - level) < 0:
                pts.append(mesh.vertices[a].co.lerp(mesh.vertices[b].co, (level - d[a]) / (d[b] - d[a])))
                slices[level].append(pts[-1])
    flat2 = sorted({(round((p - o).dot(along), 5), round((p - o).dot(deep), 5)) for p in pts})
    turn = lambda a, b, c: (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])

    def chain(ps):
        out = []
        for p in ps:
            while len(out) > 1 and turn(out[-2], out[-1], p) <= 1e-6:
                out.pop()
            out.append(p)
        return out[:-1]

    hull = chain(flat2) + chain(flat2[::-1])
    n, sides = len(hull), []
    for i in range(n):
        a, b = Vector(hull[i]), Vector(hull[(i + 1) % n])
        if (b - a).length > 0.07:
            w = (b - a).normalized()
            sides.append(Vector((w.y, -w.x)))
    reach = lambda w, level: max(p.dot(along) * w.x + p.dot(deep) * w.y for p in ((q - o) for q in slices[level]))
    return [(w, reach(w, -half), reach(w, half)) for w in sides]


def cross2(a, b, c, d):
    """Where the lines ab and cd meet."""
    r, s_ = (b[0] - a[0], b[1] - a[1]), (d[0] - c[0], d[1] - c[1])
    k = ((c[0] - a[0]) * s_[1] - (c[1] - a[1]) * s_[0]) / (r[0] * s_[1] - r[1] * s_[0])
    return (a[0] + r[0] * k, a[1] + r[1] * k)


def grown(sides, edge, by):
    """The outline of one edge of the strap (1 or 2), `by` away from the cloth."""
    lines = []
    for side in sides:
        w, far = side[0], side[edge] + by
        lines.append((w * far, w * far + Vector((-w.y, w.x))))
    return [tuple(cross2(*lines[i - 1], *lines[i])) for i in range(len(lines))]


# ---------------------------------------------------------------- tests, light and camera


def tested(c):
    """Every pair of parts: triangles of one going through the other, unless they are meant to meet."""
    bpy.context.view_layer.update()
    trees = {}
    for o in c.col.objects:
        # A joint may have the same name as its part, and drawings lie on the skin.
        name = o.name.split(".")[0][len(c.name) + 1 :]
        if o.type == "MESH" and not name.startswith("face"):
            trees[name] = BVHTree.FromPolygons([o.matrix_world @ v.co for v in o.data.vertices], [list(p.vertices) for p in o.data.polygons])
    names, clips, held, count = sorted(trees), {}, {}, 0
    plain = lambda n: n[:-2] if n[-2:] in (" L", " R") else n
    meet = {frozenset(m) for m in c.meet}
    for i, a in enumerate(names):
        for b in names[i + 1 :]:
            count += 1
            n = len(trees[a].overlap(trees[b]))
            allowed = frozenset((plain(a), plain(b))) in meet and not (a[-2:] == " L" and b[-2:] == " R" or a[-2:] == " R" and b[-2:] == " L")
            if allowed:
                held[f"{a} / {b}"] = n
            elif n:
                clips[f"{a} / {b}"] = n
    return count, clips, held


def own_light(s, *groups):
    """Every group of parts gets a sun that only it can block; the main one leaves them alone."""
    sun = bpy.data.objects["sun"]
    others = bpy.data.collections.new("lit together")
    for names in groups:
        alone = bpy.data.collections.new("lit alone")
        for n in names:
            alone.objects.link(bpy.data.objects[n])
            others.objects.link(bpy.data.objects[n])
        second = sun.copy()
        s.collection.objects.link(second)
        second.light_linking.receiver_collection = alone
        second.light_linking.blocker_collection = alone
    sun.light_linking.receiver_collection = others
    for o in others.collection_objects:
        o.light_linking.link_state = "EXCLUDE"


def lens(s, tall, center, distance=17.0, up=1.2):
    """A long lens, a little above the character."""
    cam = bpy.data.cameras.new("camera")
    cam.sensor_fit = "VERTICAL"
    cam.angle = 2 * math.atan(tall / 2 / distance)
    o = bpy.data.objects.new("camera", cam)
    c = Vector(center)
    o.location = c + Vector((0, -distance, up))
    o.rotation_mode = "QUATERNION"
    o.rotation_quaternion = (o.location - c).to_track_quat("Z", "Y")
    s.collection.objects.link(o)
    s.camera = o
