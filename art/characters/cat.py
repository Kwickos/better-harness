"""The cat: coral hoodie, pale cargo pants, headphones."""

from wear import *  # noqa: F403

CLOSE = [
    (2.3, (0, -0.1, 5.25), (0, -30, -60, -90, -180)),
    (2.7, (0, 0, 3.3), (0, -30, -90, -150, -205)),
]


def build(col):
    fur = toon("fur", ("#474b70", "#636892", "#7a80ab", "#9aa0c8"))
    white = toon("white fur", ("#b0b0ea", "#dcdcf6", "#e9e9fb", "#ffffff"))
    stripe = toon("fur stripe", ("#33365a", "#4b4f78", "#5c618c", "#7379a6"))
    pink = toon("ear", ("#e8708e", "#ff8fa8", "#ff8fa8", "#ffabbd"))
    coral = toon("hoodie", ("#c23f5c", "#e85a68", "#ff7674", "#ffa196"))
    deep = toon("inside", ("#8f2c4c", "#a5344f", "#b53d56", "#c24a5e"))
    stone = toon("cargo", ("#a3a2cb", "#cbcbe6", "#e4e4f4", "#f8f8ff"))
    night = toon("headphones", ("#1b1c36", "#2b2d50", "#3b3e68", "#555986"))
    pale = toon("pad", ("#b0b0ea", "#dcdcf6", "#f4f4ff", "#ffffff"))

    c = stand("cat", col)
    c.own = [("tail",)]
    c.meet = {("hoodie", "hand"), ("hoodie", "pants"), ("hoodie", "hood"), ("hoodie", "pocket"), ("hoodie", "string"), ("hood", "string"),
              ("pants", "tail"), ("pants", "shoe"), ("pants", "cargo"), ("cups", "pads"), ("cups", "band"), ("pads", "head")}
    face = Face(c)
    muzzle = ((0, -1.00, 0.44), (0.06, -0.965, 0.445), (0.15, -0.90, 0.25))
    head = skull(
        face, fur, fur, pink, muzzle=white, jowl=white, jaw=white, neck=fur, ear=(0.90, -0.04, 2.06), rim=(0.92, 1.44), tip=fur, pink=pink,
        nose1=(0, -0.985, 0.525), nose2=muzzle[0], t1=(0.10, -0.945, 0.525), t2=muzzle[1], t3=muzzle[2], lip=(0, plane_y(*muzzle, 0, 0.25), 0.25),
        chin=(0, -0.64, 0.07), tip1=(1.08, 0.02, 0.36), dip1=(0.76, -0.24, 0.28), tip2=(0.80, 0.04, 0.05), A=(0.26, -0.30, 1.56), C=(0.36, 0.22, 1.49),
    )
    put(c, "head", head.shape(), "head")
    ball = [(0.20, 0.66), (0.215, 0.82), (0.33, 0.875), (0.66, 0.90), (0.71, 0.79), (0.64, 0.66), (0.48, 0.585), (0.30, 0.585)]
    face.eyes(
        ball, ("#4f8f1e", "#a6dc3c", "#d8f76a"), (((0.72, 0.80), (0.20, 0.72)), ((0.72, 0.70), (0.20, 0.635))),
        [(0.385, 0.885), (0.50, 0.905), (0.525, 0.76), (0.48, 0.60), (0.42, 0.592), (0.375, 0.73)], [(0.395, 0.80, 0.062, 0.065)],
        [(0.145, 0.78), (0.22, 0.90), (0.36, 0.95), (0.66, 0.985), (0.88, 1.05), (0.775, 0.93), (0.74, 0.865), (0.66, 0.885), (0.35, 0.855), (0.235, 0.81), (0.195, 0.72)],
        [(0.30, 0.595), (0.53, 0.605), (0.53, 0.585), (0.30, 0.57)],
    )
    face.mouth(muzzle, [(-0.012, 0.365), (0.055, 0.325), (0.125, 0.365)], 0.028)
    for s in (1, -1):
        for a, b in (((0.47, 0.44), (0.74, 0.48)), ((0.46, 0.375), (0.70, 0.365))):
            face.draw([a, b, (b[0], b[1] - 0.022), (a[0], a[1] - 0.022)], "#e9e9fb", 0.010, "smile", s)
        # two stripes on the forehead
        for x, top, low, w in ((0.055, 1.17, 0.98, 0.05), (0.20, 1.17, 1.05, 0.045)):
            face.draw([(x, top), (x + w, top), (x + w * 0.6, low)], stripe, 0.005, "smile", s)

    # ---- headphones: two cups on the cheeks, a band behind the ears
    for part, x0, x1, r0, r1, mat in (("pads", 0.835, 0.96, 0.20, 0.22, pale), ("cups", 0.955, 1.12, 0.25, 0.20, night)):
        ring = lambda x, r: [Vector((x, 0.10 + r * math.cos(math.tau * (i + 0.5) / 8), 0.80 + r * math.sin(math.tau * (i + 0.5) / 8))) for i in range(8)]
        sh = Shape().loft([ring(x0, r0), ring(x1, r1)], mat)
        if part == "cups":
            sh.pull(len(sh.f) - 1, (0.012, 0, 0), 0.62, coral)
        pair(c, "head", sh, part)
    nodes = [((1.03, 0.13, 0.90), (1, 0, 0.1)), ((1.03, 0.30, 1.22), (1, 0, 0.3)), ((0.84, 0.33, 1.52), (0.75, 0, 0.7)), ((0.44, 0.33, 1.71), (0.35, 0, 1)), ((0, 0.33, 1.76), (0, 0, 1))]
    points, order = {}, []
    for i, (p, n) in enumerate(nodes):
        p, n = Vector(p), Vector(n).normalized() * 0.028
        w = Vector((0, 0.07, 0))
        for k, q in (("a", p + n - w), ("b", p + n + w), ("d", p - n + w), ("e", p - n - w)):
            points[f"{k}{i}"] = tuple(q)
    band = Half(**points)
    for i in range(len(nodes) - 1):
        for a, b in ("ab", "bd", "de", "ea"):
            band.face(night, f"{a}{i} {b}{i} {b}{i + 1} {a}{i + 1}")
    band.face(night, "a0 e0 d0 b0")
    put(c, "head", band.shape(), "band")

    # ---- hoodie
    top = Top(puff=0.03)
    put(c, "chest", top.shape(coral, deep), "hoodie")
    hood = Half(
        i0=(0, -0.36, 4.03), o0=(0, -0.47, 3.96), l0=(0, -0.47, 3.80), b0=(0, -0.26, 3.80),
        i1=(0.30, -0.20, 4.14), i2=(0.37, 0.08, 4.23), i3=(0, 0.36, 4.25), o1=(0.44, -0.28, 4.09), o2=(0.58, 0.12, 4.15), o3=(0.36, 0.54, 4.14), o4=(0, 0.64, 4.16),
        l1=(0.50, -0.30, 3.90), l2=(0.64, 0.16, 3.86), l3=(0.36, 0.66, 3.62), l4=(0, 0.78, 3.44), b1=(0.30, -0.12, 3.80), b2=(0.38, 0.08, 3.78), b4=(0, 0.28, 3.58),
    )
    for mat, names in ((coral, "i1 o1 o2 i2"), (coral, "i2 o2 o3 o4 i3"), (coral, "o1 l1 l2 o2"), (coral, "o2 l2 l3 o3"), (coral, "o3 l3 l4 o4"), (coral, "l1 b1 b2 l2"),
                       (coral, "l2 b2 b4 l4 l3"), (deep, "i1 i2 b2 b1"), (deep, "i2 i3 b4 b2"),
                       (coral, "i0 o0 o1 i1"), (coral, "o0 l0 l1 o1"), (coral, "l0 b0 b1 l1"), (deep, "b0 i0 i1 b1")):
        hood.face(mat, names)
    put(c, "chest", hood.shape(), "hood")
    # A pocket for both hands: one raised plane per side, on the plane of the front.
    F, up = top.on, 0.045
    line = [(0, 3.02), (0.26, 3.02), (0.50, 2.72), (0.50, 2.47), (0, 2.47)]
    pocket = Half(**{f"a{i}": F(x, z, up) if x else (0, F(0, z)[1] - up * 1.15, z) for i, (x, z) in enumerate(line)}, **{f"b{i}": F(x, z, -0.02) if x else (0, F(0, z)[1] + 0.02, z) for i, (x, z) in enumerate(line)})
    pocket.face(coral, "a0 a1 a2 a3 a4").face(coral, "b0 b4 b3 b2 b1").face(coral, "a0 b0 b1 a1").face(deep, "a1 b1 b2 a2").face(coral, "a2 b2 b3 a3").face(coral, "a3 b3 b4 a4")
    put(c, "chest", pocket.shape(), "pocket")
    for s, end in ((1, 3.42), (-1, 3.30)):
        rows = []
        for z, w in ((3.86, 0.022), (end + 0.09, 0.022), (end, 0.03)):
            x = 0.17
            rows.append([Vector(F(x - w, z, -0.005)), Vector(F(x + w, z, -0.005)), Vector(F(x + w, z, 0.04)), Vector(F(x - w, z, 0.04))])
        sh = Shape().loft(rows, pale)
        if s == -1:
            sh = sh.mirrored()
        put(c, "chest", sh, "string " + ("L" if s == 1 else "R"))
    pair(c, "chest", hand(white, 0.0, -0.16, sleeve=True), "hand")

    # ---- cargo pants: a pocket on each thigh
    put(c, "hips", pants(stone, hip=0.90, wide=0.96), "pants")
    corners = [Vector(p) for p in ((0.468, -0.378, 2.20), (0.72, 0.018, 2.20), (0.9136, -0.04, 0.47), (0.616, -0.47, 0.47))]
    def thigh(u, v, out):
        a, b, d, e = corners
        n = (b - a).cross(e - a).normalized()
        n = n if n.x > 0 else -n
        return a.lerp(b, u).lerp(e.lerp(d, u), v) + n * out
    box = lambda u0, u1, v0, v1, low, high: Shape().loft([[thigh(u, v, k) for u, v in ((u0, v0), (u1, v0), (u1, v1), (u0, v1))] for k in (low, high)], stone)
    cargo = box(0.16, 0.90, 0.36, 0.60, -0.03, 0.07)
    lid = box(0.10, 0.96, 0.32, 0.41, -0.03, 0.10)
    at = len(cargo.v)
    cargo.v += lid.v
    cargo.f += [[i + at for i in f] for f in lid.f]
    cargo.m += lid.m
    pair(c, "hips", cargo, "cargo")
    shoes(c, night, coral, toe=pale, side=night)
    tail(c, [((0, 0.34, 2.00), 0.08), ((0.22, 0.76, 1.86), 0.12), ((0.70, 1.04, 1.84), 0.13), ((1.16, 1.10, 2.08), 0.13), ((1.38, 1.06, 2.58), 0.125), ((1.28, 1.02, 3.04), 0.11), ((1.40, 1.00, 3.42), 0.015)], fur, white, 2)
    return c

