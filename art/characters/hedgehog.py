"""The hedgehog: night track suit with lime bands, quills with pale tips."""

from wear import *  # noqa: F403

CLOSE = [
    (2.5, (0, 0.1, 5.15), (0, -30, -60, -90, -180)),
    (2.7, (0, 0, 3.3), (0, -30, -90, -150, -205)),
]


def build(col):
    skin = toon("skin", ("#bd947f", "#dcb698", "#f0d0ac", "#ffe6c6"))
    pale = toon("muzzle", ("#c9b4d0", "#e9dbe2", "#fbf2ea", "#ffffff"))
    quill = toon("quills", ("#4a2f3a", "#65424a", "#7d5552", "#966a5e"))
    point = toon("quill tips", ("#b08a80", "#d3ae98", "#ecd0b0", "#fff0d2"))
    dark = toon("nose", ("#26264a", "#35355c", "#454570", "#5c5c8c"))
    pink = toon("ear", ("#c86a6c", "#dd8480", "#e8958c", "#f0aa9c"))
    night = toon("track suit", ("#1b1c36", "#272947", "#33355a", "#4a4d7a"))
    lime = toon("lime", ("#7fae1e", "#a5d52c", "#c6f24a", "#e6ff94"))
    white = toon("shoe", ("#b0b0ea", "#dcdcf6", "#f6f6ff", "#ffffff"))
    hollow = toon("inside", ("#12132a", "#161730", "#1a1b36", "#1e203c"))

    c = stand("hedgehog", col)
    c.own = []
    c.meet = {("jacket", "hand"), ("jacket", "pants"), ("jacket", "zip"), ("pants", "shoe"), ("head", "ear"), ("head", "quills"), ("quills", "ear")}
    face = Face(c)
    muzzle = ((0, -1.36, 0.50), (0.075, -1.285, 0.49), (0.15, -1.06, 0.29))
    head = skull(
        face, skin, skin, dark, muzzle=pale, jowl=pale, jaw=pale, neck=skin,
        nose1=(0, -1.335, 0.60), nose2=muzzle[0], t1=(0.10, -1.27, 0.59), t2=muzzle[1], t3=muzzle[2], lip=(0, plane_y(*muzzle, 0, 0.28), 0.28),
        chin=(0, -0.64, 0.09), m1=(0.15, 0.76), m2=(0.32, 0.45), m3=(0.26, -0.60, 0.18), n1=(0.19, -0.13, 0.05), n2=(0.19, 0.14, 0.10), n3=(0.15, -0.09, -0.26), n4=(0.15, 0.10, -0.26), nape=(0, 0.26, 0.16), nape2=(0, 0.14, -0.26), gorge=(0, -0.24, 0.02), throat=(0, -0.15, -0.26),
        jw=(0.60, 0.32), tip1=(0.88, -0.02, 0.44), dip1=(0.77, -0.22, 0.30), tip2=(0.68, 0.02, 0.14), dip2=(0.46, -0.28, 0.08), low=(0.58, 0.22, 0.20), sa=(0.84, 0.18, 0.62),
        fore=(0, 1.36), fo=(0.46, 1.34), crown1=(0, -0.38, 1.57), crown2=(0, 0.04, 1.56), A=(0.40, -0.32, 1.50), B=(0.80, 1.05), C=(0.40, 0.20, 1.46), D=(0.82, 0.18, 1.06),
        b1=(0.42, 0.46, 1.30), b2=(0.58, 0.50, 0.90), b3=(0.46, 0.44, 0.36), back1=(0, 0.48, 1.40), back2=(0, 0.58, 1.0), back3=(0, 0.52, 0.40),
    )
    put(c, "head", head.shape(), "head")
    ball = [(0.22, 0.66), (0.24, 0.82), (0.35, 0.92), (0.54, 0.955), (0.655, 0.88), (0.63, 0.71), (0.50, 0.62), (0.32, 0.61)]
    face.eyes(
        ball, ("#1d6fa8", "#36b3e6", "#86e4ff"), (((0.66, 0.86), (0.20, 0.80)), ((0.66, 0.73), (0.20, 0.69))),
        [(0.385, 0.91), (0.49, 0.93), (0.535, 0.80), (0.50, 0.66), (0.42, 0.64), (0.355, 0.72), (0.35, 0.83)], [(0.375, 0.80, 0.068, 0.075)],
        [(0.165, 0.74), (0.225, 0.89), (0.345, 0.985), (0.55, 1.03), (0.79, 1.02), (0.71, 0.93), (0.68, 0.865), (0.645, 0.88), (0.535, 0.945), (0.355, 0.905), (0.255, 0.82), (0.215, 0.70)],
        [(0.32, 0.62), (0.52, 0.635), (0.52, 0.615), (0.32, 0.595)],
    )
    face.mouth(muzzle, [(-0.012, 0.39), (0.055, 0.35), (0.125, 0.385)], 0.028, "#5a4458")
    # ---- quills: a grid over the back of the head, each cell a spike
    rows = [
        [(0, -0.52, 1.60), (0.60, -0.36, 1.42), (0.94, -0.06, 0.88), (0.76, 0.06, 0.32)],
        [(0, 0.02, 1.82), (0.68, 0.10, 1.56), (1.02, 0.24, 0.88), (0.76, 0.30, 0.22)],
        [(0, 0.54, 1.66), (0.58, 0.54, 1.42), (0.82, 0.62, 0.84), (0.58, 0.56, 0.24)],
        [(0, 0.88, 1.28), (0.32, 0.86, 1.14), (0.40, 0.88, 0.80), (0.28, 0.78, 0.36)],
    ]
    p = {f"k{i}{j}": q for i, r in enumerate(rows) for j, q in enumerate(r)}
    p.update(e1=(0, 0.93, 0.84), e2=(0, 0.82, 0.38), core=(0, 0.10, 0.34))
    q = Half(**p)
    cells = [(f"k{i}{j}", f"k{i}{j + 1}", f"k{i + 1}{j + 1}", f"k{i + 1}{j}") for i in range(3) for j in range(3)] + [("k30", "k31", "k32", "e1"), ("e1", "k32", "k33", "e2")]
    middle = Vector((0, 0.15, 0.85))
    for k, cell in enumerate(cells):
        v = [Vector(p[n]) for n in cell]
        m = sum(v, Vector()) / 4
        n = (v[2] - v[0]).cross(v[3] - v[1]).normalized()
        n = n if n.dot(m - middle) > 0 else -n
        way = (n * 0.75 + Vector((0, 0.62, 0.38))).normalized()
        long = 0.62 if k in (0, 1, 3, 4) else 0.54 if k < 9 and cell[0][2] != "2" else 0.40
        tip = m + way * long
        for i, (name, at) in enumerate(zip(cell, v)):
            q.p[f"m{k}{i}"] = at.lerp(tip, 0.70)
        q.p[f"t{k}"] = tip
        for i in range(4):
            j = (i + 1) % 4
            q.face(quill, f"{cell[i]} {cell[j]} m{k}{j} m{k}{i}")
            q.face(point, f"m{k}{i} m{k}{j} t{k}")
    q.face(quill, "k00 k01 k02 k03 core").face(quill, "core k03 k13 k23 k33 e2")
    put(c, "head", q.shape(), "quills")
    ear = flap([((0.74, -0.20, 1.10), 0.11, 0.05), ((0.86, -0.25, 1.24), 0.15, 0.05), ((0.95, -0.27, 1.36), 0.12, 0.045), ((0.99, -0.27, 1.42), 0.05, 0.03)], (0.75, 0.15, -0.65), skin, pink, 0, 3)
    pair(c, "head", ear, "ear")
    # ---- track suit
    top = Top(hem=2.44, front=(0.34, 0.72, 0.34))
    put(c, "chest", top.shape(night, hollow, yoke=lime, stripe=lime, sleeve=night, cuff=night, rib=night, collar=night), "jacket")
    z = {}
    F = top.on
    for i, (h, y) in enumerate(((4.18, -0.43), (4.06, -0.34), (2.44, -0.72), (2.39, -0.72 * 0.9))):
        z.update({f"a{i}": (0, y - 0.035, h), f"b{i}": (0.026, y - 0.015, h), f"d{i}": (0.026, y + 0.05, h), f"e{i}": (0, y + 0.05, h)})
    zip_ = Half(**z)
    for i in range(3):
        for a, b_ in ("ab", "bd", "de"):
            zip_.face(white, f"{a}{i} {b_}{i} {b_}{i + 1} {a}{i + 1}")
    zip_.face(white, "a0 b0 d0 e0").face(white, "a3 b3 d3 e3")
    put(c, "chest", zip_.shape(), "zip")
    pair(c, "chest", hand(skin, 0.0, -0.16, sleeve=True), "hand")
    put(c, "hips", pants(night, end=0.66, stripe=lime, cuff=(night, 0.16), hip=0.88), "pants")
    shoes(c, white, lime, toe=white, side=night)
    return c
