"""Write editable Blender scenes with unsliced geometry and preview materials."""
import math
import sys
from pathlib import Path

import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import blender_jets as jets
import blender_scenery as scenery


PALETTE = {
    0: ("Airframe", (.28, .34, .41)),
    1: ("Titanium", (.22, .17, .14)),
    2: ("Duct", (.009, .012, .018)),
    3: ("Glass", (.062, .083, .105)),
    5: ("Hull", (.32, .35, .39)),
    6: ("Deck", (.11, .13, .15)),
    7: ("White", (.82, .84, .83)),
    8: ("Steel", (.126, .145, .163)),
    9: ("Oxide", (.45, .05, .02)),
    10: ("Yellow", (.89, .54, .06)),
    11: ("Walls", (.51, .12, .08)),
    12: ("Trim", (.28, .32, .36)),
    13: ("Roof", (.086, .11, .14)),
    14: ("Fiberglass", (.73, .76, .79)),
    21: ("Corrugated steel", (.22, .26, .21)),
    22: ("Doors", (.092, .114, .124)),
    25: ("Seals", (.019, .024, .030)),
    26: ("Edges", (.115, .135, .155)),
    27: ("Navigation light", (.02, .72, .29)),
    28: ("Weatherboard", (.43,.07,.041)),
    29: ("Brick", (.35,.165,.085)),
    30: ("Glazing", (.043,.087,.115)),
    31: ("Shutters", (.097,.105,.113)),
    32: ("Concrete", (.32,.31,.292)),
    33: ("Asphalt", (.082,.083,.086)),
    34: ("Guardrail", (.38,.41,.42)),
    36: ("Bark", (.135, .083, .042)),
    37: ("Foliage", (.09, .16, .035)),
    35: ("Fascia", (.73,.72,.65)),
}


def finish(obj):
    mesh = obj.data
    tag = obj["material_id"]
    faces = [f.material_index if tag < 0 else tag for f in mesh.polygons]
    slots = sorted(set(faces))
    for k in slots:
        name, rgb = PALETTE[k]
        if k == jets.NAV and mesh.vertices[0].co.x < 0:
            name, rgb = "Port light", (.92, .025, .014)
        mat = bpy.data.materials.get(name)
        if mat is None:
            mat = bpy.data.materials.new(name)
            mat.diffuse_color = (*rgb, 1)
            mat.metallic = .85 if k == 1 else .27 if k == 3 else .09
            mat.roughness = .10 if k == 3 else .42
        mesh.materials.append(mat)
    for face, k in zip(mesh.polygons, faces):
        face.material_index = slots.index(k)

    # Move the origin to the actual hinge. Local axes stay in game coordinates.
    obj.rotation_euler.x = math.pi / 2
    if "pivot" in obj:
        pivot = Vector(obj["pivot"])
        for vert in mesh.vertices:
            vert.co -= pivot
        obj.location = obj.rotation_euler.to_matrix() @ pivot
        pitch, roll, yaw, brake = obj["degrees"]
        if "nozzle_deg" in obj and not (pitch or roll or yaw or brake):
            label = "Nozzle petal"
        elif "nozzle_deg" in obj:
            label = "TVC nozzle paddle"
        elif brake and not (pitch or roll or yaw) and abs(brake) < 42:
            label = "Airbrake"
        else:
            label = "Fin" if yaw else "Stabilator" if pitch else "Flaperon" if roll else "Swing wing"
            if pitch and roll and brake:
                label = "Elevon"
            if pitch and not roll:
                label = "Canard"
        obj.name = ("Port " if pivot.x < 0 else "Starboard " if pivot.x > 0 else "") + label
    else:
        obj.name = PALETTE[max(slots, key=faces.count)][0]
    mesh.name = obj.name


# The game stretches each unit building to match its plot. Use one typical
# instance in metres here, leaving the meshes and their bevel widths editable.
SIZES = {
    "box": (14, 11, 12), "house": (13, 7, 10), "mast": (155, 155, 155),
    "rotor": (75, 75, 75), "hangar": (52, 17, 38), "radar_panel": (11.5, 18, 3.8),
    "dormer": (15, 8, 11), "hip": (14, 6, 11), "barn": (22, 7, 10),
    "works": (38, 10, 26), "flats": (30, 12, 15), "shop": (22, 7, 14),
    "span": (40, 1, 12), "pier": (3.1, 8, 11), "tower": (14, 39, 14),
    "tanker": (2.6, 3.4, 8.8), "container": (12, 2.6, 2.5), "church": (39, 35, 28),
    "lookout": (9, 16, 9), "rowan": (6, 10, 6), "hedge": (12, 1.8, 1.8),
}


def save(name, output):
    for obj in list(bpy.context.scene.objects):
        if "material_id" in obj:
            finish(obj)
            obj.scale = SIZES.get(name, (1, 1, 1))
        else:
            # Discard only the temporary evaluated copies used for export.
            bpy.data.objects.remove(obj, do_unlink=True)
    bpy.context.view_layer.update()
    scene = bpy.context.scene
    points = [obj.matrix_world @ Vector(p) for obj in scene.objects for p in obj.bound_box]
    bounds = [(min(axis), max(axis)) for axis in zip(*points)]
    scene.name = name
    for area in bpy.context.screen.areas:
        if area.type == "VIEW_3D":
            space = area.spaces.active
            space.overlay.show_overlays = False
            space.shading.color_type = "MATERIAL"
            space.shading.show_cavity = True
            space.region_3d.view_distance = max(b-a for a, b in bounds) * 1.28
            space.region_3d.view_location = Vector([(a+b)/2 for a, b in bounds])
            space.region_3d.view_rotation = Vector((.74, 1, .61)).to_track_quat("Z", "Y")
    bpy.ops.wm.save_as_mainfile(filepath=str(output / (name + ".blend")), compress=True)


if __name__ == "__main__":
    directory, *selected = sys.argv[sys.argv.index("--") + 1:]
    output = Path(directory).resolve()
    output.mkdir(exist_ok=True, parents=True)
    props = ["carrier"] + [fn.__name__.removeprefix("build_") for fn in scenery.PROPS]
    for name in selected or jets.PLANES + props:
        if name in props:
            scenery.clear_scene()
            getattr(scenery, "build_" + name)()
        else:
            jets.PROCEDURAL_BUILDERS[name]()
        save(name, output)
