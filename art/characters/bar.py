"""The characters living behind the bar where the user types: head and shoulders over its edge.

The bar is a box lined up with the camera that hides what is behind it and is not drawn itself; the
paws rest on its top edge, in front of it. A clip gives the pose at t, from 0 to 1. The ones that loop
start and end on the pose the others come back to, so they can follow each other in any order."""

import math

from mathutils import Matrix, Quaternion, Vector

from kit import Shape, flat, toon
from moves import HOW, bump, between, ears, tail
from rig import SIDES, Pose, clamp, euler, smooth

TAU = math.tau

# The bar, in the space of the camera: height of its top, its front and its back.
EDGE, FRONT, BACK = 3.25, -1.00, -0.98
# The picture, for a screen at two pixels per point.
WIDE, HIGH, UNIT = 400, 440, 84
LOW = 2.72


class Hand:
    """Where a wrist is and how the hand is turned, both in the space of the camera."""

    def __init__(self, at, turn, pole=(0.7, 0.6, -0.9)):
        self.at, self.turn, self.pole = Vector(at), turn, Vector(pole)

    def to(self, other, f, arc=(0, 0, 0)):
        if f <= 0 or f >= 1:
            return self if f <= 0 else other
        q = self.turn.to_quaternion().slerp(other.turn.to_quaternion(), f)
        return Hand(self.at.lerp(other.at, f) + Vector(arc) * math.sin(math.pi * f), q.to_matrix(), self.pole.lerp(other.pole, f))


def clear(rig, k, turn, y):
    """How high the wrist must be for the hand to touch the bar and not enter it."""
    wrist = rig.at["hand" + k]
    v = [w.co for w in rig.by["hand " + k].data.vertices]
    top = max(p.z for p in v)
    q = [turn @ (p - wrist) for p in v if p.z <= top - 0.10]
    q = [(y + p.y, p.z) for p in q]
    low = 0.0
    for at in (FRONT, (FRONT + BACK) / 2, BACK):
        for a in q:
            for b in q:
                if a[0] <= at <= b[0] and b[0] - a[0] > 1e-6:
                    low = min(low, a[1] + (b[1] - a[1]) * (at - a[0]) / (b[0] - a[0]))
    return 0.012 - low


def edge(rig, k, x=0.86, lift=0.0, pitch=-54, toe=14, y=-0.92):
    """A paw on the edge of the bar, its fingers over it."""
    s = 1 if k == "L" else -1
    turn = euler(0, 0, -toe * s) @ euler(pitch) @ euler(0, 0, -80 * s)
    return Hand((s * x, y, EDGE + clear(rig, k, turn, y) + lift), turn)


def placed(b, at, turn, pole):
    """A hand given in the space of the body."""
    own = euler(0, 0, b.yaw)
    return Hand(own @ Vector(at) + Vector((b.x, b.y, b.z)), own @ turn, own @ Vector(pole))


def under(b, k):
    """In front of the body, hidden behind the bar."""
    s = 1 if k == "L" else -1
    h = placed(b, (s * 1.14, NEARER.get(b.rig.name, 0.0) - 0.38, 2.72), euler(-22) @ euler(0, 0, -80 * s), (0.6 * s, 0.8, -0.8))
    h.pole.x *= s
    return h


def catch(b, k, f):
    """From behind the bar to its edge: the hand goes up first, then over."""
    a, c = under(b, k), edge(b.rig, k)
    if f <= 0 or f >= 1:
        return a if f <= 0 else c
    late = smooth((f - 0.52) / 0.48)
    h = a.to(c, late)
    h.at.x = a.at.x + (c.at.x - a.at.x) * f + (0.56 if k == "L" else -0.56) * math.sin(math.pi * f)
    # The fingers up while the arm goes up.
    h.turn = euler(-54 * math.sin(math.pi * f)) @ h.turn
    h.at.z = (1 - f) ** 2 * a.at.z + 2 * f * (1 - f) * (EDGE + 1.40) + f * f * c.at.z
    return h


# How far from the bar it stands; the shoulders almost along the bar, the face a little more aside.
HOME, YAW, LOOK, LEAN = -0.02, -2.0, -21.0, 6.0
# How far down a chin goes before it meets the collar.
# A short sleeve folds on the chest when the arm is held too far: this one stands closer.
NEARER = {"fox": 0.09}
CHIN = {"cat": 0.65, "fox": 0.85, "hedgehog": 0.85}


class Bust:
    """What a clip decides at a given time; the rest follows."""

    def __init__(self, rig):
        self.rig = rig
        self.x, self.y, self.z = 0.0, HOME - NEARER.get(rig.name, 0.0), 0.0
        self.yaw = YAW
        self.lean, self.side, self.twist = LEAN, 0.0, 0.0
        self.nod = self.tilt = self.rise = 0.0
        self.look = LOOK
        self.shrug, self.ahead = 0.0, -0.07
        self.eyes = "open"
        self.lap = None
        self.hands = {k: edge(rig, k) for _, k in SIDES}

    def pose(self):
        rig, p = self.rig, Pose(self.rig)
        p.shows.add("bar")
        p.move("root", x=self.x, y=self.y, z=self.z)
        p.turn("root", z=self.yaw)
        p.move("hips")
        p.turn("chest", x=self.lean, y=self.side, z=self.twist)
        down = self.nod * (CHIN.get(rig.name, 1.0) if self.nod > 0 else 1.0)
        p.turn("head", x=down - self.lean * 0.6, y=self.tilt - self.side * 0.5, z=self.look)
        # The neck gets longer before a chin or a cheek meets the collar.
        p.move("head", z=self.rise)
        p.eyes = self.eyes
        if self.lap is not None:
            p.shows.add("lap")
            p.move("lap", z=self.lap - self.z)
        back = p.space("chest").to_3x3().inverted()
        for s, k in SIDES:
            h = self.hands[k]
            p.move("arm" + k, x=0.05 * s, y=self.ahead, z=self.shrug)
            pole = back @ Vector((h.pole.x * s, h.pole.y, h.pole.z))
            p.arm(k, h.at, pole=(pole.x * s, pole.y, pole.z), world=True)
            p.aim(k, h.turn)
        return p


def breath(b, t, turns=1, much=1.0):
    """The chest goes up and down, the head a little later."""
    a = TAU * turns * t
    b.z += 0.014 * much * math.sin(a)
    b.shrug += 0.012 * much * math.sin(a)
    b.nod += 0.9 * much * math.sin(a - 0.7)
    b.tilt += 0.7 * much * math.sin(TAU * t)


def follow(p, t, turns=1, back=2.0, out=2.0, twitch=None, wag=None):
    ears(p, t, turns, back=back, out=out, twitch=twitch)
    turns, wide = wag or HOW[p.rig.name]["wag"]
    tail(p, t, turns, wide)
    return p


# ---------------------------------------------------------------- the clips

# Out of sight, and just the eyes over the bar. Low, it is further back: the nose does not enter the bar.
HIDDEN, PEEK, AWAY = -4.6, -1.39, 0.58


def arrive(rig, t):
    """The ears, the eyes, a look around, then the paws and the rest."""
    b = Bust(rig)
    b.z = between(t, (0, HIDDEN), (0.26, PEEK + 0.10), (0.32, PEEK), (0.58, PEEK), (0.64, PEEK - 0.10), (0.84, 0.10), (0.92, -0.035), (1, 0))
    up = clamp((b.z - PEEK) / -PEEK)
    b.y = AWAY + (b.y - AWAY) * smooth(up / 0.9)
    b.look += between(t, (0, -14), (0.34, -14), (0.44, 18), (0.54, 18), (0.66, 0), (1, 0))
    b.nod = between(t, (0, 0), (0.60, -3), (0.72, 6), (0.86, -5), (1, 0))
    b.lean += between(t, (0, 0), (0.70, 0), (0.80, 6), (1, 0))
    for i, (s, k) in enumerate(SIDES):
        # One paw, then the other: they catch the edge and pull.
        b.hands[k] = catch(b, k, smooth((t - 0.72 - 0.04 * i) / 0.20))
    b.eyes = "closed" if 0.46 < t < 0.51 else "open"
    return follow(b.pose(), t, 2, back=2, out=2 * math.sin(math.pi * t))


def breathe(rig, t):
    """What it does most of the time."""
    b = Bust(rig)
    breath(b, t)
    b.eyes = "closed" if abs(t - HOW[rig.name]["blink"]) < 0.035 else "open"
    return follow(b.pose(), t)


def look(rig, t):
    """Something over there; nothing; back."""
    b = Bust(rig)
    breath(b, t, 2)
    way = between(t, (0, 0), (0.12, 1), (0.36, 1), (0.52, -1), (0.76, -1), (0.92, 0), (1, 0))
    # The head first, the body after it.
    late = between(t, (0, 0), (0.20, 1), (0.38, 1), (0.60, -1), (0.78, -1), (1, 0))
    b.look, b.twist, b.tilt = b.look - 21 * way, -2 * late, b.tilt + 3 * way
    b.nod += -3 * abs(way)
    b.x = -0.035 * late
    b.eyes = "closed" if min(abs(t - 0.06), abs(t - 0.44), abs(t - 0.85)) < 0.022 else "open"
    return follow(b.pose(), t, 2, twitch=lambda t: bump(t, 0.24, 0.035) + bump(t, 0.29, 0.035))


def own(rig, t):
    """A thing each of them has."""
    b, name = Bust(rig), rig.name
    on = between(t, (0, 0), (0.14, 1), (0.84, 1), (1, 0))
    turns, back, out, wag = 2, 2.0, 2.0, None
    twitch = None
    if name == "fox":
        # Not sure it understood: the head to one side, then to the other.
        tip = between(t, (0, 0), (0.14, 1), (0.42, 1), (0.58, -1), (0.84, -1), (1, 0))
        breath(b, t, 2)
        b.tilt += 11 * tip
        b.rise = 0.04 * abs(tip)
        b.look, b.nod = b.look + 5 * tip, b.nod + 2 * abs(tip)
        b.eyes = "closed" if min(abs(t - 0.05), abs(t - 0.50)) < 0.030 else "open"
        twitch = lambda t: bump(t, 0.26, 0.05) + bump(t, 0.70, 0.05)
    elif name == "cat":
        # Its music.
        beat = 0.5 - 0.5 * math.cos(TAU * 4 * t)
        b.nod += on * 8 * beat
        b.rise = 0.04 * on * beat
        b.z -= on * 0.05 * beat
        b.tilt += on * 4 * math.sin(TAU * 2 * t)
        b.look += on * 5 * math.sin(TAU * 2 * t)
        b.eyes = "happy" if 0.10 < t < 0.90 else "open"
        # A paw keeps time.
        b.hands["R"] = edge(rig, "R", lift=0.10 * on * (1 - beat))
        turns, back = 4, 3.0
    elif name == "bunny":
        # Three hops, the ears late.
        hop = max(0.0, math.sin(TAU * 3 * t)) if t < 0.5 else 0.0
        hop = [abs(math.sin(math.pi * 3 * t))][0] * on
        b.z += 0.26 * hop
        b.shrug -= 0.03 * hop
        b.nod += -4 * hop
        b.eyes = "happy" if 0.10 < t < 0.90 else "open"
        turns, back, out = 3, 2 + 7 * on, 2 + 2 * on
    elif name == "dog":
        # So glad: all of it wags.
        w = math.sin(TAU * 5 * t) * on
        b.x, b.side = 0.05 * w, 2.5 * w
        b.tilt += 5 * math.sin(TAU * 5 * t - 0.9) * on
        b.nod -= 4 * on
        b.eyes = "happy" if 0.10 < t < 0.90 else "open"
        turns, back, out, wag = 5, 2 + 3 * on, 2 + 7 * on, (5, 12.0)
    else:
        # It waits: the fingers on the bar, one side of the head on the shoulder.
        b.tilt += 6 * on
        b.nod += 2 * on
        b.look -= 7 * on
        for i, k in enumerate("LR"):
            tap = max(0.0, math.sin(TAU * (6 * t + 0.5 * i))) * on
            b.hands[k] = edge(rig, k, lift=0.0, pitch=-54 - 18 * tap)
        b.eyes = "closed" if min(abs(t - 0.45), abs(t - 0.52)) < 0.022 else "open"
    return follow(b.pose(), t, turns, back, out, twitch, wag)


def reading(rig, t, f):
    """Over the edge, the eyes on what is being typed."""
    b = Bust(rig)
    breath(b, t, 1, 0.7)
    line = between(t, (0, 0), (0.40, 1), (0.50, 0), (0.90, 1), (1, 0))
    b.lean, b.z, b.x = LEAN + 7 * f, b.z + 0.05 * f, -0.06 * f
    b.nod += (17 + 1.5 * math.sin(TAU * t)) * f
    b.y += (0.05 if rig.name == "fox" else 0.07) * f
    b.rise = 0.05 * f
    b.look += (-14 + 13 * line) * f
    b.tilt += -4 * f
    return b


def read_in(rig, t):
    return follow(reading(rig, 0, smooth(t)).pose(), 0)


def read(rig, t):
    b = reading(rig, t, 1)
    b.eyes = "closed" if abs(t - 0.46) < 0.035 else "open"
    return follow(b.pose(), t, twitch=lambda t: bump(t, 0.70, 0.05))


# ---- work: a small laptop, seen from its side

TURN, AT, KEYS = -50.0, 0.70, EDGE + 0.075
REACH = {n: dict(x=0.44, y=-0.78) for n in HOW}
REACH["fox"]["x"], REACH["bunny"]["x"] = 0.62, 0.56
TAPS = {"L": (2, 9, 15, 22, 34, 40), "R": (5, 12, 18, 25, 31, 37, 44)}


def typing(rig, k, tap, b):
    """The hand flat over the keys, in the space of the body then in the one of the camera."""
    s, r = 1 if k == "L" else -1, REACH[rig.name]
    flat_ = lambda up: euler(0, 0, 12 * s) @ euler(-84 + up) @ euler(0, 0, -72 * s)
    wrist = rig.at["hand" + k]
    low = min((flat_(0) @ (v.co - wrist)).z for v in rig.by["hand " + k].data.vertices)
    h = placed(b, (s * r["x"], r["y"], 0), flat_(10 * (1 - tap)), (1.6 * s, 0.6, -0.6))
    h.at.z = KEYS + 0.012 - low + 0.085 * (1 - tap)
    h.pole.x *= s
    return h


def working(rig, t):
    b, a = Bust(rig), TAU * t
    b.yaw, b.y, b.x, b.lap = TURN, AT, 0.22, 0.0
    b.z = 0.24 + 0.010 * math.sin(2 * a)
    b.lean = 5 + 0.6 * math.sin(a)
    how = HOW[rig.name]
    beat = 0.5 - 0.5 * math.cos(TAU * 4 * t)
    pause = bump(t, 0.58, 0.10)
    b.rise, b.ahead = 0.05, -0.04
    b.nod = 11 + 0.6 * how.get("nod", 0) * beat - 5 * pause
    b.look = 17 + 4 * math.sin(a) + 5 * pause
    b.tilt = 2.0 * math.sin(a + 0.5)
    for _, k in SIDES:
        b.hands[k] = typing(rig, k, max(bump(t, f / 48, 0.055) for f in TAPS[k]), b)
    return b


def work(rig, t):
    b = working(rig, t)
    b.eyes = "closed" if abs(t - 0.79) < 0.035 else "open"
    return follow(b.pose(), t, 1, 2, 1.5, lambda t: bump(t, 0.56, 0.04))


def work_in(rig, t):
    """Down to get the laptop, and back up with it."""
    a, b = Bust(rig), working(rig, 0)
    home = a.y
    f = smooth((t - 0.12) / 0.32)
    dip = between(t, (0, 0), (0.08, 0), (0.40, 1), (0.50, 1), (0.86, -0.06), (1, 0))
    for n in ("x", "y", "z", "ahead", "rise", "yaw", "lean", "nod", "tilt", "look"):
        setattr(b, n, getattr(a, n) + (getattr(b, n) - getattr(a, n)) * f)
    b.y = home + (AT - home) * smooth(t / 0.32)
    b.z -= 1.5 * dip
    b.nod += 8 * bump(t, 0.24, 0.20)
    # From there on, the body, the hands and the laptop go up as one.
    b.lap = None if t < 0.44 else -1.5 * dip
    for _, k in SIDES:
        if t < 0.36:
            b.hands[k] = catch(b, k, 1 - smooth(t / 0.32))
        else:
            h = typing(rig, k, max(bump(0, f / 48, 0.055) for f in TAPS[k]), b)
            h.at.z -= 1.5 * dip
            b.hands[k] = under(b, k).to(h, smooth((t - 0.36) / 0.10))
    b.eyes = "open"
    return follow(b.pose(), 0)


def wave(rig, t):
    """Done, or hello."""
    b = Bust(rig)
    up = between(t, (0, 0), (0.20, 1), (0.74, 1), (0.94, 0), (1, 0))
    rock = math.sin(TAU * 3 * (t - 0.20) / 0.54) * clamp((t - 0.18) / 0.06) * clamp((0.76 - t) / 0.06)
    b.z = 0.20 * up + 0.012 * math.sin(TAU * 2 * t)
    b.side, b.twist = 3.0 * up, -4 * up
    b.tilt = -6 * up + 2 * rock
    b.look, b.nod, b.rise = b.look + 5 * up, -3 * up, 0.05 * up
    turn = euler(0, 0, -10) @ euler(0, -14 + 17 * rock) @ euler(-172) @ euler(0, 0, 70)
    a = rig.at
    long = (a["foreR"] - a["armR"]).length + (a["handR"] - a["foreR"]).length
    at = a["armR"] + Vector((0, b.y - 0.10, b.z)) + Vector((-0.62, -0.42, 0.62)).normalized() * long * 0.90
    high = Hand(at + Vector((0.13 * rock, 0, -0.04 * abs(rock))), turn, (0.7, 0.3, -1.0))
    b.hands["R"] = edge(rig, "R").to(high, up, (-0.10, 0.02, 0.10))
    b.eyes = "happy" if 0.12 < t < 0.84 else "open"
    turns, wide = HOW[rig.name]["wag"]
    return follow(b.pose(), t, 3, 2, 2, None, (max(turns, 1) if wide else 0, wide * 1.2))


def dozing(rig, t, f):
    """The chin on the bar, between the paws."""
    b, a = Bust(rig), TAU * t
    b.z = (-0.64 + 0.020 * math.sin(a)) * f
    b.y += 0.12 * f
    b.lean = LEAN + 9 * f
    b.nod = (24 + 1.0 * math.sin(a - 0.5)) * f
    b.tilt = 0 if rig.name == "dog" else 4 * f
    b.rise = 0.06 * f
    b.look += 6 * f
    b.shrug = (0.32 if rig.name in ("fox", "bunny") else 0.24) * f
    for _, k in SIDES:
        b.hands[k] = edge(rig, k, x=0.86 + (0.48 if rig.name == "dog" else 0.32) * f, y=-0.92 + 0.04 * f, lift=0.08 * f, pitch=-54 - 22 * f)
    return b


def sleep_in(rig, t):
    """It fights it, and loses."""
    f = between(t, (0, 0), (0.24, 0.34), (0.34, 0.28), (0.40, 0.30), (0.62, 0.72), (0.70, 0.66), (1, 1))
    b = dozing(rig, 0, f)
    b.nod += 7 * between(t, (0, 0), (0.24, 1), (0.32, 0), (0.44, 0.1), (0.62, 1), (0.70, 0.3), (1, 0))
    b.eyes = "open" if t < 0.16 or 0.27 < t < 0.42 else "closed"
    return follow(b.pose(), 0)


def sleep(rig, t):
    b = dozing(rig, t, 1)
    b.eyes = "closed"
    return follow(b.pose(), t, 1, 1.5, 0 if rig.name == "dog" else 1.5, lambda t: bump(t, 0.62, 0.03) + bump(t, 0.68, 0.03), (0, 0))


# ---- behind the bar, to leave the text alone: the eyes over the edge, both paws holding on to it

SPY, HOLD = -1.74, 1.14
# The shoulders come up and forward, out of sight, so that the paws never let go: shorter arms, more.
HANG = {"fox": 1.28, "bunny": 1.28}


def spying(rig, f, low=0.0):
    b = Bust(rig)
    b.z = SPY * f - low
    b.y = AWAY + (b.y - AWAY) * smooth(clamp((b.z - PEEK) / -PEEK) / 0.9)
    b.look += 16 * f
    b.nod = -2 * f
    b.lean -= 4 * f
    b.shrug, b.ahead = HANG.get(rig.name, 0.86) * f + low, b.ahead - 0.98 * f
    for _, k in SIDES:
        b.hands[k] = edge(rig, k, x=0.86 + (HOLD - 0.86) * f)
        b.hands[k].pole = b.hands[k].pole.lerp(Vector((0.3, 0.6, -1.8)), f)
    return b


def duck(rig, t):
    return follow(spying(rig, smooth(t)).pose(), 0)


def peek(rig, t):
    """A glance at the text, lower for a moment, a glance the other way. Back to the same pose after each."""
    left = between(t, (0, 0), (0.08, 1), (0.24, 1), (0.32, 0), (1, 0))
    low = between(t, (0, 0), (0.36, 0), (0.42, 1), (0.52, 1), (0.60, -0.15), (0.65, 0), (1, 0))
    right = between(t, (0, 0), (0.68, 0), (0.76, 1), (0.90, 1), (0.98, 0), (1, 0))
    b, turns = spying(rig, 1, 0.24 * low - 0.05 * (left + right)), 3
    b.look += -26 * left + 24 * right
    b.nod += 0.6 * math.sin(TAU * turns * t)
    b.tilt += -4 * left + 5 * right
    b.eyes = "closed" if min(abs(t - 0.04), abs(t - 0.40), abs(t - 0.72)) < 0.016 else "open"
    return follow(b.pose(), t, turns, 1.5, 1.5, lambda t: bump(t, 0.16, 0.03) + bump(t, 0.83, 0.03), (0, 0))


CLIPS = {
    "arrive": (34, arrive), "breathe": (50, breathe), "look": (76, look), "own": (56, own),
    "read-in": (10, read_in), "read": (56, read), "work-in": (26, work_in), "typing": (48, work),
    "hello": (56, wave), "sleep-in": (40, sleep_in), "sleep": (72, sleep),
    "duck": (20, duck), "peek": (96, peek),
}


# ---------------------------------------------------------------- the bar and the laptop


def bar(rig):
    o = Shape().box((0, (FRONT + BACK) / 2, EDGE - 2.5), (9, BACK - FRONT, 5.0), flat("#000000")).build(f"{rig.name} bar", None, rig.c.col)
    # The arms are held forward: a short sleeve turns less with them, or it folds on the chest.
    rig.sleeve = (0.45, 0.22)
    o.is_holdout = True
    o.visible_shadow = False
    rig.parts[o], rig.names[o], rig.by["bar"] = "bar", "bar", o
    # A tail would only show its tip above the bar.
    if "tail" in rig.by:
        rig.by["tail"].hide_render = True


def laptop(rig):
    metal = toon("laptop", ("#7d82ad", "#a3a8cf", "#c3c8e6", "#e8ebfb"))
    keys = toon("keys", ("#1b1c36", "#272947", "#33355a", "#4a4d7a"))
    base = Shape().box((0, -1.19, EDGE + 0.035), (1.08, 0.58, 0.05), metal)
    pad = Shape().box((0, -1.22, EDGE + 0.066), (0.96, 0.34, 0.010), keys)
    tilt = Quaternion((1, 0, 0), math.radians(14))
    hinge = Vector((0, -1.485, EDGE + 0.05))
    at = lambda x, y, z: hinge + tilt @ Vector((x, y, z))
    lid = Shape().box(at(0, 0, 0.32), (1.08, 0.04, 0.62), metal, tilt)
    glass = Shape().box(at(0, 0.023, 0.325), (1.00, 0.006, 0.53), flat("#141530"), tilt)
    accent = HOW[rig.name]["accent"]
    lines = []
    for i, (x, w, color) in enumerate(((-0.32, 0.26, accent), (-0.25, 0.38, "#8f94c4"), (-0.25, 0.28, "#8f94c4"), (-0.18, 0.34, accent), (-0.25, 0.22, "#8f94c4"))):
        lines.append(Shape().box(at(x + w / 2, 0.029, 0.52 - i * 0.082), (w, 0.004, 0.030), flat(color), tilt))
    spot = [at(0.115 * math.cos(TAU * i / 6), -0.024, 0.33 + 0.115 * math.sin(TAU * i / 6)) for i in range(6)]
    lines.append(Shape().add(spot, [list(range(6))[::-1]], flat(accent)))
    for name, shapes in (("lap", [base, lid]), ("face lap", [pad, glass, *lines])):
        for sh in shapes:
            o = sh.build(f"{rig.name} {name}", None, rig.c.col)
            o.visible_shadow = not name.startswith("face")
            rig.parts[o], rig.names[o] = "lap", name
            if not name.startswith("face"):
                rig.by[name + (" lid" if sh is lid else "")] = o
            rig.bind(o, lambda p: {"lap": 1.0})
