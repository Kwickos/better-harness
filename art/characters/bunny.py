"""The bunny: yellow puffer vest over a night tee, shorts, long socks, one ear down."""

from wear import *  # noqa: F403

CLOSE = [
    (3.6, (0, -0.1, 5.85), (0, -30, -60, -90, -180)),
    (2.7, (0, 0, 3.3), (0, -30, -90, -150, -205)),
]


def build(col):
    fur = toon("fur", ("#b0b0ea", "#dcdcf6", "#eeeefc", "#ffffff"))
    pink = toon("ear", ("#e8708e", "#ff8fa8", "#ff9bb2", "#ffb6c6"))
    puff = toon("vest", ("#d08414", "#f2ab22", "#ffcd3c", "#ffe68a"))
    lining = toon("lining", ("#9a5a14", "#b06a18", "#bd761c", "#c98222"))
    night = toon("tee", ("#1f2140", "#2d3054", "#3a3d64", "#50547f"))
    sock = toon("sock", ("#b0b0ea", "#dcdcf6", "#f6f6ff", "#ffffff"))
    rose = toon("shoe", ("#c23f78", "#e85f96", "#ff82b0", "#ffb0cd"))

    c = stand("bunny", col)
    c.own = [("tail",)]
    c.meet = {("vest", "sleeve"), ("vest", "shirt"), ("vest", "zip"), ("shirt", "shorts"), ("sleeve", "arm"), ("arm", "hand"), ("shorts", "leg"), ("leg", "sock"),
              ("sock", "shoe"), ("shorts", "tail"), ("head", "ear"), ("head", "teeth")}
    face = Face(c)
    muzzle = ((0, -1.00, 0.45), (0.055, -0.97, 0.45), (0.17, -0.89, 0.27))
    head = skull(
        face, fur, fur, pink,
        nose1=(0, -0.985, 0.52), nose2=muzzle[0], t1=(0.085, -0.955, 0.52), t2=muzzle[1], t3=muzzle[2], lip=(0, plane_y(*muzzle, 0, 0.27), 0.27),
        chin=(0, -0.66, 0.08), m3=(0.28, -0.62, 0.16), m2=(0.34, 0.42), n1=(0.25, -0.17, 0.05), n2=(0.25, 0.17, 0.10), n3=(0.15, -0.09, -0.26), n4=(0.15, 0.10, -0.26), nape=(0, 0.29, 0.16), nape2=(0, 0.14, -0.26), gorge=(0, -0.29, 0.02), throat=(0, -0.15, -0.26),
        jw=(0.62, 0.32), tip1=(0.96, -0.02, 0.44), dip1=(0.80, -0.22, 0.30), tip2=(0.74, 0.02, 0.14), dip2=(0.48, -0.28, 0.08), low=(0.64, 0.24, 0.20), sa=(0.90, 0.20, 0.66),
        A=(0.44, -0.30, 1.52), B=(0.83, 1.08), C=(0.46, 0.24, 1.48), D=(0.88, 0.22, 1.10), fo=(0.48, 1.27), fore=(0, 1.25), b1=(0.46, 0.50, 1.32), b2=(0.66, 0.56, 0.90), b3=(0.54, 0.46, 0.34),
    )
    put(c, "head", head.shape(), "head")
    ball = [(0.225, 0.62), (0.205, 0.82), (0.28, 1.01), (0.44, 1.09), (0.60, 1.05), (0.69, 0.90), (0.67, 0.71), (0.56, 0.575), (0.36, 0.545)]
    face.eyes(
        ball, ("#b32a6c", "#f0559a", "#ff9cc6"), (((0.70, 0.90), (0.20, 0.84)), ((0.70, 0.70), (0.20, 0.67))),
        [(0.385, 0.99), (0.49, 1.00), (0.555, 0.88), (0.545, 0.72), (0.47, 0.64), (0.385, 0.65), (0.335, 0.76), (0.335, 0.90)], [(0.365, 0.86, 0.075, 0.09), (0.475, 0.70, 0.045, 0.05)],
        [(0.155, 0.80), (0.195, 0.97), (0.28, 1.09), (0.45, 1.165), (0.62, 1.125), (0.83, 1.17), (0.735, 1.055), (0.85, 1.04), (0.75, 0.94), (0.715, 0.86), (0.685, 0.885), (0.595, 1.04), (0.44, 1.08), (0.285, 1.0), (0.215, 0.82)],
        [(0.36, 0.555), (0.57, 0.585), (0.57, 0.565), (0.36, 0.53)],
    )
    face.mouth(muzzle, [(-0.012, 0.385), (0.06, 0.345), (0.13, 0.385)], 0.028)
    for s in (1, -1):
        face.draw([(0.60, 0.50), (0.70, 0.54), (0.745, 0.50), (0.70, 0.45), (0.61, 0.45)], "#ffb3c8", 0.008, "smile", s)
    # two front teeth, hanging from the lip
    y = plane_y(*muzzle, 0, 0.33)
    teeth = Shape().loft([[Vector((x, y - k, z)) for x, z in ((-0.055, 0.345), (0.055, 0.345), (0.050, 0.235), (-0.050, 0.235))] for k in (-0.04, 0.022)], sock)
    put(c, "head", teeth, "teeth")
    # ---- ears: one up, the other one folds forward
    ear = flap([((0.42, -0.02, 1.34), 0.15, 0.09), ((0.48, 0.02, 1.72), 0.215, 0.085), ((0.58, 0.07, 2.20), 0.245, 0.075), ((0.66, 0.10, 2.62), 0.19, 0.06), ((0.70, 0.11, 2.94), 0.03, 0.02)], (1, 0.18, 0), fur, pink, 0, 3)
    put(c, "head", ear, "ear L")
    ear = flap([((-0.42, -0.02, 1.34), 0.15, 0.09), ((-0.47, 0.02, 1.72), 0.215, 0.085), ((-0.55, 0.02, 2.12), 0.24, 0.075), ((-0.64, -0.12, 2.36), 0.24, 0.07), ((-0.76, -0.36, 2.30), 0.225, 0.065), ((-0.84, -0.52, 1.98), 0.17, 0.05), ((-0.87, -0.58, 1.72), 0.03, 0.02)], (1, -0.42, 0), fur, pink, 0, 6)
    put(c, "head", ear, "ear R")

    # ---- vest: rolls of down, in one mesh with its collar
    rows = [  # height, front, corner, side, back corner, back
        (4.20, 0.41, (0.33, 0.27), 0.41, (0.32, 0.31), 0.41),
        (4.08, 0.48, (0.39, 0.31), 0.48, (0.37, 0.36), 0.47),
        (3.97, 0.44, (0.37, 0.29), 0.45, (0.36, 0.33), 0.43),
        (3.82, 0.60, (0.62, 0.36), 0.78, (0.60, 0.42), 0.55),
        (3.60, 0.67, (0.72, 0.38), 0.87, (0.70, 0.47), 0.61),
        (3.45, 0.62, (0.66, 0.34), 0.78, (0.64, 0.42), 0.56),
        (3.26, 0.75, (0.74, 0.42), 0.87, (0.72, 0.52), 0.66),
        (3.08, 0.68, (0.67, 0.38), 0.78, (0.66, 0.46), 0.60),
        (2.88, 0.80, (0.76, 0.45), 0.89, (0.74, 0.55), 0.70),
        (2.70, 0.72, (0.69, 0.40), 0.80, (0.67, 0.48), 0.62),
    ]
    p = {}
    for i, (z, front, (cx, cf), side, (bx, by), back) in enumerate(rows):
        p.update({f"f{i}": (0, -front, z), f"c{i}": (cx, -cf, z), f"s{i}": (side, 0.02, z), f"d{i}": (bx, by, z), f"b{i}": (0, back, z)})
    p.update(fa=(0, -0.32, 4.19), ca=(0.26, -0.20, 4.20), sa=(0.32, 0, 4.21), da=(0.25, 0.24, 4.21), ba=(0, 0.32, 4.21))
    p.update(fo=(0, -0.29, 3.90), co=(0.24, -0.18, 3.90), so=(0.30, 0, 3.90), do=(0.23, 0.22, 3.90), bo=(0, 0.30, 3.90))
    vest = Half(**p)
    cols = "fcsdb"
    for a, b in zip(cols, cols[1:]):
        for i in range(len(rows) - 1):
            vest.face(puff, f"{a}{i} {b}{i} {b}{i + 1} {a}{i + 1}")
        vest.face(puff, f"{a}a {b}a {b}0 {a}0")
        vest.face(lining, f"{a}o {b}o {b}a {a}a")
    vest.face(lining, "fo co so do bo")
    vest.face(lining, "f9 c9 s9 d9 b9")
    put(c, "chest", vest.shape(), "vest")
    zip_ = {}
    for i, r in enumerate(rows):
        zip_.update({f"a{i}": (0, -r[1] - 0.03, r[0]), f"b{i}": (0.028, -r[1] - 0.012, r[0]), f"d{i}": (0.028, -r[1] + 0.05, r[0]), f"e{i}": (0, -r[1] + 0.05, r[0])})
    z = Half(**zip_)
    for i in range(len(rows) - 1):
        for a, b in ("ab", "bd", "de"):
            z.face(rose, f"{a}{i} {b}{i} {b}{i + 1} {a}{i + 1}")
    z.face(rose, "a0 b0 d0 e0").face(rose, "a9 b9 d9 e9")
    put(c, "chest", z.shape(), "zip")

    # ---- the tee shows under the vest and at the arms
    shirt = Half(a1=(0, -0.62, 2.80), a2=(0.62, -0.32, 2.80), a3=(0.72, 0.02, 2.80), a4=(0.60, 0.40, 2.80), a5=(0, 0.54, 2.80),
                 h1=(0, -0.70, 2.34), h2=(0.68, -0.38, 2.34), h3=(0.80, 0.02, 2.34), h4=(0.66, 0.48, 2.34), h5=(0, 0.60, 2.34))
    for i in range(1, 5):
        shirt.face(night, f"a{i} a{i + 1} h{i + 1} h{i}")
    shirt.face(night, "a1 a2 a3 a4 a5").face(night, "h1 h2 h3 h4 h5")
    put(c, "chest", shirt.shape(), "shirt")
    sleeve = Shape().loft([
        [Vector(q) for q in ((0.58, 0.02, 3.76), (0.52, -0.20, 3.60), (0.48, 0.02, 3.46), (0.52, 0.24, 3.60))],
        [Vector(q) for q in ((1.17, 0.02, 3.55), (1.04, -0.28, 3.36), (0.915, 0.02, 3.20), (1.04, 0.30, 3.36))]], night)
    pair(c, "chest", sleeve, "sleeve")
    pair(c, "chest", limb([((1.00, 0.03, 3.34), 0.09), ((1.075, 0.02, 3.06), 0.135), ((1.23, -0.03, 2.70), 0.125)], fur), "arm")
    pair(c, "chest", hand(fur, 0.06), "hand")

    # ---- shorts, legs, socks with two bands
    put(c, "hips", pants(night, end=1.28, wide=1.05, stripe=rose), "shorts")
    leg = lambda z, r, dy=0.0: [Vector((0.53 + r * math.sin(math.tau * (i + 0.5) / 8), dy - r * 1.05 * math.cos(math.tau * (i + 0.5) / 8), z)) for i in range(8)]
    pair(c, "hips", Shape().loft([leg(1.55, 0.21), leg(0.98, 0.20)], fur), "leg")
    s = Shape().loft([leg(1.12, 0.215), leg(1.08, 0.24), leg(1.02, 0.238), leg(0.95, 0.234), leg(0.89, 0.23), leg(0.82, 0.226), leg(0.58, 0.205, 0.02)], sock)
    for r in (2, 4):
        for i in range(8):
            s.m[r * 8 + i] = rose
    pair(c, "hips", s, "sock")
    shoes(c, rose, sock, toe=sock, side=rose, high=True)
    c.joint("tail0", "hips", (0, 0.34, 0.0))
    puffball = Shape().ball((0, 0.33, -0.16), 0.24, fur)
    c.report["tail"] = audit(puffball)
    c.part("tail0", puffball, "tail")
    return c
