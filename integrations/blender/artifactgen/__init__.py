"""Makes rocks, soil, plants, walls, timber and trees with the artifactgen program and brings them into the scene."""
import json
import os
import shutil
import subprocess
import tempfile

import bpy
from bpy.props import BoolProperty, EnumProperty, FloatProperty, FloatVectorProperty, IntProperty, PointerProperty, StringProperty

NAMES = {"rocks": [], "plants": [], "presets": [], "things": [], "materials": []}
FUNGI = ["PennyBun", "FlyAgaric", "Chanterelle", "Bonnet", "SulphurTuft", "Parasol"]
CONES = ["Pine", "Spruce", "Larch"]


def program():
    """The artifactgen program: the one in the settings, else one next to this file, else the one on the PATH."""
    addon = bpy.context.preferences.addons.get(__package__)
    chosen = bpy.path.abspath(addon.preferences.program) if addon and addon.preferences.program else ""
    here = os.path.join(os.path.dirname(__file__), "artifactgen" + (".exe" if os.name == "nt" else ""))
    cargo = os.path.join(os.path.expanduser("~"), ".cargo", "bin", os.path.basename(here))
    for p in (chosen, here, shutil.which("artifactgen") or "", cargo):
        if p and os.path.isfile(p):
            return p
    return None


def hidden():
    # Without this Windows flashes a black console window.
    return {"creationflags": subprocess.CREATE_NO_WINDOW} if os.name == "nt" else {}


def names(kind):
    """What the program can make. Blender needs the list to stay alive, so it is kept here."""
    if not NAMES[kind] and program():
        try:
            out = subprocess.run([program(), "list", "--json"], capture_output=True, text=True, timeout=10, **hidden())
            for k, v in json.loads(out.stdout).items():
                NAMES[k] = [(n, n, "") for n in v]
        except (OSError, ValueError, subprocess.SubprocessError):
            pass
    return NAMES[kind] or [("NONE", "Program not found", "Set its path in the add-on settings")]


def forget(self, context):
    """Another program may make other things, so ask it again."""
    for k in NAMES:
        NAMES[k] = []


class Settings(bpy.types.PropertyGroup):
    what: EnumProperty(name="Make", items=[("rock", "Rock", ""), ("plant", "Plant", ""), ("ground", "Ground", ""), ("build", "Build", "Walls, timber, roof edges, trees, hedges, cliffs, roads"), ("dress", "Dress", "Puts stone, bark or plaster on the selected mesh. Its shape stays as it is")])
    seed: IntProperty(name="Seed", default=1, min=0, description="Another seed is another individual")
    kind: EnumProperty(name="Kind", items=lambda s, c: names("rocks"))
    size: FloatVectorProperty(name="Size", default=(1.2, 1.0, 0.8), min=0.03, max=40, subtype="XYZ_LENGTH", unit="LENGTH")
    texture: EnumProperty(name="Texture", items=[(n, n, "") for n in ("512", "1024", "2048", "4096")], default="2048")
    weathering: FloatProperty(name="Weathering", default=0.4, min=0, max=1, subtype="FACTOR")
    moss: FloatProperty(name="Moss", default=0.0, min=0, max=1, subtype="FACTOR")
    lichen: FloatProperty(name="Lichen", default=0.3, min=0, max=1, subtype="FACTOR")
    thing: EnumProperty(name="Name", items=lambda s, c: names("things"))
    own_size: BoolProperty(name="Own size", default=False, description="Off uses the size it comes with")
    material: EnumProperty(name="Material", items=lambda s, c: names("materials"))
    species: EnumProperty(name="Species", items=lambda s, c: names("plants"))
    fungus: EnumProperty(name="Mushroom", items=[(n, n, "") for n in FUNGI])
    cone: EnumProperty(name="Cone", items=[(n, n, "") for n in CONES])
    variants: IntProperty(name="Variants", default=4, min=1, max=32)
    dryness: FloatProperty(name="Dryness", default=0.25, min=0, max=1, subtype="FACTOR")
    damage: FloatProperty(name="Damage", default=0.3, min=0, max=1, subtype="FACTOR")
    organic: FloatProperty(name="Organic", default=0.55, min=0, max=1, subtype="FACTOR", description="Black leaf mould at 1, pale soil at 0")
    stones: FloatProperty(name="Stones", default=0.35, min=0, max=1, subtype="FACTOR")
    extra: StringProperty(name="More", description="Any other settings, like: cavernous=0.5 veins=0.2. See 'artifactgen knobs rock'")
    busy: BoolProperty(options={"HIDDEN", "SKIP_SAVE"})


def command(s, out):
    c = [program(), s.what]
    more = {}
    if s.what == "rock":
        # Blender has Z up, the program Y.
        c += [s.kind, "--size", f"{s.size[0]},{s.size[2]},{s.size[1]}", "--texture", s.texture]
        more = {"weathering": s.weathering, "moss": s.moss, "lichen": s.lichen}
    elif s.what == "plant":
        c += [s.species, "--variants", str(s.variants), "--spread"]
        more = {"dryness": s.dryness, "damage": s.damage}
        if s.species == "Mushroom":
            more["fungus"] = s.fungus
        if s.species == "Cones":
            more["cone"] = s.cone
    elif s.what == "build":
        c += [s.thing, "--texture", s.texture]
        if s.own_size:
            c += ["--size", f"{s.size[0]},{s.size[2]},{s.size[1]}"]
    elif s.what == "dress":
        c += [os.path.join(os.path.dirname(out), "mine.obj"), "--material", s.material, "--texture", s.texture]
        more = {"growth.moss": s.moss}
    else:
        c += ["--texture", s.texture]
        more = {"organic": s.organic, "stones": s.stones}
    c += ["--seed", str(s.seed), "--out", out]
    for k, v in more.items():
        c += ["--set", f"{k}={v}"]
    for kv in s.extra.split():
        c += ["--set", kv]
    return c


def let_light_through(mat):
    """Leaves glow when lit from behind. GLB cannot say so, so add it here."""
    t = mat.node_tree
    out = next((n for n in t.nodes if n.type == "OUTPUT_MATERIAL"), None)
    skin = next((n for n in t.nodes if n.type == "BSDF_PRINCIPLED"), None)
    if not out or not skin or not skin.inputs["Base Color"].is_linked:
        return
    glow, mix = t.nodes.new("ShaderNodeBsdfTranslucent"), t.nodes.new("ShaderNodeMixShader")
    mix.inputs[0].default_value = 0.35
    t.links.new(skin.inputs["Base Color"].links[0].from_socket, glow.inputs["Color"])
    t.links.new(skin.outputs[0], mix.inputs[1])
    t.links.new(glow.outputs[0], mix.inputs[2])
    if skin.inputs["Alpha"].is_linked:
        # Only the leaf glows. Without this the empty part of its picture shows as a grey square.
        part = t.nodes.new("ShaderNodeMath")
        part.operation = "MULTIPLY"
        part.inputs[1].default_value = 0.35
        t.links.new(skin.inputs["Alpha"].links[0].from_socket, part.inputs[0])
        t.links.new(part.outputs[0], mix.inputs[0])
    t.links.new(mix.outputs[0], out.inputs["Surface"])


SOLID = {"Mushroom", "Cones", "Twigs", "Gravel"}


def write_mesh(context, ob, path):
    """The mesh as it looks with its modifiers, in metres where it stands, as triangles. Blender has Z up, the program Y."""
    seen = ob.evaluated_get(context.evaluated_depsgraph_get())
    m = seen.to_mesh()
    m.calc_loop_triangles()
    flip = ob.matrix_world.determinant() < 0
    with open(path, "w", encoding="ascii") as f:
        for v in m.vertices:
            p = ob.matrix_world @ v.co
            f.write(f"v {p.x:.6f} {p.z:.6f} {-p.y:.6f}\n")
        for t in m.loop_triangles:
            a, b, c = (i + 1 for i in t.vertices)
            f.write(f"f {a} {c} {b}\n" if flip else f"f {a} {b} {c}\n")
    seen.to_mesh_clear()


def bring_in(context, path, leafy, here=False):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=path)
    new = [o for o in bpy.data.objects if o not in before]
    for o in new:
        if not here and o.parent is None:
            o.location += context.scene.cursor.location
    if leafy:
        for m in {m for o in new if o.type == "MESH" and leafy(o.name) for m in o.data.materials}:
            let_light_through(m)
    return new


class ARTIFACTGEN_OT_make(bpy.types.Operator):
    bl_idname = "artifactgen.make"
    bl_label = "Make"
    bl_description = "Make it and place it at the 3D cursor"
    bl_options = {"REGISTER", "UNDO"}

    @classmethod
    def poll(cls, context):
        return not context.scene.artifactgen.busy

    def start(self, context):
        s = context.scene.artifactgen
        if not program():
            self.report({"ERROR"}, "Cannot find the artifactgen program. Set its path in the add-on settings")
            return False
        ob = context.active_object
        if s.what == "dress" and (ob is None or ob.type != "MESH" or not ob.data.polygons):
            self.report({"ERROR"}, "Select the mesh you want to dress first")
            return False
        self.dir = tempfile.mkdtemp(prefix="artifactgen_")
        self.out = os.path.join(self.dir, "made.glb")
        if s.what == "plant":
            self.leafy = (lambda name: True) if s.species not in SOLID else None
        else:
            self.leafy = (lambda name: name.split(".")[0] in {"leaves", "hedge", "reeds", "ivy_leaves"}) if s.what == "build" else None
        self.mine = ob if s.what == "dress" else None
        if self.mine:
            write_mesh(context, ob, os.path.join(self.dir, "mine.obj"))
        self.log = open(os.path.join(self.dir, "log.txt"), "w+", encoding="utf-8", errors="replace")
        self.job = subprocess.Popen(command(s, self.out), stdout=self.log, stderr=self.log, **hidden())
        return True

    def finish(self, context):
        try:
            if self.job.returncode != 0:
                self.log.seek(0)
                self.report({"ERROR"}, self.log.read().strip() or "artifactgen stopped without a reason")
                return {"CANCELLED"}
            new = bring_in(context, self.out, self.leafy, self.mine is not None)
            if self.mine:
                # The dressed copy takes its place. Yours is only hidden.
                self.mine.hide_set(True)
                self.mine.hide_render = True
            self.report({"INFO"}, f"Made {len(new)} objects")
            return {"FINISHED"}
        finally:
            self.log.close()
            shutil.rmtree(self.dir, ignore_errors=True)

    def execute(self, context):
        if not self.start(context):
            return {"CANCELLED"}
        self.job.wait()
        return self.finish(context)

    def invoke(self, context, event):
        # The bake runs beside Blender, so the window stays alive.
        if not self.start(context):
            return {"CANCELLED"}
        context.scene.artifactgen.busy = True
        context.window.cursor_set("WAIT")
        self.timer = context.window_manager.event_timer_add(0.2, window=context.window)
        context.window_manager.modal_handler_add(self)
        return {"RUNNING_MODAL"}

    def modal(self, context, event):
        if event.type == "ESC":
            self.job.kill()
        if event.type not in {"TIMER", "ESC"} or self.job.poll() is None:
            return {"PASS_THROUGH"}
        context.window_manager.event_timer_remove(self.timer)
        context.window.cursor_set("DEFAULT")
        context.scene.artifactgen.busy = False
        return self.finish(context)


class ARTIFACTGEN_PT_panel(bpy.types.Panel):
    bl_label = "Artifactgen"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "Artifactgen"

    def draw(self, context):
        s, box = context.scene.artifactgen, self.layout
        box.use_property_split = True
        if not program():
            box.label(text="Program not found", icon="ERROR")
            box.operator("preferences.addon_show", text="Open settings").module = __package__
            return
        box.row().prop(s, "what", expand=True)
        rows = {"rock": ["kind", "size", "weathering", "moss", "lichen", "texture"], "ground": ["organic", "stones", "texture"], "build": ["thing", "own_size"] + (["size"] if s.own_size else []) + ["texture"], "dress": ["material", "moss", "texture"]}.get(s.what)
        if rows is None:
            rows = ["species"] + {"Mushroom": ["fungus"], "Cones": ["cone"]}.get(s.species, []) + ["variants", "dryness", "damage"]
        for r in rows + ["seed", "extra"]:
            box.prop(s, r)
        box.operator("artifactgen.make", text="Working, Esc stops it" if s.busy else "Make", icon="MESH_ICOSPHERE")


class ArtifactgenPreferences(bpy.types.AddonPreferences):
    bl_idname = __package__
    program: StringProperty(name="artifactgen program", subtype="FILE_PATH", update=forget)

    def draw(self, context):
        self.layout.prop(self, "program")
        self.layout.label(text=f"Using: {program() or 'nothing found'}")


CLASSES = (Settings, ArtifactgenPreferences, ARTIFACTGEN_OT_make, ARTIFACTGEN_PT_panel)


def register():
    for c in CLASSES:
        bpy.utils.register_class(c)
    bpy.types.Scene.artifactgen = PointerProperty(type=Settings)


def unregister():
    del bpy.types.Scene.artifactgen
    for c in reversed(CLASSES):
        bpy.utils.unregister_class(c)
