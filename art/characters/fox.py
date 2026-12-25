"""The fox: white tee, teal bandana, sling bag, wide pants, a ring in one ear."""

import math

from wear import *  # noqa: F403

RING = dict(up=0.10, droop=42, open=34, out=-0.075, radius=0.215, back=0.035)
STRAP = dict(mid=3.46, slope=0.85, half=0.07, gap=0.012, thick=0.045, bag=0.33)


def build(col):
    fur = toon("fur", ("#d06a66", "#f0905c", "#fba868", "#ffc994"))
    white = toon("white fur", ("#b0b0ea", "#dcdcf6", "#e9e9fb", "#ffffff"))
    dark = toon("dark fur", ("#26264a", "#35355c", "#454570", "#5c5c8c"))
    pink = toon("ear", ("#f7708c", "#ff7f98", "#ff7f98", "#ff93a6"))
    tee = toon("tee", ("#b4b4e6", "#dfe1f8", "#fbfbff", "#ffffff"))
    hollow = toon("inside", ("#8a8ac8", "#8a8ac8", "#9c9cd6", "#a8a8de"))
    pants_ = toon("pants", ("#2a2c4c", "#363859", "#43456b", "#575a8a"))
    teal = toon("bandana", ("#0f7f95", "#14a3ac", "#22c8c6", "#7cefe2"))
    shoe = toon("shoe", ("#b0b0ea", "#dcdcf6", "#eeeefc", "#ffffff"))
    gold = toon("gold", ("#a06a14", "#e0a830", "#ffd95e", "#ffe78f"))

    c = stand("fox", col)
    c.own = [("tail",), ("arm L", "hand L"), ("arm R", "hand R")]
    c.meet = {("arm", "tee"), ("arm", "hand"), ("pants", "tee"), ("pants", "tail"), ("bandana", "tee"), ("bandana", "head"), ("ring", "head"), ("bag", "strap"), ("bag", "zipper"), ("pants", "shoe")}
    add = lambda joint, shape, name: put(c, joint, shape, name)
    face = Face(c)
    on_face, draw = face.at, face.draw
    add("head", skull(face, fur, white, dark, ear=(0.94, -0.02, 2.26), rim=(0.93, 1.50), tip=dark, pink=pink).shape(), "head")

    # ---- what is drawn on the face
    LINE = "#28284a"
    for s in (1, -1):
        draw([(0.175, 0.655), (0.33, 0.915), (0.665, 1.03), (0.695, 0.88), (0.64, 0.735), (0.49, 0.605), (0.31, 0.60)], "#ffd447", 0.006, "open", s)
        draw([(0.47, 0.955), (0.665, 1.03), (0.695, 0.90), (0.50, 0.855)], "#d98410", 0.009, "open", s)
        draw([(0.50, 0.855), (0.695, 0.90), (0.655, 0.77), (0.49, 0.74)], "#f7b02a", 0.009, "open", s)
        draw([(0.325, 0.90), (0.50, 0.98), (0.515, 0.82), (0.465, 0.61), (0.355, 0.602), (0.315, 0.74)], "#0b0a16", 0.012, "open", s)
        hx = 0.355 if s == 1 else 0.425
        draw([(hx, 0.82), (hx + 0.008, 0.90), (hx + 0.072, 0.905), (hx + 0.064, 0.825)], "#ffffff", 0.015, "open", s)
        draw([(0.14, 0.655), (0.285, 0.945), (0.62, 1.085), (0.83, 1.13), (0.725, 1.045), (0.715, 1.00), (0.645, 0.985), (0.345, 0.875), (0.205, 0.625)], LINE, 0.018, "open", s)
        draw([(0.30, 0.61), (0.52, 0.625), (0.52, 0.605), (0.30, 0.585)], LINE, 0.018, "open", s)
        for a, b in (((0.50, 0.485), (0.76, 0.52)), ((0.50, 0.42), (0.71, 0.405))):
            draw([a, b, (b[0], b[1] - 0.022), (a[0], a[1] - 0.022)], LINE, 0.010, "smile", s)

    face.shut()
    face.mouth(((0, -1.17, 0.40), (0.165, -1.06, 0.375), (0.14, -0.99, 0.23)), [(-0.012, 0.338), (0.06, 0.300), (0.135, 0.355)])

    # A ring through the outer rim of one ear, up where the ear is thin: it goes in by the front,
    # comes out behind, and hangs outside.
    e0 = Vector(on_face(0.80, 0.98))
    T, D = Vector((0.94, -0.02, 2.26)), Vector((0.86, 0.20, 1.02))
    M = Vector((0.93, plane_y((0.32, -0.30, 1.55), e0, T, 0.93, 1.50), 1.50))
    rim = M.lerp(T, RING["up"])
    behind = D.lerp(T, (rim.z - D.z) / (T.z - D.z))
    root_, thick = (rim + behind) / 2, (rim - behind).normalized()
    up = (T - (M + D) / 2).normalized()
    out_ = thick.cross(up)
    out_ = (out_ if out_.x > 0 else -out_).normalized()
    a = math.radians(RING["droop"])
    hang = (out_ * math.cos(a) - up * math.sin(a)).normalized()
    lift = (up * math.cos(a) + out_ * math.sin(a)).normalized()
    a = math.radians(RING["open"])
    side_ = (thick * math.cos(a) + lift * math.sin(a)).normalized()
    axis = hang.cross(side_).normalized()
    center = root_ + hang * RING["out"] - thick * RING["back"]
    print("CHECK ear", round((rim - behind).length, 3), "thick at the ring")
    hoop, n, R, h = Shape(), 10, RING["radius"], 0.022
    for r, k in ((R + h, -h), (R + h, h), (R - h, h), (R - h, -h)):
        hoop.v += [center + (hang * math.cos(math.tau * (i + 0.5) / n) + side_ * math.sin(math.tau * (i + 0.5) / n)) * r + axis * k for i in range(n)]
    for r in range(4):
        for i in range(n):
            hoop.f.append([r * n + i, r * n + (i + 1) % n, ((r + 1) % 4) * n + (i + 1) % n, ((r + 1) % 4) * n + i])
            hoop.m.append(gold)
    add("head", hoop, "ring").visible_shadow = False
    # The hole on each side of the ear, where the ring crosses it.
    spot_ = lambda t: center + (hang * math.cos(t) + side_ * math.sin(t)) * R
    for (a_, b_, c_), way, color in ((((0.32, -0.30, 1.55), e0, T), 1, "#b03a5c"), (((0.40, 0.22, 1.48), D, T), -1, "#8f3f45")):
        a_, b_, c_ = Vector(a_), Vector(b_), Vector(c_)
        w = (b_ - a_).cross(c_ - a_).normalized()
        w = w if w.y * way < 0 else -w
        depth = lambda t: (spot_(t) - a_).dot(w)
        # From the outermost point of the ring, back to where it meets this side of the ear.
        steps = [way * math.radians(k) for k in range(0, 181)]
        outside = [k for k, t in enumerate(steps) if depth(t) > 0]
        t = steps[max(outside)]
        at_ = spot_(t) - w * depth(t)
        run = spot_(t) - spot_(t - way * 0.05)
        run = (run - w * run.dot(w)).normalized()
        cut = w.cross(run)
        ring_pts = [at_ + w * 0.004 + run * math.cos(math.tau * k / 8) * 0.056 + cut * math.sin(math.tau * k / 8) * 0.038 for k in range(8)]
        hole = Shape().add(ring_pts, [list(range(8))], flat(color)).build("fox face hole", c.joints["head"], col)
        hole.visible_shadow = False

    # ---- oversized tee: one plane per side in front, sleeves cut wide
    t = Half(
        neck1=(0, -0.30, 4.06), neck2=(0, 0.32, 4.14), s1=(0.38, -0.06, 4.13), in1=(0, -0.12, 3.80), in2=(0, 0.14, 3.82), in3=(0.22, 0.0, 3.82),
        hem1=(0, -0.78, 2.24), hem2=(0.82, -0.36, 2.24), hem3=(0.94, -0.02, 2.24), hem4=(0.80, 0.52, 2.24), hem5=(0, 0.62, 2.24),
        up1=(0, -0.60, 2.40), up2=(0.66, -0.26, 2.40), up3=(0.78, 0.0, 2.40), up4=(0.64, 0.40, 2.40), up5=(0, 0.48, 2.40),
        pit1=(0.66, -0.17, 3.34), pit2=(0.70, 0.02, 3.26), pit3=(0.66, 0.30, 3.34),
        top=(1.04, 0.02, 3.58), fr=(0.92, -0.32, 3.42), bot=(0.80, 0.02, 3.28), bk=(0.92, 0.34, 3.42),
        itop=(0.93, 0.02, 3.56), ifr=(0.84, -0.20, 3.45), ibot=(0.76, 0.02, 3.36), ibk=(0.84, 0.22, 3.45),
    )
    f = t.face
    f(tee, "neck1 s1 pit1 hem2 hem1")
    f(tee, "pit1 pit2 hem3 hem2")
    f(tee, "pit2 pit3 hem4 hem3")
    f(tee, "neck2 hem5 hem4 pit3 s1")
    f(tee, "s1 top fr pit1")
    f(tee, "pit1 fr bot pit2")
    f(tee, "pit2 bot bk pit3")
    f(tee, "s1 pit3 bk top")
    for a, b in (("top", "fr"), ("fr", "bot"), ("bot", "bk"), ("bk", "top")):
        f(hollow, f"{a} i{a} i{b} {b}")
    f(hollow, "itop ibk ibot ifr")
    for i in range(1, 5):
        f(hollow, f"hem{i} hem{i + 1} up{i + 1} up{i}")
    f(hollow, "up1 up2 up3 up4 up5")
    f(tee, "neck1 in1 in3 s1")
    f(tee, "s1 in3 in2 neck2")
    f(tee, "in1 in2 in3")
    add("chest", t.shape(), "tee")

    # ---- bandana: a rolled band and one folded point on the chest
    b = Half(
        a=(0, -0.42, 4.10), b=(0.42, -0.10, 4.19), d=(0.36, 0.30, 4.21), e=(0, 0.42, 4.21),
        a1=(0, -0.31, 4.13), b1=(0.31, -0.08, 4.19), d1=(0.27, 0.22, 4.21), e1=(0, 0.31, 4.21),
        a2=(0, -0.52, 4.00), b2=(0.50, -0.12, 4.10), d2=(0.42, 0.34, 4.13), e2=(0, 0.48, 4.13),
        point=(0, -0.60, 3.59), side=(0.34, -0.36, 3.92), u=(0, -0.20, 4.04), v=(0.26, -0.02, 4.04), w=(0, 0.26, 4.06), back=(0, -0.50, 3.63), sb=(0.30, -0.28, 3.92),
    )
    f = b.face
    f(teal, "a b b1 a1")
    f(teal, "b d d1 b1")
    f(teal, "d e e1 d1")
    f(teal, "a a2 b2 b")
    f(teal, "b b2 d2 d")
    f(teal, "d d2 e2 e")
    f(teal, "a2 point side b2")
    f(teal, "point back sb side")
    f(teal, "side sb v b2")
    f(teal, "back u v sb")
    f(teal, "b2 v w e2 d2")
    f(teal, "u a1 b1 v")
    f(teal, "v b1 d1 e1 w")
    add("chest", b.shape(), "bandana")

    night = toon("bag", ("#1b1c36", "#272946", "#33355a", "#4a4d7a"))
    body = bpy.data.objects["fox tee"]
    c.surface(body)
    mid, slope, half, gap = STRAP["mid"] - 2.6, STRAP["slope"], STRAP["half"], STRAP["gap"]
    o_, across = Vector((0, 0, mid)), Vector((slope, 0, 1)).normalized()
    along, deep = Vector((1, 0, -slope)).normalized(), Vector((0, 1, 0))
    line = taut(body.data, o_, along, deep, across, half)
    strap = Shape()
    wide = gap + STRAP["thick"]
    spot2 = lambda q, d: o_ + along * q[0] + deep * q[1] + across * d
    for edge, by in ((1, wide), (2, wide), (2, gap), (1, gap)):
        strap.v += [spot2(q, half if edge == 2 else -half) for q in grown(line, edge, by)]
    n = len(line)
    for r in range(4):
        for i in range(n):
            strap.f.append([r * n + i, r * n + (i + 1) % n, ((r + 1) % 4) * n + (i + 1) % n, ((r + 1) % 4) * n + i])
            strap.m.append(night)
    put(c, "chest", strap, "strap", local=True)

    # The bag lies on the tee, in line with the strap: u along it, v across it, w away from the body.
    way = Vector((0, -1, 0))
    skin = lambda p, w: c.skin.ray_cast(p + w * 3, -w)
    spot = skin(Vector((STRAP["bag"], 0, mid - slope * STRAP["bag"])), way)[0]
    w_ = Vector()
    for x in (-0.25, 0, 0.25):
        for z in (-0.15, 0, 0.15):
            nn = skin(spot + along * x + across * z, way)[1]
            w_ += nn if nn.y < 0 else -nn
    w_.normalize()
    u = (along - w_ * along.dot(w_)).normalized()
    v_ = w_.cross(u)
    v_ = v_ if v_.z > 0 else -v_
    at = lambda x, y, z: spot + u * x + v_ * y + w_ * z
    low = [(-0.31, -0.13), (-0.23, -0.20), (0.23, -0.20), (0.31, -0.13), (0.31, 0.13), (0.23, 0.20), (-0.23, 0.20), (-0.31, 0.13)]
    # Its flat back rests on the highest point of the cloth under it.
    high = max((skin(at(x * k, y * k, 0), w_)[0] - spot).dot(w_) for x, y in low for k in (0, 0.25, 0.5, 0.75, 1.0))
    base = high + gap
    ring_ = lambda k, z: [at(x * k, y * k, base + z) for x, y in low]
    bag = Shape().loft([ring_(1.0, 0), ring_(1.0, 0.13), ring_(0.84, 0.20)], night)
    put(c, "chest", bag, "bag", local=True)
    zipper = Shape().loft([[at(x, y, base + z) for x, y in ((-0.21, 0.04), (0.21, 0.04), (0.21, 0.095), (-0.21, 0.095))] for z in (0.19, 0.215)], teal)
    put(c, "chest", zipper, "zipper", local=True)

    # ---- arms: thin, straight, a mitten at the end
    pair(c, "chest", limb([((0.78, 0.03, 3.44), 0.115), ((0.92, 0.04, 3.14), 0.145), ((1.17, -0.03, 2.70), 0.13)], fur), "arm")
    pair(c, "chest", hand(dark), "hand")
    put(c, "hips", pants(pants_), "pants")
    shoes(c, shoe, teal)

    # ---- tail
    tail(c, [((0, 0.34, 2.20), 0.10), ((0.24, 0.72, 1.92), 0.21), ((0.70, 1.06, 1.80), 0.33), ((1.20, 1.16, 2.04), 0.36), ((1.50, 1.10, 2.52), 0.26), ((1.56, 1.00, 3.06), 0.015)], fur, white, 2)
    return c
