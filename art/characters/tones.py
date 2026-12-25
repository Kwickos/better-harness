"""The tone of every face while a character moves.

One light and four hard tones look right on a still. In motion, a face that turns past a limit jumps
from one tone to the next in a single picture, and one that sways around a limit blinks. So here:
1. Each face has its own three limits, close to the common ones, where it lingers and crosses the
   least over all the clips. At rest every face keeps the tone it has on the stills.
2. Past a limit a face goes from one tone to the next over a few pictures.
Shadows stay as the light casts them."""

import bpy
import numpy as np

from kit import STEPS, SUN

# How far a limit may move, and half the way from one tone to the next.
FREE, SOFT = 0.12, 0.04
# Played over and over: what happens there is seen the most.
ROUND = {"breathe": 4, "read": 3, "typing": 3, "sleep": 3, "peek": 3}
# Drawn after the others: they take the limits as they are, and the others keep their pictures.
LATE = {"duck", "peek"}
CALM = np.array([1, 2, 3, 2, 1], np.float32) / 9
# A clip that is played once meets the clips around it over this many pictures.
MEET = 6


def number_faces(objects):
    """Gives every face a number the render can read."""
    first, at = {}, 0
    for o in objects:
        first[o.name] = at
        n = len(o.data.polygons)
        a = o.data.attributes.new("face", "FLOAT", "FACE")
        a.data.foreach_set("value", np.arange(at, at + n, dtype=np.float32))
        at += n
    for m in bpy.data.materials:
        if not m.use_nodes:
            continue
        n, l = m.node_tree.nodes, m.node_tree.links
        read, aov = n.new("ShaderNodeAttribute"), n.new("ShaderNodeOutputAOV")
        read.attribute_name, aov.aov_name = "face", "face"
        l.new(read.outputs["Fac"], aov.inputs["Value"])
    return first, at


def facing(objects, first, count):
    """How much every face looks at the light."""
    graph = bpy.context.evaluated_depsgraph_get()
    out = np.zeros(count, np.float32)
    sun = np.array(SUN, np.float32)
    for o in objects:
        e = o.evaluated_get(graph)
        m = e.data
        n = len(m.polygons)
        v = np.empty(n * 3, np.float32)
        m.polygon_normals.foreach_get("vector", v)
        turn = np.array(e.matrix_world.to_3x3().normalized(), np.float32)
        out[first[o.name] : first[o.name] + n] = v.reshape(-1, 3) @ turn.T @ sun
    return out


def limits(slopes, rest):
    """Three limits per face. `slopes`: for each clip, pictures x faces."""
    faces = len(rest)
    out = np.empty((faces, 3), np.float32)
    for k, step in enumerate(STEPS):
        best = np.full(faces, np.inf, np.float32)
        above = rest >= step
        for move in np.linspace(-FREE, FREE, 25):
            at = step + move
            cost = np.full(faces, 3 * abs(move), np.float32)
            for name, s in slopes.items():
                w = ROUND.get(name, 1)
                cost += w * np.exp(-(((s - at) / SOFT) ** 2)).sum(0)
                cost += w * 6 * (np.diff(s >= at, axis=0) != 0).sum(0)
            # At rest, the same tone as on the stills, and all of it.
            gap = np.where(above, rest - at, at - rest)
            cost += np.where(gap < SOFT, 1e3 + 1e4 * (SOFT - gap), 0)
            better = cost < best
            best[better], out[better, k] = cost[better], at
    return out


def tones(slopes, edge):
    """0 to 3 for every face of every picture, calmed over five pictures."""
    out = {}
    for name, s in slopes.items():
        t = np.zeros_like(s)
        for k in range(3):
            x = np.clip((s - edge[:, k] + SOFT) / (2 * SOFT), 0, 1)
            t += x * x * (3 - 2 * x)
        if name in ROUND:
            wide = np.concatenate([t[-2:], t, t[:2]])
        else:
            wide = np.concatenate([t[:1]] * 2 + [t] + [t[-1:]] * 2)
        t = sum(c * wide[i : i + len(t)] for i, c in enumerate(CALM))
        out[name] = t
    for name, t in out.items():
        if name in ROUND:
            continue
        # They all start on the pose at rest, and end on it or on the first picture of a mood.
        ahead = {"read-in": "read", "work-in": "typing", "sleep-in": "sleep", "duck": "peek"}.get(name, "breathe")
        for k in range(MEET):
            part = 1 - (k + 1) / (MEET + 1)
            if name != "arrive":
                t[k] += (out["breathe"][0] - t[k]) * part
            t[-1 - k] += (out[ahead][0] - t[-1 - k]) * part
    # Few steps: the pictures are kept with 256 colours.
    return {name: np.round(t * 5) / 5 for name, t in out.items()}


def plan(rig, clips, objects):
    """The tones of all the clips, by name."""
    first, count = number_faces(objects)
    slopes = {}
    for name, (n, pose) in clips.items():
        rows = []
        for f in range(n):
            rig.apply(pose(rig, f / n))
            bpy.context.view_layer.update()
            rows.append(facing(objects, first, count))
        slopes[name] = np.stack(rows)
    rest = slopes["breathe"][0]
    edge = limits({n: s for n, s in slopes.items() if n not in LATE}, rest)
    before = {n: np.digitize(s, STEPS) for n, s in slopes.items()}
    after = tones(slopes, edge)
    jump = lambda t: int(sum((np.abs(np.diff(x, axis=0)) > 0.65).sum() for x in t.values()))
    print("CHECK faces", count, "jumps of a face from one picture to the next: before", jump(before), "after", jump(after), "| at rest, other than on the stills:", int((np.abs(after["breathe"][0] - before["breathe"][0]) > 0.01).sum()))
    # From the end of a clip to the start of the one that follows.
    joins = [("arrive", "breathe"), ("breathe", "breathe"), ("breathe", "look"), ("look", "breathe"), ("breathe", "own"), ("own", "breathe"), ("breathe", "read-in"), ("read-in", "read"), ("read", "read"), ("breathe", "work-in"), ("work-in", "typing"), ("typing", "typing"), ("breathe", "hello"), ("hello", "breathe"), ("breathe", "sleep-in"), ("sleep-in", "sleep"), ("sleep", "sleep"), ("breathe", "duck"), ("duck", "peek"), ("peek", "peek")]
    print("CHECK faces that jump between two clips:", {f"{a}>{b}": int(n) for a, b in joins if (n := (np.abs(after[a][-1] - after[b][0]) > 0.5).sum())})
    return after
