"""A skeleton for a finished character: the parts keep their look at rest and bend with the bones.

Everything is measured on the character standing at rest (soles at 0, facing -Y). A pose is given as
turns around axes that stay lined up with that space, whatever the direction of the bones.
"""

import math

import bmesh
import bpy
from mathutils import Matrix, Quaternion, Vector

from kit import flat, toon  # noqa: F401

SIDES = ((1, "L"), (-1, "R"))
# Things with a bone of their own, there only when a pose shows them.
PROPS = ("desk", "lap")
SEAM = 0.755
# A short sleeve: how much of the turn of the arm it follows, how far along the arm its opening is.
SLEEVE = (0.60, 0.22)
# Under wide pants, the legs turn a little behind their middle: the cloth folds less at the back of the knee.
BACK = 0.15
KNEE, THIGH_TOP, THIGH_END = 1.28, 2.20, 1.70


def clamp(x):
    return min(max(x, 0.0), 1.0)


def smooth(x):
    x = clamp(x)
    return x * x * (3 - 2 * x)


class Rig:
    sleeve = SLEEVE

    def __init__(self, c):
        self.c, self.name = c, c.name
        for objs in c.faces.values():
            for o in objs:
                o.scale = (1, 1, 1)
        bpy.context.view_layer.update()
        self.parts, self.states = {}, {}
        for o in [o for o in c.col.objects if o.type == "MESH"]:
            joint = o.parent.name.split(".")[0][len(c.name) + 1 :]
            state = next((s for s, objs in c.faces.items() if o in objs), None)
            o.data.transform(o.matrix_world)
            o.parent = None
            o.matrix_world = Matrix()
            self.parts[o] = "head" if joint == "head" else "hips" if joint == "tail0" else joint
            if state in ("open", "closed", "happy"):
                self.states[o] = state
        for o in [o for o in c.col.objects if o.type == "EMPTY"]:
            bpy.data.objects.remove(o)
        c.joints.clear()
        self.names = {o: o.name.split(".")[0][len(c.name) + 1 :] for o in self.parts}
        self.by = {n: o for o, n in self.names.items() if not n.startswith("face")}
        self.joints()
        self.bones()
        for o in self.parts:
            self.skin(o)

    # ---- where it bends

    def joints(self):
        j = self.at = {"root": Vector((0, 0, 0))}
        self.up = {"root": None}
        self.end = {}

        def add(name, parent, p, end=None):
            j[name], self.up[name] = Vector(p), parent
            if end:
                self.end[name] = Vector(end)

        add("hips", "root", (0, 0.04, 2.20))
        add("chest", "hips", (0, 0.02, 2.60))
        add("head", "chest", (0, 0.02, 4.27), (0, 0.02, 5.3))
        # A long sleeve bends at its middle ring; a bare arm between its two ends.
        if "arm L" not in self.by:
            arm = ((0.80, 0.02, 3.50), (1.1125, 0.025, 3.025), (1.23, -0.04, 2.47))
        elif "tee" in self.by:
            arm = ((0.78, 0.03, 3.44), (0.965, 0.028, 3.06), (1.18, -0.03, 2.68))
        else:
            arm = ((0.80, 0.02, 3.50), (1.085, 0.02, 3.02), (1.24, -0.03, 2.68))
        self.short = "shorts" in self.by
        self.reach = 0.10 if self.short else 0.30
        knee = 1.22 if self.short else KNEE
        back = 0.08 if self.short else BACK
        for s, k in SIDES:
            m = lambda p: (p[0] * s, p[1], p[2])
            add("arm" + k, "chest", m(arm[0]))
            add("fore" + k, "arm" + k, m(arm[1]))
            add("hand" + k, "fore" + k, m(arm[2]), m((arm[2][0] - 0.03, arm[2][1] - 0.08, arm[2][2] - 0.5)))
            if "tee" in self.by:
                # The opening of a short, wide sleeve: it goes around the arm without being tied to it.
                add("sleeve" + k, "chest", m((0.92, 0.02, 3.43)), m((1.02, 0.02, 3.35)))
            add("thigh" + k, "hips", m((0.35, back, 2.12)))
            add("shin" + k, "thigh" + k, m((0.46, back - 0.02, knee)))
            add("foot" + k, "shin" + k, m((0.53, back, 0.50)), m((0.60, -0.55, 0.15)))
        self.chains = {}
        for part in ("tail", "ear L", "ear R"):
            o = self.by.get(part)
            if not o or len(o.data.vertices) % 6 or (part == "tail" and self.name == "bunny"):
                continue
            v = [w.co for w in o.data.vertices]
            mid = [sum(v[i : i + 6], Vector()) / 6 for i in range(0, len(v), 6)]
            if self.name == "hedgehog":
                continue
            names, parent = [], "hips" if part == "tail" else "head"
            for i, (a, b) in enumerate(zip(mid, mid[1:])):
                name = f"{part.replace(' ', '')}{i}"
                add(name, parent, a, b)
                names.append(name)
                parent = name
            self.chains[part] = names
        self.ear = None
        if "ear L" not in self.by:
            tip = max((v.co for v in self.by["head"].data.vertices), key=lambda p: p.z)
            self.ear = (4.27 + 1.12, tip.z)
            for s, k in SIDES:
                add("ear" + k, "head", (s * 0.58, 0.0, 4.27 + 1.25), (s * abs(tip.x), tip.y, tip.z))
        for state in ("open", "closed", "happy"):
            add("eyes " + state, "head", (0, -0.25, 5.0), (0, -0.25, 5.3))
        add("desk", "root", (0, -1.3, 0.0), (0, -1.3, 0.6))
        add("lap", "root", (0, -1.19, 3.3), (0, -1.19, 3.9))
        self.order = list(j)

    def bones(self):
        data = bpy.data.armatures.new(self.name + " rig")
        self.o = o = bpy.data.objects.new(self.name + " rig", data)
        self.c.col.objects.link(o)
        bpy.context.view_layer.objects.active = o
        bpy.ops.object.mode_set(mode="EDIT")
        kids = {n: [k for k, p in self.up.items() if p == n] for n in self.order}
        line = {"root": Vector((0, 0.5, 0)), "hips": self.at["chest"], "chest": self.at["head"]}
        for n in self.order:
            b = data.edit_bones.new(n)
            b.head = self.at[n]
            to = self.end.get(n) or line.get(n)
            b.tail = to if to else self.at[kids[n][0]]
            if self.up[n]:
                b.parent = data.edit_bones[self.up[n]]
        bpy.ops.object.mode_set(mode="OBJECT")
        data.display_type = "STICK"
        o.show_in_front = True
        self.rest = {b.name: b.matrix_local.copy() for b in data.bones}
        for b in o.pose.bones:
            b.rotation_mode = "QUATERNION"

    # ---- what follows what

    def ear_weight(self, z):
        return clamp((z - self.ear[0]) / (self.ear[1] - self.ear[0]))

    def leg(self, p, shorts=False):
        k = "L" if p.x > 0 else "R"
        if abs(p.x) < 1e-4:
            return {"hips": 1.0}
        top = clamp((THIGH_TOP - p.z) / (THIGH_TOP - THIGH_END))
        top *= 1.0 if p.z < 1.86 else clamp(abs(p.x) / 0.22)
        bend, reach = self.at["shin" + k].z, self.reach
        low = 0.0 if shorts else clamp((bend + reach - p.z) / (2 * reach))
        # The hem rests on the shoe, and goes with it a little.
        foot = 0.0 if self.short else 0.75 * clamp((0.80 - p.z) / 0.33)
        return {"hips": 1 - top, "thigh" + k: top * (1 - low), "shin" + k: top * low * (1 - foot), "foot" + k: top * low * foot}

    def long_sleeve(self, p):
        """Long sleeves are part of the jacket: their rings are told apart by where they are."""
        k, x = "L" if p.x > 0 else "R", abs(p.x)
        if x > 0.76 and p.z > 3.2:
            w = 0.8 - 0.3 * clamp((3.40 - p.z) / 0.14)
            return {"arm" + k: w, "chest": 1 - w}
        if x > 0.93 and p.z > 2.9:
            return {"arm" + k: 0.5, "fore" + k: 0.5}
        if x > 0.93:
            # The cuff turns with the hand, more at its end: the wrist does not break.
            w = 0.5 if p.z < 2.52 else 0.2 if p.z < 2.64 else 0.0
            return {"fore" + k: 1 - w, "hand" + k: w}
        return {"chest": 1.0}

    def bare(self, p):
        """An arm of its own: it bends over a short length around the elbow."""
        k = "L" if p.x > 0 else "R"
        a, b, d = (self.at[n + k] for n in ("arm", "fore", "hand"))
        way = ((b - a).normalized() + (d - b).normalized()).normalized()
        low = clamp(0.5 + (p - b).dot(way) / 0.24)
        return {"arm" + k: 1 - low, "fore" + k: low}

    def cuts(self, o, planes):
        """More edges where a part bends; its surface does not change."""
        bm = bmesh.new()
        bm.from_mesh(o.data)
        for co, no in planes:
            bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], dist=1e-4, plane_co=co, plane_no=no)
        bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 3])
        bm.to_mesh(o.data)
        bm.free()
        for p in o.data.polygons:
            p.use_smooth = False

    def skin(self, o):
        name, joint = self.names[o], self.parts[o]
        plain = name[:-2] if name[-2:] in (" L", " R") else name
        k = name[-1]
        up = Vector((0, 0, 1))
        rule = lambda p: {joint: 1.0}
        if o in self.states:
            rule = lambda p: {"eyes " + self.states[o]: 1.0}
        elif plain in ("pants", "cargo", "leg"):
            r, z = self.reach, self.at["shinL"].z
            levels = [z - r, z - r / 3, z + r / 3, z + r] + ([1.95, THIGH_END] if plain != "leg" else [])
            self.cuts(o, [(Vector((0, 0, h)), up) for h in levels])
            rule = self.leg
        elif plain == "shorts":
            self.cuts(o, [(Vector((0, 0, h)), up) for h in (1.95, THIGH_END)])
            rule = lambda p: self.leg(p, True)
        elif plain == "sock":
            def rule(p):
                w = clamp((0.94 - p.z) / 0.20)
                return {"shin" + k: 1 - w, "foot" + k: w}
        elif plain == "shoe":
            rule = lambda p: {"foot" + k: 1.0}
        elif plain in ("hoodie", "jacket"):
            rule = self.long_sleeve
        elif plain == "tee":
            # The sleeve bends where it is sewn: the cloth under the strap does not move.
            self.cuts(o, [(Vector((x, 0, 0)), Vector((1, 0, 0))) for x in (-SEAM, SEAM)])

            def rule(p):
                w = clamp((abs(p.x) - SEAM) / 0.03) if p.z > 3.2 else 0.0
                return {"sleeve" + ("L" if p.x > 0 else "R"): w, "chest": 1 - w}
        elif plain == "sleeve":
            rule = lambda p: {"arm" + k: 1.0} if abs(p.x) > 0.8 else {"chest": 1.0}
        elif plain == "arm":
            a, b, d = (self.at[n + k] for n in ("arm", "fore", "hand"))
            way = ((b - a).normalized() + (d - b).normalized()).normalized()
            self.cuts(o, [(b + way * h, way) for h in (-0.12, 0, 0.12)])
            rule = self.bare
        elif plain == "hand":
            # The wrist stays in the cuff, or at the end of the bare arm.
            top = max(v.co.z for v in o.data.vertices)
            if "arm " + k in self.by:
                rule = lambda p: {"fore" + k: 1.0} if p.z > top - 0.10 else {"hand" + k: 1.0}
            else:
                def rule(p):
                    w = 0.2 if p.z > top - 0.05 else 0.6 if p.z > top - 0.17 else 1.0
                    return {"fore" + k: 1 - w, "hand" + k: w}
        elif name in self.chains:
            names, parent = self.chains[name], "hips" if name == "tail" else "head"
            count = len(names)
            order = iter(range(len(o.data.vertices)))

            def rule(p):
                r = next(order) // 6
                if r == 0:
                    return {parent: 1.0}
                return {names[-1]: 1.0} if r == count else {names[r - 1]: 0.5, names[r]: 0.5}
        elif self.ear and (name == "head" or name == "ring" or name == "face hole"):
            if name == "head":
                def rule(p):
                    w = self.ear_weight(p.z) if abs(p.x) > 0.28 else 0.0
                    return {"head": 1 - w, "ear" + ("L" if p.x > 0 else "R"): w}
            else:
                # The ring is stiff: all of it follows the ear at the height of its hole.
                holes = [v.co.z for q, n in self.names.items() if n == "face hole" for v in q.data.vertices]
                w = self.ear_weight(sum(holes) / len(holes))
                rule = lambda p: {"head": 1 - w, "earL": w}
        self.bind(o, rule)

    def bind(self, o, rule):
        groups = {}
        for v in o.data.vertices:
            for bone, w in rule(v.co).items():
                if w > 1e-5:
                    g = groups.get(bone) or groups.setdefault(bone, o.vertex_groups.new(name=bone))
                    g.add([v.index], w, "REPLACE")
        o.parent = self.o
        m = o.modifiers.new("rig", "ARMATURE")
        m.object = self.o
        m.use_deform_preserve_volume = o not in self.states

    # ---- posing

    def apply(self, pose, frame=None):
        for n in self.order:
            b, bone = self.o.pose.bones[n], self.rest[n].to_3x3()
            q = bone.inverted() @ pose.turned.get(n, Matrix.Identity(3)) @ bone
            q = q.to_quaternion()
            # The same turn has two quaternions: keep the one next to the previous key.
            last = Quaternion(b.rotation_quaternion)
            b.rotation_quaternion = -q if last.dot(q) < 0 else q
            b.location = bone.inverted() @ pose.moved.get(n, Vector())
            size = 0.0 if n.startswith("eyes") and n != "eyes " + pose.eyes or n in PROPS and n not in pose.shows else 1.0
            b.scale = (size,) * 3
            if frame is not None:
                b.keyframe_insert("rotation_quaternion", frame=frame)
                if n in pose.moved or n == "hips":
                    b.keyframe_insert("location", frame=frame)
                if n.startswith("eyes") or n in PROPS:
                    b.keyframe_insert("scale", frame=frame)

    def rested(self):
        self.apply(Pose(self))


def euler(x=0.0, y=0.0, z=0.0):
    """Degrees. x > 0 leans forward what stands and sends back what hangs."""
    r = math.radians
    return Matrix.Rotation(r(z), 3, "Z") @ Matrix.Rotation(r(y), 3, "Y") @ Matrix.Rotation(r(x), 3, "X")


def frame_of(way, hinge):
    way = way.normalized()
    hinge = (hinge - way * hinge.dot(way)).normalized()
    return Matrix((way, hinge, way.cross(hinge))).transposed()


class Pose:
    def __init__(self, rig):
        self.rig, self.turned, self.moved = rig, {}, {}
        self.eyes, self.shows = "open", set()
        # How far a hand or a foot stays from where it was sent.
        self.short = 0.0

    def turn(self, joint, x=0.0, y=0.0, z=0.0):
        self.turned[joint] = euler(x, y, z)

    def move(self, joint, x=0.0, y=0.0, z=0.0):
        self.moved[joint] = Vector((x, y, z))

    def space(self, joint):
        """How a joint has carried what is attached to it, from rest."""
        if joint is None:
            return Matrix()
        at = self.rig.at[joint]
        own = Matrix.Translation(at + self.moved.get(joint, Vector())) @ self.turned.get(joint, Matrix.Identity(3)).to_4x4() @ Matrix.Translation(-at)
        return self.space(self.rig.up[joint]) @ own

    def bend(self, joints, target, pole, axis):
        """Two bones: the end of the second one goes to `target`, the bend points to `pole`.
        All in the rest space of the parent of the first one."""
        a, b, d = (self.rig.at[n] for n in joints)
        start = a + self.moved.get(joints[0], Vector())
        la, lb = (b - a).length, (d - b).length
        line = Vector(target) - start
        far = min(max(line.length, abs(la - lb) + 0.05), (la + lb) * 0.9995)
        way = line.normalized()
        pole = Vector(pole)
        out = (pole - way * pole.dot(way)).normalized()
        along = (la * la - lb * lb + far * far) / (2 * far)
        middle = start + way * along + out * math.sqrt(max(la * la - along * along, 0))
        end = start + way * far
        u, v = (middle - start).normalized(), (end - middle).normalized()
        hinge = u.cross(v)
        first = frame_of(u, hinge) @ frame_of(b - a, axis).transposed()
        second = frame_of(v, hinge) @ frame_of(d - b, axis).transposed()
        self.turned[joints[0]] = first
        self.turned[joints[1]] = first.transposed() @ second
        return (Vector(target) - end).length

    def arm(self, k, wrist, pole=(0.5, 1.0, -0.2), world=False, hand=None):
        s = 1 if k == "L" else -1
        if world:
            wrist = self.space("chest").inverted() @ Vector(wrist)
        self.short = max(self.short, self.bend(("arm" + k, "fore" + k, "hand" + k), wrist, (pole[0] * s, pole[1], pole[2]), Vector((-1, 0, 0))))
        if hand:
            self.turn("hand" + k, *hand)
        if "sleeve" + k in self.rig.at:
            self.sleeve(k)

    def sleeve(self, k):
        """The opening turns two thirds of what the arm does, and stays centered on it."""
        at = self.rig.at
        start = at["arm" + k]
        way = at["fore" + k] - start
        # Where the arm goes, without the way it rolls on itself.
        turn = way.rotation_difference(self.turned["arm" + k] @ way)
        f = clamp(turn.angle / math.radians(85))
        along = (turn @ way).normalized() * self.rig.sleeve[1]
        self.turned["sleeve" + k] = Quaternion().slerp(turn, self.rig.sleeve[0]).to_matrix()
        self.moved["sleeve" + k] = start + self.moved.get("arm" + k, Vector()) + (at["sleeve" + k] - start).lerp(along, f) - at["sleeve" + k]

    def aim(self, k, turn):
        """Turns the hand to a direction of the character, whatever the arm does."""
        have = self.space("fore" + k).to_3x3()
        self.turned["hand" + k] = have.inverted() @ turn

    def foot(self, k, y=0.0, lift=0.0, pitch=0.0, x=0.0, yaw=0.0):
        """Puts a shoe on the floor: `pitch` > 0 lifts the heel, < 0 the toes."""
        rig, s = self.rig, 1 if k == "L" else -1
        ankle = rig.at["foot" + k]
        turn = euler(pitch, 0, yaw)
        pivot = Vector((ankle.x, -0.52 if pitch > 0 else 0.30, 0))
        spot = pivot + turn @ (ankle - pivot)
        sole = [v.co for v in rig.by["shoe " + k].data.vertices if v.co.z < 0.15]
        low = min((spot + turn @ (v - ankle)).z for v in sole)
        spot += Vector((x * s, y, lift - low))
        target = self.space("hips").inverted() @ spot
        self.short = max(self.short, self.bend(("thigh" + k, "shin" + k, "foot" + k), target, (0.12 * s, -1.0, 0.0), Vector((1, 0, 0))))
        have = self.space("shin" + k).to_3x3()
        self.turned["foot" + k] = have.inverted() @ turn

    def chain(self, part, turns):
        for n, t in zip(self.rig.chains.get(part, ()), turns):
            self.turn(n, *t)
