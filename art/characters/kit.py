"""Low-poly characters: flat faces, four hard tones per color, rigid parts on joints.

A character faces -Y, stands on z = 0 and is about 5 units tall. `s` is +1 for the parts at
x > 0 (its left hand, on the right of the picture) and -1 for the others.
"""

import math
import os

import bmesh
import bpy
from mathutils import Matrix, Quaternion, Vector
from mathutils.bvhtree import BVHTree

SUN = Vector((-0.55, -0.68, 0.72)).normalized()
STEPS = (0.10, 0.47, 0.76)

UPPER, FORE = 0.60, 0.58
THIGH, SHIN = 0.56, 0.52
HIP_Z = 1.46


# ---------------------------------------------------------------- colors


def linear(h):
    h = h.lstrip("#")
    rgb = [int(h[i : i + 2], 16) / 255 for i in (0, 2, 4)]
    return [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in rgb] + [1.0]


def toon(name, tones):
    """Shadow, middle, light, highlight: the light picks one of the four, nothing in between."""
    if name in bpy.data.materials:
        return bpy.data.materials[name]
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    n, l = m.node_tree.nodes, m.node_tree.links
    n.clear()
    diffuse, rgb, ramp = n.new("ShaderNodeBsdfDiffuse"), n.new("ShaderNodeShaderToRGB"), n.new("ShaderNodeValToRGB")
    glow, out = n.new("ShaderNodeEmission"), n.new("ShaderNodeOutputMaterial")
    diffuse.inputs["Color"].default_value = (1, 1, 1, 1)
    r = ramp.color_ramp
    r.interpolation = "CONSTANT"
    while len(r.elements) < 4:
        r.elements.new(0.5)
    for e, at, c in zip(r.elements, (0.0, *STEPS), tones):
        e.position, e.color = at, linear(c)
    l.new(diffuse.outputs[0], rgb.inputs[0])
    l.new(rgb.outputs[0], ramp.inputs[0])
    l.new(ramp.outputs[0], glow.inputs["Color"])
    l.new(glow.outputs[0], out.inputs["Surface"])
    m.diffuse_color = linear(tones[2])
    number(m, tones)
    return m


TONES = []


def number(m, tones):
    n, l = m.node_tree.nodes, m.node_tree.links
    aov = n.new("ShaderNodeOutputAOV")
    aov.aov_name = "number"
    aov.inputs["Value"].default_value = len(TONES)
    TONES.append(tones)
    # The first output is what EEVEE shows while working; this one is what gets rendered.
    white, out = n.new("ShaderNodeBsdfDiffuse"), n.new("ShaderNodeOutputMaterial")
    white.inputs["Color"].default_value = (1, 1, 1, 1)
    l.new(white.outputs[0], out.inputs["Surface"])
    for o in n:
        if o.type == "OUTPUT_MATERIAL":
            o.target = "CYCLES" if o == out else "EEVEE"


def flat(color):
    """Same color whatever the light: eyes, mouth, screens."""
    name = "flat " + color
    if name in bpy.data.materials:
        return bpy.data.materials[name]
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    n, l = m.node_tree.nodes, m.node_tree.links
    n.clear()
    glow, out = n.new("ShaderNodeEmission"), n.new("ShaderNodeOutputMaterial")
    glow.inputs["Color"].default_value = linear(color)
    l.new(glow.outputs[0], out.inputs["Surface"])
    m.diffuse_color = linear(color)
    number(m, (color,) * 4)
    return m


# ---------------------------------------------------------------- shapes


class Shape:
    """A mesh being put together: points, faces, one material per face."""

    def __init__(self):
        self.v, self.f, self.m = [], [], []

    def add(self, points, faces, mat):
        at = len(self.v)
        self.v += [Vector(p) for p in points]
        for f in faces:
            self.f.append([at + i for i in f])
            self.m.append(mat(sum((self.v[at + i] for i in f), Vector()) / len(f)) if callable(mat) and not isinstance(mat, bpy.types.Material) else mat)
        return self

    def loft(self, rings, mat, caps=(True, True)):
        """Skin over rings of the same number of points, first to last."""
        n = len(rings[0])
        pts = [p for r in rings for p in r]
        faces = []
        for r in range(len(rings) - 1):
            for i in range(n):
                a, b = r * n + i, r * n + (i + 1) % n
                faces.append([a, b, b + n, a + n])
        if caps[0]:
            faces.append(list(range(n))[::-1])
        if caps[1]:
            faces.append([(len(rings) - 1) * n + i for i in range(n)])
        return self.add(pts, faces, mat)

    def cone(self, base, tip, radius, mat, n=4, turn=0.0, flat_=1.0):
        base, tip = Vector(base), Vector(tip)
        q = (tip - base).to_track_quat("Z", "Y")
        pts = [base + q @ Vector((radius * math.cos(turn + 2 * math.pi * i / n), radius * flat_ * math.sin(turn + 2 * math.pi * i / n), 0)) for i in range(n)]
        return self.add(pts + [tip], [[i, (i + 1) % n, n] for i in range(n)] + [list(range(n))[::-1]], mat)

    def box(self, center, size, mat, turn=None):
        c, h = Vector(center), Vector(size) / 2
        q = turn or Quaternion()
        pts = [c + q @ Vector((x * h.x, y * h.y, z * h.z)) for z in (-1, 1) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        return self.add(pts, [[3, 2, 1, 0], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]], mat)

    def ball(self, center, radius, mat, squash=(1, 1, 1)):
        bm = bmesh.new()
        bmesh.ops.create_icosphere(bm, subdivisions=1, radius=radius)
        c, k = Vector(center), Vector(squash)
        pts = [c + Vector((v.co.x * k.x, v.co.y * k.y, v.co.z * k.z)) for v in bm.verts]
        faces = [[v.index for v in f.verts] for f in bm.faces]
        bm.free()
        return self.add(pts, faces, mat)

    def pull(self, face, offset, scale=1.0, mat=None):
        """Extrudes a face: what sticks out grows from the mesh, it is not planted in it."""
        ring, old = self.f[face], self.m[face]
        c = sum((self.v[i] for i in ring), Vector()) / len(ring)
        at = len(self.v)
        self.v += [c + Vector(offset) + (self.v[i] - c) * scale for i in ring]
        n = len(ring)
        self.f[face] = [at + i for i in range(n)]
        self.m[face] = mat or old
        for i in range(n):
            j = (i + 1) % n
            self.f.append([ring[i], ring[j], at + j, at + i])
            self.m.append(mat or old)
        return face

    def mirrored(self):
        out = Shape()
        out.v = [Vector((-p.x, p.y, p.z)) for p in self.v]
        out.f = [f[::-1] for f in self.f]
        out.m = list(self.m)
        return out

    def build(self, name, parent, collection):
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(self.v, [], self.f)
        slots = []
        for m in self.m:
            if m not in slots:
                slots.append(m)
                mesh.materials.append(m)
        for p, m in zip(mesh.polygons, self.m):
            p.material_index = slots.index(m)
            p.use_smooth = False
        bm = bmesh.new()
        bm.from_mesh(mesh)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        # Bent faces become two flat ones: that is where the facets come from.
        bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) == 4 and not planar(f)])
        bm.to_mesh(mesh)
        bm.free()
        o = bpy.data.objects.new(name, mesh)
        collection.objects.link(o)
        o.parent = parent
        return o


class Half:
    """The right half of a symmetrical mesh, point by point. Every face is cut as a fan from its
    first point, so its mirror image is cut the same way."""

    def __init__(self, **points):
        self.p = {k: Vector(v) for k, v in points.items()}
        self.f = []

    def face(self, mat, names):
        self.f.append((names.split(), mat))
        return self

    def shape(self):
        s, at = Shape(), {}
        for n, p in self.p.items():
            at[n, 1] = len(s.v)
            s.v.append(p.copy())
            if abs(p.x) < 1e-6:
                at[n, -1] = at[n, 1]
            else:
                at[n, -1] = len(s.v)
                s.v.append(Vector((-p.x, p.y, p.z)))
        for names, mat in self.f:
            for i in range(1, len(names) - 1):
                tri = [names[0], names[i], names[i + 1]]
                s.f += [[at[n, 1] for n in tri], [at[n, -1] for n in tri[::-1]]]
                s.m += [mat, mat]
        return s


def audit(shape):
    """What is wrong with a mesh: holes, edges with more than two faces, faces without surface."""
    edges = {}
    for f in shape.f:
        for i in range(len(f)):
            e = tuple(sorted((f[i], f[(i + 1) % len(f)])))
            edges[e] = edges.get(e, 0) + 1
    near = lambda i: tuple(round(c, 2) for c in shape.v[i])
    return {
        "triangles": sum(len(f) - 2 for f in shape.f),
        "holes": [(near(a), near(b)) for (a, b), n in edges.items() if n == 1],
        "crowded": [(near(a), near(b)) for (a, b), n in edges.items() if n > 2],
        "empty": [f for f in shape.f if (shape.v[f[1]] - shape.v[f[0]]).cross(shape.v[f[2]] - shape.v[f[0]]).length < 1e-5],
    }


def planar(face):
    a = face.verts[0].co
    return all(abs((v.co - a).dot(face.normal)) < 1e-4 for v in face.verts)


def oval(z, rx, ry, x=0.0, y=0.0, n=8, turn=0.5):
    """Ring of n points; `turn` = 0.5 puts a flat side in front."""
    return [Vector((x + rx * math.sin(2 * math.pi * (i + turn) / n), y - ry * math.cos(2 * math.pi * (i + turn) / n), z)) for i in range(n)]


def halves(z, half):
    """Ring from its right half, front to back: the other half is its mirror image."""
    right = [Vector((x, y, z)) for x, y in half]
    return right + [Vector((-p.x, p.y, z)) for p in right[-2:0:-1]]


# ---------------------------------------------------------------- the character


class Character:
    def __init__(self, name, collection):
        self.name, self.col = name, collection
        self.joints, self.rest = {}, {}
        self.scale = 1.0
        self.faces = {"open": [], "closed": [], "happy": [], "smile": [], "talk": []}
        self.props = {}
        self.joint("root", None, (0, 0, 0))
        self.joint("hips", "root", (0, 0, HIP_Z))
        self.joint("chest", "hips", (0, 0, 0.35))
        self.joint("head", "chest", (0, 0.02, 1.12))
        for s, k in ((1, "L"), (-1, "R")):
            self.joint("arm" + k, "chest", (s * 0.56, 0.0, 0.84))
            self.joint("fore" + k, "arm" + k, (0, 0, -UPPER))
            self.joint("hand" + k, "fore" + k, (0, 0, -FORE + 0.12))
            self.joint("thigh" + k, "hips", (s * 0.29, 0, 0.0))
            self.joint("shin" + k, "thigh" + k, (0, 0, -THIGH))
            self.joint("foot" + k, "shin" + k, (0, 0, -SHIN))

    def joint(self, name, parent, at):
        e = bpy.data.objects.new(f"{self.name} {name}", None)
        e.empty_display_size = 0.12
        e.rotation_mode = "QUATERNION"
        self.col.objects.link(e)
        if parent:
            e.parent = self.joints[parent]
        e.location = at
        self.joints[name], self.rest[name] = e, Vector(at)
        return e

    def part(self, joint, shape, name=None):
        return shape.build(f"{self.name} {name or joint}", self.joints[joint], self.col)

    def both(self, joint, shape, name=None):
        """The same part on both sides, given for the one at x > 0."""
        self.part(joint + "L", shape, name and name + " L")
        self.part(joint + "R", shape.mirrored(), name and name + " R")

    # ---- what is drawn on the face

    def surface(self, obj):
        bm = bmesh.new()
        bm.from_mesh(obj.data)
        self.skin = BVHTree.FromBMesh(bm)
        bm.free()

    def draw(self, polygon, color, lift, state=None):
        """A flat drawing in (x, z), laid on the front of the head."""
        bm = bmesh.new()
        vs = [bm.verts.new((x, 0, z)) for x, z in polygon]
        bm.faces.new(vs)
        bmesh.ops.triangulate(bm, faces=bm.faces[:])
        for _ in range(3):
            long = [e for e in bm.edges if e.calc_length() > 0.09]
            if not long:
                break
            bmesh.ops.subdivide_edges(bm, edges=long, cuts=1)
            bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 3])
        for v in bm.verts:
            hit, normal, _, _ = self.skin.ray_cast(Vector((v.co.x, -6, v.co.z)), Vector((0, 1, 0)))
            v.co = (hit + normal * lift * 0.4 + Vector((0, -lift, 0))) if hit else Vector((v.co.x, -0.6, v.co.z))
        for f in bm.faces:
            if f.normal.y > 0:
                f.normal_flip()
        mesh = bpy.data.meshes.new("face")
        bm.to_mesh(mesh)
        bm.free()
        mesh.materials.append(flat(color))
        o = bpy.data.objects.new(f"{self.name} face {state or ''}".strip(), mesh)
        o.visible_shadow = False
        self.col.objects.link(o)
        o.parent = self.joints["head"]
        if state:
            self.faces[state].append(o)
        return o

    def eyes(self, x, z, w, h, iris, liner="#1d1a33", tilt=0.0, pupil=(0.44, 0.74), lash=1.0, white=None):
        dark, mid, light = iris
        for s in (1, -1):
            def at(points, flip=True):
                out = []
                for px_, pz in points:
                    pz += tilt * px_
                    out.append((s * (x + px_ * w) if flip else s * x + px_ * w, z + pz * h))
                return out if s == 1 or not flip else out[::-1]

            ball = [(-0.72, 0.58), (-0.2, 0.95), (0.55, 0.92), (0.98, 0.5), (0.9, -0.4), (0.35, -0.95), (-0.35, -0.92), (-0.82, -0.3)]
            self.draw(at(ball), mid, 0.012, "open")
            self.draw(at([(-0.72, 0.58), (-0.2, 0.95), (0.55, 0.92), (0.98, 0.5), (0.95, 0.12), (0.2, 0.34), (-0.78, 0.1)]), dark, 0.017, "open")
            self.draw(at([(0.35, -0.95), (-0.35, -0.92), (-0.72, -0.45), (0.05, -0.3), (0.86, -0.5)]), light, 0.017, "open")
            a, b = pupil
            self.draw(at([(a * math.sin(t), b * math.cos(t) - 0.02) for t in (math.radians(22.5 + 45 * i) for i in range(8))]), "#120f22", 0.023, "open")
            self.draw(at([(-0.42, 0.16), (-0.36, 0.62), (0.02, 0.66), (-0.04, 0.2)], False), "#ffffff", 0.030, "open")
            self.draw(at([(0.14, -0.52), (0.16, -0.3), (0.36, -0.32), (0.32, -0.54)], False), "#ffffff", 0.030, "open")
            self.draw(at([(-0.98, 0.42), (-0.74, 0.56), (-0.2, 0.92), (0.55, 0.88), (0.98, 0.42), (1.12, 0.62), (1.12 + 0.32 * lash, 0.92), (0.95, 1.02), (0.6, 1.22), (-0.3, 1.24), (-0.86, 0.86)]), liner, 0.034, "open")
            arc = [(math.sin(t), math.cos(t)) for t in (math.radians(-70 + 28 * i) for i in range(6))]
            self.draw(at([(px_ * 0.95, -0.55 * pz + 0.3) for px_, pz in arc] + [(px_ * 1.08, -0.85 * pz + 0.3) for px_, pz in arc[::-1]]), liner, 0.03, "closed")
            self.draw(at([(px_ * 1.05, 0.95 * pz - 0.45) for px_, pz in arc] + [(px_ * 0.85, 0.6 * pz - 0.45) for px_, pz in arc[::-1]]), liner, 0.03, "happy")

    def mouth(self, z, w, color="#4a4168", tongue="#ff7f9a"):
        t = 0.035
        up = [(-w, z + 0.09), (-w * 0.5, z), (0, z + 0.07), (w * 0.5, z), (w, z + 0.09)]
        self.draw(up + [(x, y - t * 1.6) for x, y in up[::-1]], color, 0.02, "smile")
        self.draw([(-w * 0.8, z + 0.06), (w * 0.8, z + 0.06), (w * 0.55, z - 0.16), (0, z - 0.22), (-w * 0.55, z - 0.16)], "#3b1530", 0.02, "talk")
        self.draw([(-w * 0.42, z - 0.1), (w * 0.42, z - 0.1), (0, z - 0.21)], tongue, 0.026, "talk")

    def on(self, x, z, out=0.0):
        """Point of the last surface looked at, seen from the front."""
        hit, normal, _, _ = self.skin.ray_cast(Vector((x, -6, z)), Vector((0, 1, 0)))
        return hit + normal * out

    # ---- posing

    def reset(self):
        for n, e in self.joints.items():
            e.location = self.rest[n]
            e.rotation_quaternion = (1, 0, 0, 0)
            e.scale = (1, 1, 1)
        self.joints["root"].scale = (self.scale,) * 3
        self.look("open", "smile")
        self.hold(None)

    def look(self, eyes, mouth="smile"):
        for state, objs in self.faces.items():
            for o in objs:
                o.scale = (1, 1, 1) if state in (eyes, mouth) else (0, 0, 0)

    def hold(self, prop):
        for n, e in self.props.items():
            e.scale = (1, 1, 1) if n == prop else (0, 0, 0)

    def turn(self, joint, x=0.0, y=0.0, z=0.0):
        """Degrees. Forward is x < 0 for what hangs, x > 0 for what stands (head, chest)."""
        self.joints[joint].rotation_quaternion = (Matrix.Rotation(math.radians(z), 3, "Z") @ Matrix.Rotation(math.radians(y), 3, "Y") @ Matrix.Rotation(math.radians(x), 3, "X")).to_quaternion()

    def reach(self, k, target, pole=(0.6, 0.5, -0.6)):
        """Bends an arm so that its hand gets to `target`, in the space of the chest."""
        s = 1 if k == "L" else -1
        a, b = UPPER, FORE
        start, end = self.rest["arm" + k], Vector(target)
        line = end - start
        d = min(max(line.length, 0.25), a + b - 0.01)
        way = line.normalized()
        pole = Vector((pole[0] * s, pole[1], pole[2]))
        out = (pole - way * pole.dot(way)).normalized()
        along = (a * a - b * b + d * d) / (2 * d)
        elbow = start + way * along + out * math.sqrt(max(a * a - along * along, 0))
        end = start + way * d
        up, fore = (elbow - start).normalized(), (end - elbow).normalized()
        zl = -up
        side = fore - zl * fore.dot(zl)
        yl = -side.normalized() if side.length > 1e-4 else out
        xl = yl.cross(zl)
        self.joints["arm" + k].rotation_quaternion = Matrix((xl, yl, zl)).transposed().to_quaternion()
        self.turn("fore" + k, x=-math.degrees(up.angle(fore, 0)))

    def sit(self, spread=20, lift=0.0):
        self.joints["hips"].location.z = 0.33 + lift
        for s, k in ((1, "L"), (-1, "R")):
            self.turn("thigh" + k, x=-88, z=s * spread)
            self.turn("shin" + k, x=6)
            self.turn("foot" + k, x=0)

    def ground(self):
        """Feet on the floor: the hips go up or down as the legs require."""
        bpy.context.view_layer.update()
        low = min((o.matrix_world @ v.co).z for k in "LR" for o in self.joints["foot" + k].children if o.type == "MESH" for v in o.data.vertices)
        self.joints["hips"].location.z -= low / self.scale


# ---------------------------------------------------------------- the scene


def scene(width, height, samples=24):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = "BLENDER_EEVEE"
    s.eevee.taa_render_samples = samples
    s.render.resolution_x, s.render.resolution_y = width, height
    s.render.film_transparent = True
    s.render.image_settings.file_format = "PNG"
    s.render.image_settings.color_mode = "RGBA"
    s.view_settings.view_transform = "Standard"
    s.view_settings.look = "None"
    s.render.dither_intensity = 0
    w = bpy.data.worlds.new("world")
    s.world = w
    w.use_nodes = True
    for n in w.node_tree.nodes:
        if n.type == "BACKGROUND":
            n.inputs["Color"].default_value = (0, 0, 0, 1)
            n.inputs["Strength"].default_value = 0
    sun = bpy.data.lights.new("sun", "SUN")
    sun.energy, sun.angle = math.pi, 0.0
    sun.shadow_filter_radius = 0.0
    sun.shadow_maximum_resolution = 0.0005
    o = bpy.data.objects.new("sun", sun)
    o.rotation_mode = "QUATERNION"
    o.rotation_quaternion = SUN.to_track_quat("Z", "Y")
    s.collection.objects.link(o)
    return s


def camera(s, tall, center, pitch=6.0):
    """Orthographic, `tall` units from top to bottom, aimed at `center`."""
    cam = bpy.data.cameras.new("camera")
    cam.type = "ORTHO"
    ratio = s.render.resolution_x / s.render.resolution_y
    cam.ortho_scale = tall * max(ratio, 1.0)
    o = bpy.data.objects.new("camera", cam)
    a = math.radians(pitch)
    c = Vector(center)
    o.location = c + Vector((0, -30 * math.cos(a), 30 * math.sin(a)))
    o.rotation_euler = (math.pi / 2 - a, 0, 0)
    s.collection.objects.link(o)
    s.camera = o
    return o


def shoot(s, path, fine=4, tones=None):
    """Rays give exact shadows; the four tones are then picked per pixel, and the picture reduced.

    `tones`: one per face instead, for pictures that follow each other (see tones.py)."""
    import numpy as np
    import OpenImageIO as oiio

    s.render.engine = "CYCLES"
    c = s.cycles
    c.samples, c.use_adaptive_sampling, c.use_denoising, c.max_bounces = 1, False, False, 0
    c.pixel_filter_type, c.filter_width = "BOX", 0.01
    layer = s.view_layers[0]
    for word in ("number",) if tones is None else ("number", "face"):
        if word not in [a.name for a in layer.aovs]:
            a = layer.aovs.add()
            a.name, a.type = word, "VALUE"
    keep = (s.render.resolution_percentage, s.render.image_settings.file_format)
    s.render.resolution_percentage = 100 * fine
    settings = s.render.image_settings
    if hasattr(settings, "media_type"):
        settings.media_type = "MULTI_LAYER_IMAGE"
    settings.file_format = "OPEN_EXR_MULTILAYER"
    settings.color_depth = "32"
    raw = path + ".exr"
    s.render.filepath = raw
    bpy.ops.render.render(write_still=True)
    # One part per pass, or all in the same: both happen.
    found, parts, at = {}, oiio.ImageBuf(raw).nsubimages, 0
    for at in range(parts):
        buf = oiio.ImageBuf(raw, at, 0)
        px = buf.get_pixels(oiio.FLOAT)
        part = buf.spec().get_string_attribute("name")
        for i, n in enumerate(buf.spec().channelnames):
            found[part + "/" + n] = px[:, :, i]
    def pick(word, end):
        for n in found:
            if word in n and n.endswith(end):
                return found[n]
        raise KeyError(f"{word} {end}: {list(found)}")
    light, alpha = pick("Combined", "R"), pick("Combined", "A") > 0.5
    num = np.rint(next(v for n, v in found.items() if "number" in n)).astype(int)
    table = np.array([[[int(h.lstrip("#")[i : i + 2], 16) / 255 for i in (0, 2, 4)] for h in t] for t in TONES], dtype=np.float32)
    num = np.clip(num, 0, len(TONES) - 1)
    dark = None
    if tones is None:
        rgb = table[num, np.digitize(light, STEPS)] * alpha[..., None]
    else:
        face = np.clip(np.rint(next(v for n, v in found.items() if "face" in n)).astype(int), 0, len(tones) - 1)
        full = tones[face]
        tone = np.where(light > 0.01, full, 0)
        low = np.floor(tone).astype(int)
        part = (tone - low)[..., None]
        rgb = (table[num, low] * (1 - part) + table[num, np.minimum(low + 1, 3)] * part) * alpha[..., None]
        # How much of every face is seen, and is in a shadow: to look for shadows that blink.
        dark = np.stack([np.bincount(face[m], minlength=len(tones)) for m in (alpha, alpha & (light <= 0.01) & (full > 0.3))])
    h, w = alpha.shape
    down = lambda a: a.reshape(h // fine, fine, w // fine, fine, -1).mean((1, 3))
    rgb, a = down(rgb), down(alpha.astype(np.float32))
    out = np.concatenate([np.where(a > 0, rgb / np.maximum(a, 1e-6), 0), a], 2)
    spec = oiio.ImageSpec(w // fine, h // fine, 4, oiio.UINT8)
    spec.alpha_channel = 3
    spec.attribute("oiio:UnassociatedAlpha", 1)
    o = oiio.ImageOutput.create(path)
    o.open(path, spec)
    o.write_image((out * 255 + 0.5).astype(np.uint8))
    o.close()
    os.remove(raw)
    s.render.resolution_percentage = keep[0]
    return dark
