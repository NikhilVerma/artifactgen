"""Checks the installed add-on without a window, then renders a small scene if you name a picture.
   blender -b --python integrations/blender/test_addon.py -- path/to/artifactgen picture.png sky.hdr"""
import math, sys
import bpy
prog, picture, sky = (sys.argv[sys.argv.index("--") + 1:] + [None, None])[:3]
mod = next(k for k in bpy.context.preferences.addons.keys() if k.endswith("artifactgen"))
bpy.context.preferences.addons[mod].preferences.program = prog
for o in list(bpy.data.objects): bpy.data.objects.remove(o)
sc = bpy.context.scene; s = sc.artifactgen
def make(at=(0, 0, 0), **k):
    before = set(bpy.data.objects); sc.cursor.location = at
    for n, v in k.items(): setattr(s, n, v)
    assert bpy.ops.artifactgen.make() == {"FINISHED"}
    new = [o for o in bpy.data.objects if o not in before and o.type == "MESH"]
    assert new and all(o.data.materials and o.data.uv_layers for o in new)
    return new
ground = make(what="ground", seed=3, texture="2048")[0]
rock = make(what="rock", kind="Granite", size=(1.2, 1.0, 0.8), seed=7, moss=0.35, lichen=0.5)[0]
d = rock.dimensions
assert all(abs(a - b) < 0.05 for a, b in zip(d, (1.2, 1.0, 0.8))), f"wrong size {tuple(d)}"
rock.location.z -= 0.08
plants = {n: make(what="plant", species=n, variants=4, seed=2) for n in ("Clover", "Fern", "Meadow")}
fungi = make(what="plant", species="Mushroom", fungus="FlyAgaric", variants=3, seed=5)
gate = make(what="build", thing="Castle gate", texture="512", seed=2)
assert {"wall", "ivy_leaves"} <= {o.name.split(".")[0] for o in gate}, [o.name for o in gate]
oak = make(what="build", thing="Oak", own_size=True, size=(5, 5, 6))
for m in {m for o in oak + plants["Clover"] for m in o.data.materials}:
    # Where light shines through a leaf, the empty part of its picture must stay clear.
    skin = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    for x in (n for n in m.node_tree.nodes if n.type == "MIX_SHADER"):
        assert not skin.inputs["Alpha"].is_linked or x.inputs[0].is_linked, f"{m.name} shows its cards"
top = max((o.matrix_world @ v.co).z for o in oak for v in o.data.vertices)
assert 5 < top < 7, f"the oak is {top} high"
bpy.ops.mesh.primitive_cube_add(size=1, location=(3, 4, 1)); mine = bpy.context.active_object; mine.scale = (2, 1, 3); mine.rotation_euler = (0, 0, 0.4); bpy.context.view_layer.update()
corners = [mine.matrix_world @ v.co for v in mine.data.vertices]
new = make(what="dress", material="Limestone blocks", texture="512")[0]
off = max(min((new.matrix_world @ v.co - c).length for c in corners) for v in new.data.vertices)
assert off < 1e-3 and mine.hide_render, f"the dressed mesh moved by {off}"
for o in gate + oak + [new, mine]: bpy.data.objects.remove(o)
s.own_size = False; s.what = "rock"; s.extra = "nonsense=1"
try:
    bpy.ops.artifactgen.make(); raise SystemExit("a wrong setting must fail")
except RuntimeError as e: assert "no setting called" in str(e), e
print("ADDON OK")
if not picture: raise SystemExit(0)
import random; random.seed(4)
def copies(src, n, near, far, size=(0.8, 1.2)):
    for i in range(n):
        a, r = random.uniform(0, 2 * math.pi), random.uniform(near, far)
        o = src[i % len(src)].copy(); o.location = (r * math.cos(a), r * math.sin(a), 0.0)
        o.rotation_mode = "XYZ"; o.rotation_euler = (0, 0, random.uniform(0, 6.28)); k = random.uniform(*size); o.scale = (k, k, k); sc.collection.objects.link(o)
for x in (-2, 0, 2):
    for y in (-2, 0, 2):
        if x or y: g = ground.copy(); g.location = (x, y, 0); sc.collection.objects.link(g)
copies(plants["Clover"], 260, 0.55, 1.9); copies(plants["Meadow"], 90, 0.7, 2.2); copies(plants["Fern"], 9, 0.75, 1.5)
for i, (x, y) in enumerate(((0.35, -0.78), (0.62, -0.7), (-0.42, -0.82))):
    fungi[i].location = (x, y, 0)
for v in plants.values():
    for o in v: o.hide_render = True
w = sc.world or bpy.data.worlds.new("w"); sc.world = w; w.use_nodes = True
e = w.node_tree.nodes.new("ShaderNodeTexEnvironment"); e.image = bpy.data.images.load(sky)
w.node_tree.links.new(e.outputs[0], next(n for n in w.node_tree.nodes if n.type == "BACKGROUND").inputs[0])
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); sc.collection.objects.link(cam); sc.camera = cam
cam.location = (0.9, -2.5, 0.75); cam.data.lens = 42
t = bpy.data.objects.new("t", None); sc.collection.objects.link(t); t.location = (0, 0, 0.27)
c = cam.constraints.new("TRACK_TO"); c.target = t
sc.render.engine = "CYCLES"; sc.cycles.samples = 96; sc.cycles.use_denoising = True
try:
    p = bpy.context.preferences.addons["cycles"].preferences; p.compute_device_type = "METAL"; p.get_devices(); [setattr(x, "use", True) for x in p.devices]; sc.cycles.device = "GPU"
except Exception as x: print("no GPU:", x)
sc.render.resolution_x, sc.render.resolution_y = 1440, 900; sc.render.filepath = picture; bpy.ops.render.render(write_still=True)
