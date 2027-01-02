"""Build the KC-46 / KC-135 style aerial refueling tanker in Blender.

Run with:
    blender --background --factory-startup --python-exit-code 1 \
        --python tools/blender_air_tanker.py -- blender/air_tanker.blend assets/air_tanker.bin

Game coordinate convention: +X right, +Y up, -Z forward (nose at -Z, tail & boom at +Z).
"""
import math
import struct
import sys
from pathlib import Path

import bpy
import bmesh
import numpy as np
from mathutils import Matrix, Vector

# Material IDs matching client/src/gfx/wgsl/model.wgsl
BLACK = 2
GLASS = 3
HULL_GRAY = 5
WHITE = 7
DARK_GRAY = 8
DARK_RED = 9
YELLOW = 10

DTYPE = np.dtype([
    ("p", "<i2", 3), ("m", "<i2"), ("n", "i1", 4),
    ("hinge", "<i2", 4), ("axis", "i1", 4), ("moves", "i1", 4),
])

MAT_COLORS = {
    BLACK: ("Tanker_Black", (0.04, 0.04, 0.05, 1.0)),
    GLASS: ("Tanker_Glass", (0.06, 0.14, 0.22, 1.0)),
    HULL_GRAY: ("Tanker_HullGray", (0.58, 0.61, 0.65, 1.0)),
    WHITE: ("Tanker_White", (0.90, 0.91, 0.93, 1.0)),
    DARK_GRAY: ("Tanker_DarkGray", (0.26, 0.28, 0.31, 1.0)),
    DARK_RED: ("Tanker_RedStripe", (0.76, 0.12, 0.10, 1.0)),
    YELLOW: ("Tanker_YellowTip", (0.95, 0.76, 0.12, 1.0)),
}


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def get_blender_material(mat_id):
    name, rgba = MAT_COLORS[mat_id]
    mat = bpy.data.materials.get(name)
    if mat is None:
        mat = bpy.data.materials.new(name=name)
        mat.use_nodes = True
        bsdf = mat.node_tree.nodes.get("Principled BSDF")
        if bsdf is not None:
            bsdf.inputs["Base Color"].default_value = rgba
            bsdf.inputs["Roughness"].default_value = 0.2 if mat_id == GLASS else 0.45
            bsdf.inputs["Metallic"].default_value = 0.35 if mat_id in (HULL_GRAY, DARK_GRAY) else 0.05
    return mat


def make_object(name, bm, mat_id, sharp_deg=38.0):
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)

    sharp_rad = math.radians(sharp_deg)
    for e in bm.edges:
        if len(e.link_faces) < 2 or e.calc_face_angle(0.0) >= sharp_rad:
            e.smooth = False
        else:
            e.smooth = True
    for f in bm.faces:
        f.smooth = True

    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()

    obj = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(obj)
    obj["material_id"] = mat_id
    obj.data.materials.append(get_blender_material(mat_id))
    return obj


def loft_rings(bm, rings, cap_start=True, cap_end=True):
    """Connect a sequence of equal-length 3D point rings into a closed lofted mesh."""
    vrings = []
    for ring in rings:
        vrings.append([bm.verts.new(p) for p in ring])
    n = len(vrings[0])
    for r0, r1 in zip(vrings[:-1], vrings[1:]):
        for i in range(n):
            j = (i + 1) % n
            bm.faces.new((r0[i], r0[j], r1[j], r1[i]))
    if cap_start and n >= 3:
        bm.faces.new(list(reversed(vrings[0])))
    if cap_end and n >= 3:
        bm.faces.new(vrings[-1])


def add_fuselage():
    """Cylindrical widebody tanker fuselage with tapered nose, upswept tail, and radome."""
    segs = 20
    # (z, y_center, rx, ry) from nose (-20.0) to tailcone (+19.5)
    stations = [
        (-20.0, -0.55, 0.08, 0.08),
        (-19.5, -0.50, 0.52, 0.48),
        (-18.6, -0.36, 1.05, 0.98),
        (-17.2, -0.14, 1.56, 1.50),
        (-15.2,  0.04, 1.92, 1.92),
        (-12.5,  0.10, 2.08, 2.12),
        ( -6.0,  0.10, 2.10, 2.14),
        (  6.5,  0.10, 2.10, 2.14),
        ( 11.0,  0.22, 1.88, 1.90),
        ( 14.8,  0.48, 1.38, 1.36),
        ( 17.8,  0.80, 0.72, 0.70),
        ( 19.6,  0.98, 0.24, 0.24),
    ]
    bm = bmesh.new()
    rings = []
    for z, yc, rx, ry in stations:
        ring = []
        for i in range(segs):
            a = 2.0 * math.pi * i / segs
            ring.append((math.cos(a) * rx, yc + math.sin(a) * ry, z))
        rings.append(ring)
    loft_rings(bm, rings)
    make_object("Fuselage", bm, HULL_GRAY)

    # Dark nose radome cap
    bm = bmesh.new()
    radome_stations = [
        (-20.15, -0.56, 0.05, 0.05),
        (-19.55, -0.50, 0.54, 0.50),
        (-18.85, -0.40, 0.96, 0.90),
    ]
    rings = []
    for z, yc, rx, ry in radome_stations:
        rings.append([(math.cos(2 * math.pi * i / 16) * rx, yc + math.sin(2 * math.pi * i / 16) * ry, z) for i in range(16)])
    loft_rings(bm, rings)
    make_object("Radome", bm, DARK_GRAY)

    # Flight-deck cockpit windshield band
    bm = bmesh.new()
    w_segs = 10
    r0, r1 = [], []
    for i in range(w_segs + 1):
        # Upper forward arc from -70 deg to +70 deg around +Y
        a = math.radians(-68.0 + 136.0 * i / w_segs)
        x0 = math.sin(a) * 1.48
        y0 = 0.58 + math.cos(a) * 0.72
        z0 = -17.35 + (1.0 - math.cos(a)) * 0.95
        x1 = math.sin(a) * 1.66
        y1 = 0.98 + math.cos(a) * 0.74
        z1 = -16.25 + (1.0 - math.cos(a)) * 0.95
        r0.append(bm.verts.new((x0, y0, z0)))
        r1.append(bm.verts.new((x1, y1, z1)))
    for i in range(w_segs):
        bm.faces.new((r0[i], r0[i + 1], r1[i + 1], r1[i]))
    # Extrude slightly inward for clean solid backing
    bmesh.ops.solidify(bm, geom=bm.faces[:], thickness=0.08)
    make_object("CockpitGlass", bm, GLASS, sharp_deg=25.0)

    # Dorsal satcom / refueling-director fairing + belly refueling alignment stripe
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0, matrix=Matrix.Translation((0.0, 2.22, -2.5)) @ Matrix.Diagonal((0.72, 0.36, 7.5, 1.0)))
    make_object("DorsalFairing", bm, WHITE)

    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0, matrix=Matrix.Translation((0.0, -2.04, 1.0)) @ Matrix.Diagonal((0.68, 0.10, 16.0, 1.0)))
    make_object("BellyStripe", bm, YELLOW)


def airfoil_ring(x, y, z_le, chord, thick):
    """12-point symmetric-cambered airfoil cross-section in the YZ plane at spanwise X."""
    pts = [
        (0.00,  0.00),
        (0.08,  0.42),
        (0.24,  0.60),
        (0.48,  0.52),
        (0.75,  0.28),
        (1.00,  0.00),
        (0.75, -0.18),
        (0.48, -0.34),
        (0.24, -0.40),
        (0.08, -0.30),
    ]
    return [(x, y + py * thick, z_le + px * chord) for px, py in pts]


def add_wings_and_tail():
    """Swept main wings with upturned winglets, swept horizontal tailplanes, and tall vertical fin."""
    # Main wings (left & right)
    for side in (-1.0, 1.0):
        bm = bmesh.new()
        sections = [
            ( 1.6, -0.55, -5.8, 7.4, 0.92),
            ( 6.8, -0.10, -2.2, 5.4, 0.68),
            (12.8,  0.42,  2.1, 3.6, 0.44),
            (19.6,  1.05,  7.0, 1.85, 0.24),
        ]
        rings = [airfoil_ring(side * x, y, zle, ch, th) for x, y, zle, ch, th in sections]
        if side < 0:
            rings = [list(reversed(r)) for r in rings]
        loft_rings(bm, rings)
        make_object(f"Wing_{'R' if side > 0 else 'L'}", bm, HULL_GRAY)

        # Upturned winglet at tip
        bm = bmesh.new()
        wl = [
            airfoil_ring(side * 19.55, 1.05, 7.0, 1.85, 0.22),
            airfoil_ring(side * 20.15, 2.75, 8.1, 0.95, 0.14),
        ]
        if side < 0:
            wl = [list(reversed(r)) for r in wl]
        loft_rings(bm, wl)
        make_object(f"Winglet_{'R' if side > 0 else 'L'}", bm, DARK_RED)

        # Horizontal stabilizer
        bm = bmesh.new()
        hstab = [
            airfoil_ring(side * 0.55, 0.92, 13.6, 4.0, 0.42),
            airfoil_ring(side * 7.60, 1.60, 17.8, 1.5, 0.18),
        ]
        if side < 0:
            hstab = [list(reversed(r)) for r in hstab]
        loft_rings(bm, hstab)
        make_object(f"HStab_{'R' if side > 0 else 'L'}", bm, HULL_GRAY)

    # Tall swept vertical tail fin
    bm = bmesh.new()
    fin_pts = [
        (0.00,  0.00), (0.12,  0.50), (0.38,  0.55), (0.75,  0.28),
        (1.00,  0.00), (0.75, -0.28), (0.38, -0.55), (0.12, -0.50),
    ]
    def fin_ring(y, z_le, chord, half_t):
        return [(px * half_t, y, z_le + pz * chord) for pz, px in fin_pts]
    loft_rings(bm, [
        fin_ring(1.35, 10.6, 7.4, 0.48),
        fin_ring(5.80, 14.5, 4.8, 0.34),
        fin_ring(10.2, 18.0, 2.4, 0.20),
    ])
    make_object("VerticalFin", bm, HULL_GRAY)

    # High-visibility red tail band near top of vertical fin
    bm = bmesh.new()
    loft_rings(bm, [
        fin_ring(8.20, 16.4, 3.45, 0.29),
        fin_ring(9.55, 17.45, 2.75, 0.24),
    ])
    make_object("TailStripe", bm, DARK_RED)


def add_engines():
    """Four underwing turbofan nacelles on swept pylons."""
    # (x_abs, y_wing, z_front, radius, length)
    specs = [
        ( 6.8, -0.10, -4.4, 0.96, 4.2),  # inboard
        (12.6,  0.40,  0.2, 0.86, 3.7),  # outboard
    ]
    segs = 14
    for side in (-1.0, 1.0):
        for idx, (xa, yw, zf, rad, length) in enumerate(specs):
            x = side * xa
            yc = yw - rad - 0.65
            # Engine pylon
            bm = bmesh.new()
            bmesh.ops.create_cube(
                bm, size=1.0,
                matrix=Matrix.Translation((x, yw - 0.45, zf + length * 0.55))
                @ Matrix.Diagonal((0.34, 1.15, length * 0.82, 1.0)),
            )
            make_object(f"Pylon_{idx}_{'R' if side > 0 else 'L'}", bm, DARK_GRAY)

            # Outer nacelle cowling
            bm = bmesh.new()
            nst = [
                (zf,                 rad * 0.86),
                (zf + length * 0.14, rad * 1.02),
                (zf + length * 0.68, rad * 0.98),
                (zf + length,        rad * 0.78),
            ]
            rings = [
                [(x + math.cos(2 * math.pi * i / segs) * r, yc + math.sin(2 * math.pi * i / segs) * r, z)
                 for i in range(segs)]
                for z, r in nst
            ]
            loft_rings(bm, rings)
            make_object(f"Nacelle_{idx}_{'R' if side > 0 else 'L'}", bm, HULL_GRAY)

            # Dark intake & exhaust core
            bm = bmesh.new()
            core = [
                (zf - 0.06,          rad * 0.72),
                (zf + length + 0.55, rad * 0.52),
            ]
            rings = [
                [(x + math.cos(2 * math.pi * i / 12) * r, yc + math.sin(2 * math.pi * i / 12) * r, z)
                 for i in range(12)]
                for z, r in core
            ]
            loft_rings(bm, rings)
            make_object(f"EngineCore_{idx}_{'R' if side > 0 else 'L'}", bm, BLACK)


def add_refueling_gear():
    """Rear flying refueling boom with ruddervators + wingtip hose-and-drogue pods."""
    # Main rigid refueling boom extending aft & down from tailcone
    p0 = Vector((0.0, -0.55, 14.5))
    p1 = Vector((0.0, -4.60, 23.0))
    p2 = Vector((0.0, -6.10, 26.2))
    boom_dir = (p2 - p0).normalized()
    up = Vector((0.0, 1.0, 0.0))
    right = boom_dir.cross(up).normalized()
    bup = right.cross(boom_dir).normalized()

    def tube(name, a, b, r0, r1, mat_id, segs=10):
        bm = bmesh.new()
        d = (b - a).normalized()
        rx = d.cross(Vector((0.0, 1.0, 0.0)))
        if rx.length < 1e-4:
            rx = d.cross(Vector((1.0, 0.0, 0.0)))
        rx.normalize()
        ry = rx.cross(d).normalized()
        ring0 = [a + (rx * math.cos(2 * math.pi * i / segs) + ry * math.sin(2 * math.pi * i / segs)) * r0 for i in range(segs)]
        ring1 = [b + (rx * math.cos(2 * math.pi * i / segs) + ry * math.sin(2 * math.pi * i / segs)) * r1 for i in range(segs)]
        loft_rings(bm, [ring0, ring1])
        make_object(name, bm, mat_id)

    # Outer boom sleeve + telescoping inner probe + glowing yellow nozzle tip
    tube("BoomSleeve", p0, p1, 0.34, 0.24, DARK_GRAY)
    tube("BoomProbe", p1, p2, 0.16, 0.13, WHITE)
    tube("BoomNozzle", p2, p2 + boom_dir * 0.9, 0.22, 0.14, YELLOW)

    # V-shaped ruddervator aerodynamic control fins on the boom
    fin_center = p0.lerp(p1, 0.78)
    for side in (-1.0, 1.0):
        bm = bmesh.new()
        ang = side * math.radians(38.0)
        span_vec = (right * side * math.cos(0.45) + bup * math.sin(0.45)).normalized()
        c0 = fin_center - boom_dir * 0.8
        c1 = fin_center + boom_dir * 0.9
        tip0 = c0 + span_vec * 2.2 + boom_dir * 0.55
        tip1 = c1 + span_vec * 2.2 + boom_dir * 0.25
        v = [
            bm.verts.new(c0 + bup * 0.08), bm.verts.new(c1 + bup * 0.08),
            bm.verts.new(tip1 + bup * 0.05), bm.verts.new(tip0 + bup * 0.05),
            bm.verts.new(c0 - bup * 0.08), bm.verts.new(c1 - bup * 0.08),
            bm.verts.new(tip1 - bup * 0.05), bm.verts.new(tip0 - bup * 0.05),
        ]
        bm.faces.new((v[0], v[1], v[2], v[3]))
        bm.faces.new((v[7], v[6], v[5], v[4]))
        for i in range(4):
            j = (i + 1) % 4
            bm.faces.new((v[i], v[j], v[4 + j], v[4 + i]))
        make_object(f"BoomFin_{'R' if side > 0 else 'L'}", bm, DARK_RED)

    # Wingtip hose-and-drogue refueling pods (WARPs) + trailing drogue baskets
    for side in (-1.0, 1.0):
        px = side * 16.6
        py = 0.25
        pz = 5.4
        tube(f"WarpPod_{'R' if side > 0 else 'L'}", Vector((px, py, pz - 1.8)), Vector((px, py, pz + 2.2)), 0.36, 0.32, DARK_RED, segs=10)
        hose_end = Vector((px, py - 2.4, pz + 10.5))
        tube(f"WarpHose_{'R' if side > 0 else 'L'}", Vector((px, py, pz + 2.1)), hose_end, 0.08, 0.07, DARK_GRAY, segs=8)
        tube(f"WarpDrogue_{'R' if side > 0 else 'L'}", hose_end, hose_end + Vector((0.0, -0.25, 1.1)), 0.14, 0.62, YELLOW, segs=10)


def extract_all():
    """Evaluate every mesh object in the scene into a single packed triangle buffer."""
    dg = bpy.context.evaluated_depsgraph_get()
    vs, ns, ms = [], [], []
    for obj in bpy.context.scene.objects:
        if obj.type != "MESH" or "material_id" not in obj:
            continue
        mat_id = int(obj["material_id"])
        eval_obj = obj.evaluated_get(dg)
        me = eval_obj.to_mesh()
        me.calc_loop_triangles()
        ntris = len(me.loop_triangles)
        if ntris == 0:
            eval_obj.to_mesh_clear()
            continue

        verts = np.empty(len(me.vertices) * 3, dtype=np.float32)
        me.vertices.foreach_get("co", verts)
        verts = verts.reshape(-1, 3)

        tri_loops = np.empty(ntris * 3, dtype=np.int32)
        me.loop_triangles.foreach_get("loops", tri_loops)
        loop_verts = np.empty(len(me.loops), dtype=np.int32)
        me.loops.foreach_get("vertex_index", loop_verts)
        cn = np.empty(len(me.loops) * 3, dtype=np.float32)
        me.corner_normals.foreach_get("vector", cn)
        cn = cn.reshape(-1, 3)

        vs.append(verts[loop_verts[tri_loops]].reshape(ntris, 3, 3))
        ns.append(cn[tri_loops].reshape(ntris, 3, 3))
        ms.append(np.full(ntris, mat_id, dtype=np.int16))
        eval_obj.to_mesh_clear()

    return np.concatenate(vs, axis=0), np.concatenate(ns, axis=0), np.concatenate(ms, axis=0)


def pack_static(v, n, m):
    v3 = v.reshape(-1, 3)
    n3 = n.reshape(-1, 3)
    n_len = np.linalg.norm(n3, axis=1, keepdims=True)
    n3 = np.where(n_len > 1e-6, n3 / np.maximum(n_len, 1e-6), np.array([0.0, 1.0, 0.0]))
    scale = float(np.abs(v3).max())
    corners = len(v3)
    rec = np.zeros(corners, dtype=DTYPE)
    rec["p"] = np.clip(np.round(v3 / scale * 32767.0), -32767, 32767).astype(np.int16)
    rec["m"] = np.repeat(m, 3).astype(np.int16)
    rec["n"][:, :3] = np.clip(np.round(n3 * 127.0), -127, 127).astype(np.int8)
    return struct.pack("<I", 1) + struct.pack("<fI", scale, corners) + rec.tobytes(), scale


def main():
    blend_out, bin_out = sys.argv[sys.argv.index("--") + 1:][:2]
    blend_out, bin_out = Path(blend_out), Path(bin_out)
    clear_scene()
    add_fuselage()
    add_wings_and_tail()
    add_engines()
    add_refueling_gear()

    blend_out.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.wm.save_as_mainfile(filepath=str(blend_out.resolve()))

    v, n, m = extract_all()
    packed, scale = pack_static(v, n, m)
    bin_out.parent.mkdir(parents=True, exist_ok=True)
    bin_out.write_bytes(packed)
    lo, hi = v.reshape(-1, 3).min(0), v.reshape(-1, 3).max(0)
    print(f"Air tanker built in Blender: {len(v)} tris, scale={scale:.2f}m, bounds={np.round(lo, 2)}..{np.round(hi, 2)}")
    print(f"Saved {blend_out} and {bin_out} ({len(packed)} bytes)")


if __name__ == "__main__":
    main()
