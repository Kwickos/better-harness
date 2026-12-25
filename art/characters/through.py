"""Does anything go through anything while a character moves?

Parts are split by the bone that carries them (a sleeve and the body of a jacket are two pieces).
1. Two pieces that are apart at rest must stay apart in every frame.
2. Two parts that already meet at rest (a hand in its cuff) must keep the same way of meeting:
   what is inside stays inside, what is outside stays outside."""

import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree

# A ray may slip through an edge: three of them vote.
SKEW = [Vector(v).normalized() for v in ((0.313, 0.171, 0.931), (-0.727, 0.411, -0.253), (0.119, -0.887, 0.337))]
DEEP = 0.03
CREASE = 0.02
# Worn one inside the other: the inner one may go deeper, never come out through the side.
WORN = {("leg", "shorts"), ("sock", "shorts"), ("leg", "sock"), ("sock", "shoe"), ("shoe", "pants"), ("hand", "hoodie"), ("hand", "jacket"),
        ("arm", "tee"), ("arm", "sleeve"), ("hand", "arm"), ("pants", "tee"), ("pants", "hoodie"), ("pants", "jacket"), ("shorts", "shirt"), ("tail", "pants")}


def plain(n):
    return n[:-2] if n[-2:] in (" L", " R") else n


def pieces(rig):
    """For every part: its triangles, and the piece each one belongs to."""
    out = {}
    for name, o in rig.by.items():
        names = {g.index: g.name for g in o.vertex_groups}
        o.data.calc_loop_triangles()
        found = {}
        for t in o.data.loop_triangles:
            total = {}
            for i in t.vertices:
                for g in o.data.vertices[i].groups:
                    total[names[g.group]] = total.get(names[g.group], 0) + g.weight
            bone = max(total, key=total.get, default="")
            if name in rig.chains or name == "head":
                bone = ""
            found.setdefault(bone, []).append(tuple(t.vertices))
        out[name] = found
    return out


def points(rig, hidden):
    bpy.context.view_layer.update()
    graph = bpy.context.evaluated_depsgraph_get()
    back = rig.o.matrix_world.inverted()
    out = {}
    for name, o in rig.by.items():
        if name in hidden:
            continue
        e = o.evaluated_get(graph)
        m = e.to_mesh()
        turn = back @ e.matrix_world
        out[name] = [turn @ v.co for v in m.vertices]
        e.to_mesh_clear()
    return out


def inside(tree, p):
    votes = 0
    for way in SKEW:
        n, at = 0, p.copy()
        while n < 60:
            hit = tree.ray_cast(at, way)
            if hit[0] is None:
                break
            n, at = n + 1, hit[0] + way * 1e-4
        votes += n % 2
    return votes >= 2


def depth(tree, p):
    """Distance to the surface, negative inside."""
    d = tree.find_nearest(p)[3]
    return -d if inside(tree, p) else d


def meeting(pts, tris, hidden=None):
    """Pieces that cross, with how many triangles do. `hidden`: what no one can see does not count."""
    trees, keys = {}, []
    for name, found in tris.items():
        if name not in pts:
            continue
        for bone, faces in found.items():
            trees[name, bone] = (BVHTree.FromPolygons(pts[name], faces), faces)
            keys.append((name, bone))
    out = {}
    for i, a in enumerate(keys):
        for b in keys[i + 1 :]:
            hits = trees[a][0].overlap(trees[b][0])
            if hits and a[0] == b[0]:
                fa, fb = trees[a][1], trees[b][1]
                hits = [h for h in hits if not set(fa[h[0]]) & set(fb[h[1]])]
                # Cloth creases next to where it bends: not deeper than this.
                hits = [h for h in hits if deep([pts[a[0]][i] for i in fa[h[0]]], [pts[a[0]][i] for i in fb[h[1]]]) > CREASE]
            if hits and hidden:
                # The small triangle of the two tells where it is; the bar has only large ones.
                n, side = (a[0], 0) if b[0] == "bar" else (b[0], 1)
                faces = trees[a if side == 0 else b][1]
                hits = [h for h in hits if not all(hidden(pts[n][i]) for i in faces[h[side]])]
            if hits and {plain(a[0]), plain(b[0])} != {"sock", "shorts"}:
                out[a, b] = len(hits)
    return out


def deep(a, b):
    """How far two crossing triangles are one into the other."""
    out = []
    for p, q in ((a, b), (b, a)):
        n = (q[1] - q[0]).cross(q[2] - q[0])
        if n.length < 1e-9:
            return 0.0
        d = [(v - q[0]).dot(n.normalized()) for v in p]
        out.append(max(0.0, min(max(d), -min(d))))
    return min(out)


def moved(a, b):
    """The largest step of a point between two pictures."""
    return max(((p - q).length, n) for n in a if n in b for p, q in zip(a[n], b[n]))


def spot(pts, tris, a, b):
    fa, fb = tris[a[0]][a[1]], tris[b[0]][b[1]]
    hits = BVHTree.FromPolygons(pts[a[0]], fa).overlap(BVHTree.FromPolygons(pts[b[0]], fb))
    if a[0] == b[0]:
        hits = [h for h in hits if not set(fa[h[0]]) & set(fb[h[1]])]
    small = min((fa[h[0]] for h in hits), key=lambda f: (pts[a[0]][f[0]] - pts[a[0]][f[1]]).length)
    return tuple(round(x, 2) for x in sum((pts[a[0]][i] for i in small), Vector()) / 3)


def through(rig, action, count, pose, step=1, hidden=None):
    tris = pieces(rig)
    whole = {n: [t for f in found.values() for t in f] for n, found in tris.items()}
    # A desk, a laptop, the bar: only there when the pose shows them.
    props = {n: rig.parts[o] for n, o in rig.by.items() if rig.parts[o] in ("desk", "lap", "bar")}
    rig.rested()
    rest = points(rig, props)
    base = meeting(rest, tris)
    met = sorted({(a[0], b[0]) for a, b in base if a[0] != b[0]})
    tree = lambda p, n: BVHTree.FromPolygons(p[n], whole[n])
    # The side of the vest shows when the sleeve goes up: it was under it, not in it.
    met = [m for m in met if {plain(m[0]), plain(m[1])} != {"vest", "sleeve"}]
    ways = [(a, b) for a, b in met] + [(b, a) for a, b in met]
    was = {}
    for a, b in ways:
        t = tree(rest, b)
        was[a, b] = [depth(t, p) for p in rest[a]]
    # Two pieces may meet if they do at rest, or if the next bone does.
    up = rig.up
    kin = lambda b: {b, up.get(b)} | {n for n, p in up.items() if p == b and b}
    near = {(a, b) for a, b in base}
    for (na, ba), (nb, bb) in list(base):
        if na != nb:
            near |= {((na, x), (nb, y)) for x in kin(ba) for y in kin(bb)}
    new, sunk, short, spots = {}, {}, 0.0, {}
    first = before = None
    steps = []
    for f in range(0, count, step):
        p = pose(rig, f / count)
        rig.apply(p)
        short = max(short, getattr(p, "short", 0.0))
        now = points(rig, {n for n, what in props.items() if what not in p.shows})
        first, last = first or now, now
        if before:
            steps.append((moved(before, now), f))
        before = now
        for k, n in meeting(now, tris, hidden).items():
            if k not in near:
                new.setdefault(k, []).append((f, n))
                spots[k] = spot(now, tris, *k)
        trees = {}
        for a, b in ways:
            t = trees.get(b) or trees.setdefault(b, tree(now, b))
            inner, outer = (plain(a), plain(b)) in WORN, (plain(b), plain(a)) in WORN
            for i, (p_, d) in enumerate(zip(now[a], was[a, b])):
                if abs(d) < 0.02 or hidden and hidden(p_):
                    continue
                near_ = t.find_nearest(p_)[3]
                if near_ < DEEP:
                    continue
                if inner and d > 0 or outer and d < 0:
                    continue
                if (d < 0) != inside(t, p_):
                    k = (a, b, "out" if d < 0 else "in")
                    if near_ > sunk.get(k, (0,))[0]:
                        sunk[k] = (round(near_, 3), f, i, tuple(round(x, 2) for x in rest[a][i]))
    steps.append((moved(last, first), 0))
    fast = max(steps)
    lines = []
    for (a, b), hits in sorted(new.items(), key=lambda kv: -len(kv[1])):
        worst = max(hits, key=lambda h: h[1])
        lines.append(f"CHECK   {' '.join(a).strip()} x {' '.join(b).strip()}: {len(hits)} frames {hits[0][0]}-{hits[-1][0]}, worst {worst[1]} at {worst[0]}, around {spots[a, b]}")
    for (a, b, way), v in sorted(sunk.items()):
        lines.append(f"CHECK   {a} goes {way} of {b}: {v[0]} at frame {v[1]}, point {v[2]} {v[3]}")
    print(f"CHECK {rig.name} {action}: {len(range(0, count, step))} frames, {'nothing goes through' if not lines else str(len(lines)) + ' to look at'}{f', a hand or a foot misses its place by {short:.3f}' if short > 0.003 else ''}; fastest step {fast[0][0]:.2f} ({fast[0][1]}, frame {fast[1]}), from the end to the start {steps[-1][0][0]:.2f}")
    for x in lines:
        print(x)
