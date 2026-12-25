"""The dog: green varsity jacket open over a white tee, sand pants, cap backwards."""

from wear import *  # noqa: F403

CLOSE = [
    (2.5, (0, 0.05, 5.15), (0, -30, -60, -90, -180)),
    (2.7, (0, 0, 3.3), (0, -30, -90, -150, -205)),
]


def build(col):
    fur = toon("fur", ("#c07a34", "#dd9a48", "#efb560", "#ffd38c"))
    brown = toon("ears", ("#7c4426", "#995a32", "#b26c3c", "#cb8650"))
    cream = toon("muzzle", ("#c9b4d0", "#e9dbe2", "#fbf2ea", "#ffffff"))
    dark = toon("nose", ("#26264a", "#35355c", "#454570", "#5c5c8c"))
    pink = toon("ear", ("#c86a5c", "#dd8270", "#e8907c", "#f0a590"))
    green = toon("jacket", ("#0e5a55", "#16776a", "#22957c", "#53bb97"))
    ivory = toon("ivory", ("#b7b2dc", "#dcd9ee", "#f7f3f2", "#ffffff"))
    tee = toon("tee", ("#b4b4e6", "#dfe1f8", "#fbfbff", "#ffffff"))
    hollow = toon("inside", ("#0a413f", "#0d4c49", "#0f5650", "#12605a"))
    sand = toon("pants", ("#a98d9b", "#cfb6a8", "#e8d3b6", "#fbeccf"))
    red = toon("red", ("#a93a4a", "#d2504f", "#ee6a5c", "#ff9583"))

    c = stand("dog", col)
    c.own = [("tail",)]
    c.meet = {("jacket", "hand"), ("jacket", "pants"), ("pants", "tail"), ("pants", "shoe"), ("head", "ear"), ("cap", "bill"), ("cap", "button")}
    face = Face(c)
    muzzle = ((0, -1.17, 0.42), (0.17, -1.09, 0.405), (0.24, -0.98, 0.20))
    head = skull(
        face, fur, fur, dark, muzzle=cream, jowl=cream, jaw=cream, neck=fur,
        nose1=(0, -1.14, 0.545), nose2=muzzle[0], t1=(0.135, -1.09, 0.54), t2=muzzle[1], t3=muzzle[2], lip=(0, plane_y(*muzzle, 0, 0.18), 0.18),
        chin=(0, -0.66, 0.06), m1=(0.18, 0.75), m2=(0.36, 0.42), m3=(0.32, -0.60, 0.15), n1=(0.25, -0.17, 0.05), n2=(0.25, 0.17, 0.10), n3=(0.15, -0.09, -0.26), n4=(0.15, 0.10, -0.26), nape=(0, 0.29, 0.16), nape2=(0, 0.14, -0.26), gorge=(0, -0.29, 0.02), throat=(0, -0.15, -0.26),
        jw=(0.62, 0.30), tip1=(0.92, -0.02, 0.44), dip1=(0.80, -0.22, 0.28), tip2=(0.72, 0.02, 0.12), dip2=(0.48, -0.28, 0.07), low=(0.62, 0.24, 0.20), sa=(0.88, 0.20, 0.62),
        A=(0.42, -0.30, 1.50), B=(0.83, 1.06), C=(0.46, 0.24, 1.46), D=(0.87, 0.22, 1.08), fo=(0.46, 1.22), b1=(0.46, 0.48, 1.32), b2=(0.64, 0.54, 0.92),
    )
    put(c, "head", head.shape(), "head")
    # A pale stripe between the eyes, folded with the face.
    for s in (1, -1):
        face.draw([(0, 0.76), (0.13, 0.75), (0.085, 1.0), (0, 1.12)], cream, 0.004, "smile", s)
    ball = [(0.245, 0.68), (0.235, 0.82), (0.30, 0.95), (0.43, 1.005), (0.57, 0.97), (0.65, 0.85), (0.63, 0.71), (0.53, 0.62), (0.36, 0.605)]
    face.eyes(
        ball, ("#5e3014", "#a3602a", "#d8954a"), (((0.66, 0.89), (0.20, 0.86)), ((0.66, 0.73), (0.20, 0.71))),
        [(0.40, 0.93), (0.50, 0.93), (0.555, 0.84), (0.54, 0.73), (0.47, 0.67), (0.385, 0.68), (0.335, 0.76), (0.34, 0.87)], [(0.365, 0.81, 0.075, 0.085), (0.475, 0.70, 0.04, 0.045)],
        [(0.175, 0.80), (0.215, 0.94), (0.30, 1.03), (0.43, 1.075), (0.59, 1.04), (0.74, 0.96), (0.695, 0.85), (0.645, 0.86), (0.565, 0.965), (0.43, 1.0), (0.305, 0.945), (0.24, 0.81)],
        [(0.36, 0.615), (0.54, 0.63), (0.54, 0.61), (0.36, 0.59)],
    )
    for s in (1, -1):
        face.draw([(0.30, 1.12), (0.44, 1.185), (0.60, 1.16), (0.59, 1.115), (0.44, 1.13), (0.315, 1.075)], brown, 0.010, "smile", s)
    face.mouth(muzzle, [(-0.012, 0.335), (0.07, 0.275), (0.16, 0.285), (0.215, 0.34)], 0.030, "#4a3550")
    # ---- ears: they fold over the side and hang
    ear = flap([((0.70, 0.06, 1.08), 0.14, 0.05), ((0.95, 0.03, 1.13), 0.20, 0.06), ((1.09, 0.0, 0.97), 0.25, 0.06), ((1.14, -0.02, 0.66), 0.28, 0.055), ((1.13, -0.03, 0.36), 0.21, 0.05), ((1.10, -0.03, 0.20), 0.07, 0.03)], (0.62, 0.78, 0), brown, pink, 2, 5)
    pair(c, "head", ear, "ear")

    # ---- cap, the wrong way round: a shell, so nothing of the head is inside its cloth
    out_ = dict(
        r0=(0, -0.80, 1.30), r1=(0.50, -0.47, 1.31), r2=(0.90, -0.12, 1.27), r3=(0.93, 0.28, 1.21), r4=(0.67, 0.64, 1.10), r5=(0, 0.78, 1.07),
        m0=(0, -0.68, 1.62), m1=(0.44, 0, 1.63), m2=(0.76, -0.06, 1.62), m3=(0.78, 0.26, 1.57), m4=(0.55, 0.54, 1.50), m5=(0, 0.68, 1.50),
        t0=(0, -0.28, 1.86), t1=(0.26, -0.14, 1.86), t3=(0.27, 0.26, 1.83), t5=(0, 0.38, 1.82),
    )
    out_["m1"] = (0.44, plane_y(out_["r0"], out_["r1"], out_["m0"], 0.44, 1.63), 1.63)
    shell = Half(**out_, **{"i" + k: (x * 0.945, y * 0.945, z - (0.0 if k[0] == "r" else 0.05)) for k, (x, y, z) in out_.items()})
    for way in ("", "i"):
        f = lambda names, mat=green: shell.face(mat if not way else hollow, " ".join(way + n for n in names.split()))
        for i in range(5):
            f(f"r{i} r{i + 1} m{i + 1} m{i}")
        f("m0 m1 t1 t0")
        f("m1 m2 t1")
        f("m2 m3 t3 t1")
        f("m3 m4 t3")
        f("m4 m5 t5 t3")
        f("t0 t1 t3 t5")
    for i in range(5):
        shell.face(green, f"r{i} ir{i} ir{i + 1} r{i + 1}")
    put(c, "head", shell.shape(), "cap")
    # The opening at the back of a cap, here on the forehead, with its strap.
    a, b, d = (Vector(out_[k]) for k in ("r0", "r1", "m0"))
    n = (b - a).cross(d - a).normalized()
    n = n if n.y < 0 else -n
    for s in (1, -1):
        q = [Vector((x, plane_y(a, b, d, x, z), z)) + n * 0.006 for x, z in ((0, 1.385), (0.27, 1.385), (0.255, 1.47), (0.17, 1.55), (0, 1.585))]
        face.lay([Vector((s * v.x, v.y, v.z)) for v in q], fur, "cap")
        q = [Vector((x, plane_y(a, b, d, x, z), z)) + n * 0.012 for x, z in ((0, 1.385), (0.27, 1.385), (0.268, 1.415), (0, 1.415))]
        face.lay([Vector((s * v.x, v.y, v.z)) for v in q], hollow, "cap")
    bill = Half(a0=(0, 0.72, 1.16), a1=(0.50, 0.66, 1.17), e0=(0, 1.40, 0.98), e1=(0.34, 1.31, 1.0), e2=(0.54, 1.00, 1.08),
                b0=(0, 0.72, 1.10), b1=(0.50, 0.66, 1.11), d0=(0, 1.39, 0.93), d1=(0.33, 1.30, 0.95), d2=(0.53, 0.99, 1.03))
    bill.face(ivory, "a0 a1 e2 e1 e0").face(green, "b0 d0 d1 d2 b1").face(ivory, "e0 e1 d1 d0").face(ivory, "e1 e2 d2 d1").face(ivory, "e2 a1 b1 d2").face(green, "a0 b0 b1 a1")
    put(c, "head", bill.shape(), "bill")
    button = Shape().loft([[Vector((r * math.cos(math.tau * i / 6), 0.05 + r * math.sin(math.tau * i / 6), z)) for i in range(6)] for r, z in ((0.075, 1.81), (0.07, 1.885), (0.03, 1.905))], ivory)
    put(c, "head", button, "button")

    # ---- varsity jacket, open on the tee
    top = Top(hem=2.44, front=(0.34, 0.74, 0.34))
    put(c, "chest", top.shape(green, hollow, sleeve=ivory, cuff=green, rib=ivory, under=tee, gap=(0.20, 0.36), lining=hollow), "jacket")
    F = top.on
    # A star sewn on the chest.
    star = []
    for i in range(10):
        r = 0.125 if i % 2 == 0 else 0.058
        star.append((0.53 + r * math.sin(math.tau * i / 10), 3.24 + r * 1.05 * math.cos(math.tau * i / 10)))
    sh = Shape().add([Vector(F(0.53, 3.24, 0.012))] + [Vector(F(x, z, 0.012)) for x, z in star], [[0, i + 1, (i + 1) % 10 + 1] for i in range(10)], red)
    for v in sh.v:
        v.z -= BASE["chest"]
    o = sh.build("dog face patch", c.joints["chest"], col)
    o.visible_shadow = False
    pair(c, "chest", hand(fur, 0.0, -0.16, sleeve=True), "hand")
    put(c, "hips", pants(sand, hip=0.90, wide=0.96), "pants")
    shoes(c, ivory, ivory, toe=ivory, side=red)
    tail(c, [((0, 0.34, 2.00), 0.09), ((0.06, 0.78, 1.98), 0.14), ((0.10, 1.12, 2.16), 0.17), ((0.10, 1.22, 2.52), 0.17), ((0.02, 1.10, 2.84), 0.14), ((-0.06, 0.94, 2.98), 0.02)], fur, cream, 1)
    return c
