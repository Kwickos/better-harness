"""One character in motion: blender -b -P play.py -- name out what [action] [angle] [frames] [fine]

what: `rest` (still looks like the model), `test` (nothing goes through anything, all actions),
      `shots` (pictures of an action), `save` (the .blend with its actions).
frames: `0,6,12` or `0:60:2`."""
import importlib
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from wear import *  # noqa: E402,F403
from rig import Rig  # noqa: E402

args = sys.argv[sys.argv.index("--") + 1 :]
name, out, what = args[:3]
W, H, UNIT = 660, 1160, 1040 / 6.95
if what == "rest":
    W = 620
module = importlib.import_module(name)
s = scene(W // 2 if what == "shots" else W, H // 2 if what == "shots" else H)
col = bpy.data.collections.new(name)
s.collection.children.link(col)
c = module.build(col)
c.reset()
groups = [[f"{name} {p}" for p in g] for g in c.own]
rig = Rig(c)
tall = H / UNIT
middle = 3.22 + (tall - 6.95) / 2


def view(angle, shift=0.0):
    rig.o.rotation_euler.z = math.radians(angle)
    s.camera.location.x = shift


def frames(text, count):
    if text == "ends":
        return sorted({f for f in range(count) if f < 6 or f >= count - 6})
    if ":" in text:
        a, b, step = (int(x) if x else d for x, d in zip(text.split(":"), (0, count, 1)))
        return range(a, min(b, count), step)
    return [int(x) for x in text.split(",")]


if what == "rest":
    own_light(s, *groups)
    lens(s, tall, (0, 0, middle))
    rig.rested()
    for i, angle in enumerate((0, -30, -90, -205)):
        view(angle, getattr(module, "SHIFT", (0, 0, 0, -0.32))[i])
        shoot(s, f"{out}/{name}-{i}.png", int(args[3]) if len(args) > 3 else 4)
    print("CHECK", name, "triangles", sum(len(p.vertices) - 2 for o in col.objects if o.type == "MESH" for p in o.data.polygons), "bones", len(rig.order))
else:
    from bar import BACK, CLIPS, EDGE, FRONT, HIGH, LOW, UNIT as NEARER, WIDE, bar, laptop
    from moves import MOVES, desk
    from through import through

    # The clips over the bar have their own frame.
    perched = len(args) > 3 and set(args[3].split(",")) <= set(CLIPS) | {"bar"}
    ALL = CLIPS if perched else MOVES
    if perched:
        bar(rig)
        laptop(rig)
        # The tail is not drawn there: no light for it either.
        groups = [g for g in groups if f"{name} tail" not in g]
    else:
        desk(rig)
    if what == "test":
        for action in args[3].split(",") if len(args) > 3 and args[3] != "bar" else ALL:
            through(rig, action, *ALL[action], hidden=(lambda p: p.z < LOW or p.z < EDGE and p.y > BACK) if perched else None)
    elif what == "shots":
        own_light(s, *groups)
        if os.environ.get("NEAR"):
            # A close-up: height of the picture, then where it looks (in the space of the character).
            near, x, y, z = map(float, os.environ["NEAR"].split(","))
            r = math.radians(float(args[4]))
            lens(s, near, (x * math.cos(r) - y * math.sin(r), x * math.sin(r) + y * math.cos(r), z))
            s.render.resolution_x = s.render.resolution_y = 480
        elif perched:
            s.render.resolution_x, s.render.resolution_y = WIDE, HIGH
            lens(s, HIGH / NEARER, (0, 0, LOW + HIGH / NEARER / 2))
            from bpy_extras.object_utils import world_to_camera_view
            bpy.context.view_layer.update()
            print("CHECK the edge is at", round(HIGH * (1 - world_to_camera_view(s, s.camera, Vector((0, FRONT, EDGE))).y), 2))
        else:
            # The desk comes closer than the feet: a little more room under it.
            lens(s, tall * (1.06 if args[3] == "work" else 1), (0, 0, middle - 0.12))
        # Pictures that follow each other: no face may jump from one tone to another.
        steady = None
        if perched:
            from tones import plan
            view(float(args[4]), s.camera.location.x)
            steady = plan(rig, CLIPS, [o for o in s.objects if o.type == "MESH"])
        for action in ALL if args[3] == "bar" else args[3].split(","):
            count, pose = ALL[action]
            shade = []
            for f in frames(args[5], count):
                rig.apply(pose(rig, f / count))
                view(float(args[4]), s.camera.location.x)
                shade.append(shoot(s, f"{out}/{name}-{action}-{f:03d}.png", int(args[6]) if len(args) > 6 else 2, steady and steady[action][f]))
            if os.environ.get("SHADE"):
                import numpy as np
                np.save(f"{os.environ['SHADE']}/{name}-{action}.npy", np.stack(shade))
    elif what == "save":
        own_light(s, *groups)
        lens(s, tall, (0, 0, middle))
        rig.o.animation_data_create()
        s.render.fps = 25
        for action, (count, pose) in MOVES.items():
            rig.o.animation_data.action = a = bpy.data.actions.new(action)
            a.use_fake_user = True
            for f in range(count + 1):
                rig.apply(pose(rig, f / count % 1.0), f + 1)
            a.use_frame_range = True
            a.frame_start, a.frame_end = 1, count + 1
            a.use_cyclic = True
        rig.o.animation_data.action = bpy.data.actions["idle"]
        s.frame_start, s.frame_end = 1, MOVES["idle"][0]
        view(-30)
        s.render.engine = "BLENDER_EEVEE"
        bpy.ops.wm.save_as_mainfile(filepath=f"{out}/{name}.blend", compress=True)
