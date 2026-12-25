"""The four moves, the same for all with a character of their own: idle, walk, work, wave.

A move gives the pose at t, from 0 to 1; every move loops. 25 frames per second."""

import math

from mathutils import Matrix, Quaternion, Vector

from kit import Shape, flat, toon
from rig import SIDES, Pose, clamp, euler, smooth

TAU = math.tau

# How each one moves. sway: weight from one leg to the other. nod: head on the beat of its music.
# hop: heels leaving the floor. stride, bounce: the walk. wag: (turns per idle loop, degrees).
HOW = {
    "fox": dict(sway=0.035, stride=0.50, bounce=0.035, wag=(1, 3.0), tilt=4, blink=0.60, accent="#22c8c6"),
    "cat": dict(sway=0.020, nod=5.0, stride=0.42, bounce=0.025, wag=(1, 4.0), tilt=2, blink=0.34, accent="#ff7674"),
    "bunny": dict(sway=0.012, hop=0.07, stride=0.42, bounce=0.060, wag=(0, 0), tilt=3, blink=0.45, accent="#ff82b0"),
    "dog": dict(sway=0.030, stride=0.52, bounce=0.045, wag=(5, 7.0), tilt=6, blink=0.70, accent="#22957c"),
    "hedgehog": dict(sway=0.018, tap=10, stride=0.42, bounce=0.030, wag=(0, 0), tilt=2, blink=0.52, accent="#c6f24a"),
}


def bump(t, at, wide):
    """0, up to 1 at `at`, back to 0; loops."""
    d = abs((t - at + 0.5) % 1.0 - 0.5)
    return smooth(1 - d / wide)


def between(t, *keys):
    """Goes from one key to the next, easing in and out. Keys: (time, value)."""
    for (t0, a), (t1, b) in zip(keys, keys[1:]):
        if t <= t1:
            k = smooth((t - t0) / (t1 - t0))
            return a + (b - a) * k
    return keys[-1][1]


# ---------------------------------------------------------------- what follows with a delay


def ears(p, t, turns, back=0.0, out=0.0, twitch=None):
    """`turns` swings per loop; the end of a long ear is late on its base."""
    rig = p.rig
    late = lambda i: math.sin(TAU * (turns * t - 0.10 - 0.09 * i))
    if rig.ear:
        for s, k in SIDES:
            flick = 9 * twitch(t) if twitch and k == "L" else 0
            p.turn("ear" + k, x=back * 0.5 * late(0), y=s * (out * 0.4 * late(0) + flick))
    elif rig.name == "bunny":
        p.chain("ear L", [(back * 0.8 * late(i), out * 0.3 * late(i) + (2.5 * twitch(t) if twitch else 0), 0) for i in range(4)])
        p.chain("ear R", [((0.35 if i < 2 else 0.7) * back * late(i), 0, 0) for i in range(6)])
    elif rig.name == "dog":
        for s, k in SIDES:
            flap = lambda i: max(0.0, 0.5 + 0.5 * late(i))
            p.chain("ear " + k, [(0, 0, 0)] + [(back * 0.4 * late(i), -s * (out * flap(i) + (3 * twitch(t) if twitch else 0)), 0) for i in range(1, 5)])


def tail(p, t, turns, wide, lift=0.0):
    rig = p.rig
    n = len(rig.chains.get("tail", ()))
    late = lambda i: math.sin(TAU * (turns * t - 0.08 * i))
    if rig.name == "dog":
        # Held up: it wags from side to side.
        p.chain("tail", [(0, wide * (0.5 + 0.18 * i) * late(i), 0) for i in range(n)])
    else:
        p.chain("tail", [(0.5 * wide * late(i), lift, wide * (0.6 + 0.14 * i) * late(i)) for i in range(n)])


def hang(p, k, forward=0.0, out=0.0, bent=0.08):
    """An arm along the body, turned `forward` degrees, with the elbow a little bent."""
    rig, s = p.rig, 1 if k == "L" else -1
    a, w = rig.at["arm" + k], rig.at["hand" + k]
    way = euler(-forward, -s * out, 0) @ (w - a)
    p.arm(k, a + p.moved.get("arm" + k, Vector()) + way * (1 - bent))


# ---------------------------------------------------------------- the moves


def idle(rig, t):
    how, p = HOW[rig.name], Pose(rig)
    breath, side = math.sin(TAU * t), math.sin(TAU * t + 0.6)
    beat = 0.5 - 0.5 * math.cos(TAU * 4 * t)
    hop = how.get("hop", 0) * max(0.0, math.sin(TAU * 2 * t)) ** 1.5
    p.move("hips", x=how["sway"] * side, z=-0.045 + 0.010 * breath + hop - 0.012 * beat * bool(how.get("nod")))
    p.turn("hips", y=-0.8 * side * how["sway"] / 0.03)
    p.move("chest", z=0.012 * breath)
    p.turn("chest", x=-1.0 * breath, y=1.4 * side * how["sway"] / 0.03, z=1.2 * side)
    p.turn("head", x=0.8 * breath + how.get("nod", 0) * beat, y=how["tilt"] * 0.5 * math.sin(TAU * t - 0.4), z=how["tilt"] * 0.8 * math.sin(TAU * t - 0.9))
    for s, k in SIDES:
        p.move("arm" + k, z=0.014 * breath)
        hang(p, k, forward=5 + 2 * math.sin(TAU * t - 0.7) - 30 * hop, out=1.5 + 1.0 * breath + 60 * hop, bent=0.06)
        # A hop on the toes; a foot that keeps time.
        pitch = 260 * hop
        if how.get("tap") and k == "L":
            pitch = -how["tap"] * (max(0.0, math.sin(TAU * 4 * t)) if t < 0.5 else 0.0)
        p.foot(k, pitch=pitch)
    ears(p, t, 2 if hop or how.get("hop") else 1, back=5 if how.get("hop") else 2, out=2, twitch=lambda t: bump(t, 0.22, 0.035) + bump(t, 0.30, 0.035))
    tail(p, t, *how["wag"])
    d = abs(t - how["blink"])
    p.eyes = "closed" if d < 0.030 else "open"
    return p


def height(rig, t, stride, stance):
    """The hips as high as the legs on the floor allow, evened out."""
    hip, ankle = rig.at["thighL"], rig.at["footL"]
    long = (rig.at["shinL"] - hip).length + (ankle - rig.at["shinL"]).length
    aside = (ankle.x - hip.x) ** 2

    def top(t):
        most = 0.0
        for side in (0, 0.5):
            u = (t + side) % 1.0
            if u < stance:
                y = stride * (2 * u / stance - 1)
                most = min(most, math.sqrt((long * 0.985) ** 2 - y * y - aside) + ankle.z - hip.z)
        return most

    return sum(top(t + d / 100) for d in range(-6, 7)) / 13 - 0.030


def walk(rig, t):
    how, p = HOW[rig.name], Pose(rig)
    a, stride, stance = TAU * t, how["stride"], 0.58
    p.move("hips", x=0.035 * math.sin(a), z=height(rig, t, stride, stance) + how["bounce"] * (1 - math.cos(2 * a - 0.5)) * 0.5)
    p.turn("hips", x=2, y=-1.2 * math.sin(a), z=-5 * math.cos(a))
    p.turn("chest", x=2, y=1.0 * math.sin(a), z=9 * math.cos(a))
    p.turn("head", x=-2 + 1.5 * math.cos(2 * a - 0.8), y=-1.0 * math.sin(a), z=-4 * math.cos(a))
    for s, k in SIDES:
        u = (t + (0 if k == "L" else 0.5)) % 1.0
        if u < stance:
            v = u / stance
            y, lift = stride * (2 * v - 1), 0.0
            pitch = -13 * (1 - smooth(v / 0.18)) + 21 * smooth((v - 0.62) / 0.38)
        else:
            v = (u - stance) / (1 - stance)
            y, lift = stride * (1 - 2 * smooth(v)), 0.08 * math.sin(math.pi * v) ** 1.2
            pitch = 21 * (1 - smooth(v / 0.55)) - 13 * smooth((v - 0.45) / 0.55)
        p.foot(k, y=y, lift=lift, pitch=pitch)
        # The arm goes with the other leg.
        swing = -math.cos(TAU * u)
        p.move("arm" + k, z=0.01 * math.cos(2 * a))
        hang(p, k, forward=6 + 22 * swing, out=3, bent=0.10 + 0.05 * swing)
    ears(p, t, 2, back=8, out=5)
    if rig.name == "dog":
        tail(p, t, 2, 7)
    else:
        tail(p, t, 1, 3.5, 0)
    return p


# Frame of each tap out of 48, one list per hand: a burst, a breath, a burst.
TAPS = {"L": (2, 9, 15, 22, 34, 40), "R": (5, 12, 18, 25, 31, 37, 44)}


def work(rig, t):
    how, p = HOW[rig.name], Pose(rig)
    a, near = TAU * t, DESK[rig.name]
    p.shows.add("desk")
    p.move("hips", x=0.012 * math.sin(a), y=0.04, z=-0.05 + 0.006 * math.sin(2 * a))
    p.turn("chest", x=near.get("lean", 4) + 0.6 * math.sin(a), z=1.2 * math.sin(a))
    beat = 0.5 - 0.5 * math.cos(TAU * 4 * t)
    read = bump(t, 0.58, 0.10)
    p.turn("head", x=(5 if how.get("nod") else 11) + 0.5 * how.get("nod", 0) * beat - 3 * read, y=2.0 * math.sin(a + 0.5), z=5 * math.sin(a))
    for s, k in SIDES:
        p.foot(k)
        tap = max(bump(t, f / 48, 0.055) for f in TAPS[k])
        up = 0.085 * (1 - tap)
        p.move("arm" + k, x=0.06 * s, y=-0.04)
        x = s * (near["x"] + 0.03 * math.sin(2 * a + s))
        turn = euler(-84 + 10 * (1 - tap), -58 * s, -22 * s)
        # When a key is down, the lowest point of the hand is just on it.
        down = euler(-84, -58 * s, -22 * s)
        wrist = rig.at["hand" + k]
        z = KEYS + 0.012 - min((down @ (v.co - wrist)).z for v in rig.by["hand " + k].data.vertices)
        p.arm(k, (x, near["y"], z + up), pole=(1.6, 0.6, -0.6), world=True)
        p.aim(k, turn)
    ears(p, t, 1, back=2, out=1.5, twitch=lambda t: bump(t, 0.56, 0.04))
    turns, wide = how["wag"]
    tail(p, t, min(turns, 4), wide * 0.8)
    p.eyes = "closed" if abs(t - 0.79) < 0.035 else "open"
    return p


def wave(rig, t):
    how, p = HOW[rig.name], Pose(rig)
    k, s = "R", -1
    up = between(t, (0, 0.0), (0.22, 1.0), (0.72, 1.0), (0.95, 0.0), (1, 0.0))
    rock = math.sin(TAU * 3 * (t - 0.22) / 0.50) * clamp((t - 0.20) / 0.06) * clamp((0.74 - t) / 0.06)
    a = TAU * t
    p.move("hips", x=0.035 * up, z=-0.045 + 0.012 * math.sin(2 * a) * up)
    p.turn("hips", y=1.0 * up)
    p.turn("chest", x=-1.5 * up, y=2.5 * up, z=-3 * up)
    p.turn("head", x=-2 * up, y=-5 * up + 1.5 * rock, z=-2 * up)
    for k2 in "LR":
        p.foot(k2)
    p.move("armL", z=0.01 * math.sin(a))
    hang(p, "L", forward=5 - 6 * up, out=2 + 5 * up, bent=0.07)
    p.move("armR", x=s * 0.05 * up, z=0.09 * up)
    a0, w0 = rig.at["armR"], rig.at["handR"]
    low = a0 + euler(-5, 2, 0) @ (w0 - a0) * 0.93
    long = sum((rig.at[y + "R"] - rig.at[x + "R"]).length for x, y in (("arm", "fore"), ("fore", "hand")))
    high = a0 + p.moved["armR"] + Vector((s * 0.64, -0.27, 0.62)).normalized() * long * 0.90
    # The hand goes up around the shoulder, not through it.
    round_ = Vector((s * 0.30, -0.10, 0)) * math.sin(math.pi * up)
    wrist = low.lerp(high, up) + round_ + Vector((0.15 * rock, 0, -0.05 * abs(rock)))
    pole = Vector((0.5, 1.0, -0.2)).lerp(Vector((0.5, 0.25, -1.0)), up)
    p.arm("R", wrist, pole=tuple(pole), hand=(0, 15 * rock - 5 * up, 0))
    ears(p, t, 3, back=2, out=2 * up + 0.5)
    turns, wide = how["wag"]
    tail(p, t, max(turns, 1) if wide else 0, wide * 1.2)
    p.eyes = "happy" if 0.12 < t < 0.84 else "open"
    return p


MOVES = {"idle": (60, idle), "walk": (24, walk), "work": (48, work), "wave": (60, wave)}

# Where the wrists are, and how high the keys.
DESK = {n: dict(x=0.70, y=-0.80) for n in HOW}
DESK["fox"].update(x=0.80, y=-0.72, lean=7)
DESK["bunny"].update(x=0.76, y=-0.78)
KEYS = 2.771


# ---------------------------------------------------------------- the desk


def desk(rig):
    """A narrow desk and a laptop, on a bone of their own: hidden unless the pose asks for them."""
    wood = toon("desk", ("#6a5f9e", "#a79ed0", "#c9c2ea", "#efeaff"))
    leg = toon("desk legs", ("#1b1c36", "#2b2d50", "#3b3e68", "#555986"))
    metal = toon("laptop", ("#7d82ad", "#a3a8cf", "#c3c8e6", "#e8ebfb"))
    keys = toon("keys", ("#1b1c36", "#272947", "#33355a", "#4a4d7a"))
    top = 2.70
    d = Shape().box((0, -1.24, top - 0.05), (2.10, 0.88, 0.10), wood)
    for x in (-0.92, 0.92):
        for y in (-0.90, -1.58):
            d.loft([[Vector((x + dx * w, y + dy * w, z)) for dx, dy in ((-1, -1), (1, -1), (1, 1), (-1, 1))] for z, w in ((0, 0.045), (top - 0.11, 0.07))], leg)
    lap = Shape().box((0, -1.16, top + 0.035), (1.30, 0.66, 0.05), metal)
    pad = Shape().box((0, -1.20, top + 0.066), (1.16, 0.36, 0.010), keys)
    tilt = Quaternion((1, 0, 0), math.radians(16))
    hinge = Vector((0, -1.49, top + 0.05))
    at = lambda x, y, z: hinge + tilt @ Vector((x, y, z))
    lid = Shape().box(at(0, 0, 0.35), (1.30, 0.04, 0.68), metal, tilt)
    glass = Shape().box(at(0, 0.023, 0.355), (1.22, 0.006, 0.58), flat("#141530"), tilt)
    # What is on the screen, and a sticker on the back of it.
    lines = []
    for i, (x, w, color) in enumerate(((-0.38, 0.30, HOW[rig.name]["accent"]), (-0.30, 0.46, "#8f94c4"), (-0.30, 0.34, "#8f94c4"), (-0.22, 0.40, HOW[rig.name]["accent"]), (-0.30, 0.26, "#8f94c4"), (-0.38, 0.18, "#f4f4ff"))):
        lines.append(Shape().box(at(x + w / 2, 0.029, 0.57 - i * 0.082), (w, 0.004, 0.030), flat(color), tilt))
    spot = [at(0.10 * math.cos(TAU * i / 6), -0.024, 0.36 + 0.10 * math.sin(TAU * i / 6)) for i in range(6)]
    lines.append(Shape().add(spot, [list(range(6))[::-1]], flat(HOW[rig.name]["accent"])))
    for name, shapes in (("desk", [d]), ("laptop", [lap, lid]), ("face keys", [pad, glass]), ("face screen", lines)):
        for sh in shapes:
            o = sh.build(f"{rig.name} {name}", None, rig.c.col)
            o.visible_shadow = not name.startswith("face")
            rig.parts[o], rig.names[o] = "desk", name
            if not name.startswith("face"):
                # The base and the lid are two parts for the tests.
                rig.by[name + (" lid" if sh is lid else "")] = o
            rig.bind(o, lambda p: {"desk": 1.0})
