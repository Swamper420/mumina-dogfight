"""High-detail Blender 5.3 map & scenery asset builder for Mumina Dogfight.

Run with:
    blender --background --python tools/blender_scenery.py -- assets/models.bin assets/scenery.bin

1. Replaces index 12 (CARRIER) inside assets/models.bin with a sculpted modern Nimitz/Ford-class
   nuclear supercarrier matching exact catapult, parked-jet, and masthead-beacon coordinates.
2. Generates assets/scenery.bin containing 7 Blender-crafted map & prop models with smooth/weighted
   normals and crisp architectural bevels:
     0: MISSILE      (AIM-9X / AMRAAM sleek 16-sided body, glass seeker dome, beveled fins)
     1: SHARD        (jagged bent metal wreckage panel)
     2: BOX          (architectural building block with recessed rooftop parapet & HVAC)
     3: HOUSE        (sculpted Nordic/European house with overhanging eaves, ridge cap, chimney)
     4: MAST         (16-sided tapered wind-turbine tower with base flange, door & yaw collar)
     5: ROTOR        (aerodynamic nose spinner + 3 twisted airfoil blades with red aviation tips)
     6: HANGAR       (reinforced military HAS arch with blast ribs, side buttresses & blast doors)
     7: RADAR_PANEL  (early-warning phased-array radar panel with structural truss & hazard bar)
"""
import math
import struct
import sys
from pathlib import Path

import bpy
import bmesh
import numpy as np
from mathutils import Vector

# Material IDs matching client/src/gfx/wgsl/model.wgsl
BLACK = 2
GLASS = 3
HULL_GRAY = 5
DECK = 6
WHITE = 7
DARK_GRAY = 8
DARK_RED = 9
YELLOW = 10
WALL = 11
TRIM = 12
ROOF = 13
TURBINE = 14
CORRUGATED = 21
DOOR = 22

DTYPE = np.dtype([
    ("p", "<i2", 3), ("m", "<i2"), ("n", "i1", 4),
    ("hinge", "<i2", 4), ("axis", "i1", 4), ("moves", "i1", 4),
])


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def extract_part(bm, mat_id, subdiv=0, sharp_deg=36.0, bevel_width=0.0):
    clear_scene()
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)

    sharp_rad = math.radians(sharp_deg)
    crease_layer = bm.edges.layers.float.verify()
    for e in bm.edges:
        if len(e.link_faces) < 2:
            e[crease_layer] = 1.0
            e.smooth = False
        else:
            ang = e.calc_face_angle(0.0)
            if ang >= sharp_rad:
                e[crease_layer] = 1.0
                e.smooth = False
            else:
                e.smooth = True
    for f in bm.faces:
        f.smooth = True

    me = bpy.data.meshes.new("m")
    bm.to_mesh(me)
    bm.free()

    obj = bpy.data.objects.new("o", me)
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.view_layer.objects.active = obj

    if bevel_width > 0.0:
        bev = obj.modifiers.new("Bevel", "BEVEL")
        bev.width = bevel_width
        bev.segments = 1
        bev.limit_method = "ANGLE"
        bev.angle_limit = math.radians(32.0)

    if subdiv > 0:
        sub = obj.modifiers.new("Subsurf", "SUBSURF")
        sub.subdivision_type = "CATMULL_CLARK"
        sub.levels = subdiv
        sub.render_levels = subdiv
        sub.use_creases = True

    dg = bpy.context.evaluated_depsgraph_get()
    eval_me = obj.evaluated_get(dg).to_mesh()
    bm2 = bmesh.new()
    bm2.from_mesh(eval_me)
    obj.evaluated_get(dg).to_mesh_clear()

    for e in bm2.edges:
        if len(e.link_faces) < 2:
            e.smooth = False
        else:
            e.smooth = e.calc_face_angle(0.0) < sharp_rad
    for f in bm2.faces:
        f.smooth = True

    me2 = bpy.data.meshes.new("m2")
    bm2.to_mesh(me2)
    bm2.free()
    obj2 = bpy.data.objects.new("o2", me2)
    bpy.context.scene.collection.objects.link(obj2)

    wn = obj2.modifiers.new("WN", "WEIGHTED_NORMAL")
    wn.mode = "FACE_AREA"
    wn.weight = 65
    wn.keep_sharp = True

    dg = bpy.context.evaluated_depsgraph_get()
    ev = obj2.evaluated_get(dg)
    fme = ev.to_mesh()
    fme.calc_loop_triangles()

    verts = np.empty(len(fme.vertices) * 3, dtype=np.float32)
    fme.vertices.foreach_get("co", verts)
    verts = verts.reshape(-1, 3)
    ntris = len(fme.loop_triangles)
    if ntris == 0:
        ev.to_mesh_clear()
        return None

    tri_loops = np.empty(ntris * 3, dtype=np.int32)
    fme.loop_triangles.foreach_get("loops", tri_loops)
    loop_verts = np.empty(len(fme.loops), dtype=np.int32)
    fme.loops.foreach_get("vertex_index", loop_verts)
    cn = np.empty(len(fme.loops) * 3, dtype=np.float32)
    fme.corner_normals.foreach_get("vector", cn)
    cn = cn.reshape(-1, 3)

    v = verts[loop_verts[tri_loops]].reshape(ntris, 3, 3)
    n = cn[tri_loops].reshape(ntris, 3, 3)
    area = np.linalg.norm(np.cross(v[:, 1] - v[:, 0], v[:, 2] - v[:, 0]), axis=1)
    keep = area > 1e-8
    v, n = v[keep], n[keep]
    ev.to_mesh_clear()
    if len(v) == 0:
        return None
    return {"v": v.astype(np.float32), "n": n.astype(np.float32), "m": np.full(len(v), mat_id, dtype=np.int16)}


class PropBuilder:
    def __init__(self):
        self.parts = []

    def add_box(self, cx, cy, cz, sx, sy, sz, mat_id, bevel=0.0, rot_y=0.0, rot_x=0.0, rot_z=0.0):
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1.0)
        ca, sa = math.cos(rot_y), math.sin(rot_y)
        cxr, sxr = math.cos(rot_x), math.sin(rot_x)
        czr, szr = math.cos(rot_z), math.sin(rot_z)
        for v in bm.verts:
            x, y, z = v.co.x * sx, v.co.y * sy, v.co.z * sz
            if rot_z != 0.0:
                x, y = x * czr - y * szr, x * szr + y * czr
            if rot_x != 0.0:
                y, z = y * cxr - z * sxr, y * sxr + z * cxr
            if rot_y != 0.0:
                x, z = x * ca + z * sa, -x * sa + z * ca
            v.co = Vector((x + cx, y + cy, z + cz))
        part = extract_part(bm, mat_id, bevel_width=bevel)
        if part:
            self.parts.append(part)

    def add_cylinder(self, cx, y0, y1, cz, r0, r1, sides, mat_id, sharp_deg=42.0):
        bm = bmesh.new()
        bot, top = [], []
        for i in range(sides):
            a = i * 2.0 * math.pi / sides
            bot.append(bm.verts.new((cx + math.cos(a) * r0, y0, cz + math.sin(a) * r0)))
            top.append(bm.verts.new((cx + math.cos(a) * r1, y1, cz + math.sin(a) * r1)))
        for i in range(sides):
            j = (i + 1) % sides
            bm.faces.new((bot[i], top[i], top[j], bot[j]))
        cb = bm.verts.new((cx, y0, cz))
        ct = bm.verts.new((cx, y1, cz))
        for i in range(sides):
            j = (i + 1) % sides
            bm.faces.new((cb, bot[j], bot[i]))
            bm.faces.new((ct, top[i], top[j]))
        part = extract_part(bm, mat_id, sharp_deg=sharp_deg)
        if part:
            self.parts.append(part)

    def add_sphere(self, cx, cy, cz, rx, ry, rz, mat_id, segs=14, rings=8):
        bm = bmesh.new()
        bmesh.ops.create_uvsphere(bm, u_segments=segs, v_segments=rings, radius=1.0)
        for v in bm.verts:
            v.co = Vector((v.co.x * rx + cx, v.co.y * ry + cy, v.co.z * rz + cz))
        part = extract_part(bm, mat_id, sharp_deg=70.0)
        if part:
            self.parts.append(part)

    def add_extruded_poly_y(self, outline_xz, y0, y1, mat_id, bevel=0.0):
        """Extrude a 2D polygon in XZ vertically from y0 to y1."""
        bm = bmesh.new()
        bot = [bm.verts.new((x, y0, z)) for x, z in outline_xz]
        top = [bm.verts.new((x, y1, z)) for x, z in outline_xz]
        n = len(outline_xz)
        for i in range(n):
            j = (i + 1) % n
            bm.faces.new((bot[i], top[i], top[j], bot[j]))
        bm.faces.new(list(reversed(bot)))
        bm.faces.new(top)
        part = extract_part(bm, mat_id, bevel_width=bevel)
        if part:
            self.parts.append(part)

    def add_loft_z(self, rings_spec, sides, mat_id, sharp_deg=42.0):
        """Loft circular/elliptical rings along Z: list of (z, y, rx, ry)."""
        bm = bmesh.new()
        rings = []
        for z, yc, rx, ry in rings_spec:
            ring = []
            for i in range(sides):
                a = i * 2.0 * math.pi / sides
                ring.append(bm.verts.new((math.cos(a) * rx, yc + math.sin(a) * ry, z)))
            rings.append(ring)
        for r0, r1 in zip(rings, rings[1:]):
            for i in range(sides):
                j = (i + 1) % sides
                bm.faces.new((r0[i], r0[j], r1[j], r1[i]))
        c0 = bm.verts.new((0.0, rings_spec[0][1], rings_spec[0][0]))
        c1 = bm.verts.new((0.0, rings_spec[-1][1], rings_spec[-1][0]))
        for i in range(sides):
            j = (i + 1) % sides
            bm.faces.new((c0, rings[0][j], rings[0][i]))
            bm.faces.new((c1, rings[-1][i], rings[-1][j]))
        part = extract_part(bm, mat_id, sharp_deg=sharp_deg)
        if part:
            self.parts.append(part)

    def build(self):
        return {
            k: np.concatenate([p[k] for p in self.parts], axis=0)
            for k in ("v", "n", "m")
        }


def pack_static(d, scale_override=None):
    v = d["v"].reshape(-1, 3)
    n = d["n"].reshape(-1, 3)
    n_len = np.linalg.norm(n, axis=1, keepdims=True)
    n = np.where(n_len > 1e-6, n / np.maximum(n_len, 1e-6), np.array([0.0, 1.0, 0.0]))
    scale = float(scale_override) if scale_override is not None else float(np.abs(v).max())
    corners = len(v)
    rec = np.zeros(corners, dtype=DTYPE)
    rec["p"] = np.clip(np.round(v / scale * 32767.0), -32767, 32767).astype(np.int16)
    rec["m"] = np.repeat(d["m"], 3).astype(np.int16)
    rec["n"][:, :3] = np.clip(np.round(n * 127.0), -127, 127).astype(np.int8)
    return struct.pack("<fI", scale, corners) + rec.tobytes()


# ---------------------------------------------------------------------------
# 1. MODERN NUCLEAR SUPERCARRIER (Nimitz / Ford-class inspired!)
# Exact invariants:
# - Carrier placed at `base - Vec3::Y * 5.5`
# - Flight deck top at model y = 16.90 (world y = 11.40) -> parked jets & catapults sit flush!
# - Highest mast tip at model (15.2, 43.5, -27.2) -> world (15.2, 38.0, -27.2) matches MAST beacon!
# - Catapult tracks: (-7,-14)->(-4,-73) and (8,-14)->(5,-73)
# ---------------------------------------------------------------------------

def build_carrier():
    b = PropBuilder()

    # Flared modern warship hull: 4 vertical stations from keel (y=0) to hangar deck (y=15.6)
    # Station profile: (z, half_width_keel, half_width_waterline, half_width_hangar)
    hull_stations = [
        (-86.5,  0.4,  1.2,  8.8),   # Sharp raked bow flaring into wide flat-top bow
        (-74.0,  4.2,  7.2, 12.2),
        (-56.0,  8.6, 11.2, 13.4),
        (-30.0, 10.6, 12.6, 13.8),
        ( 10.0, 10.8, 12.8, 13.8),
        ( 54.0, 10.0, 12.2, 13.5),
        ( 78.0,  7.6, 10.4, 13.0),
        ( 91.5,  4.8,  8.2, 12.4),   # Broad modern transom stern
    ]

    # Build lower red anti-fouling hull (y=0..4.8) and upper navy grey armored hull (y=4.8..15.7)
    def build_hull_band(y_lo, y_hi, w_lo_idx, w_hi_idx, mat_id):
        bm = bmesh.new()
        rings = []
        for st in hull_stations:
            z = st[0]
            wl, wh = st[w_lo_idx], st[w_hi_idx]
            rings.append([
                bm.verts.new((-wl, y_lo, z)),
                bm.verts.new(( wl, y_lo, z)),
                bm.verts.new(( wh, y_hi, z)),
                bm.verts.new((-wh, y_hi, z)),
            ])
        for r0, r1 in zip(rings, rings[1:]):
            # Bottom, starboard, top, port
            bm.faces.new((r0[0], r0[1], r1[1], r1[0]))
            bm.faces.new((r0[1], r0[2], r1[2], r1[1]))
            bm.faces.new((r0[2], r0[3], r1[3], r1[2]))
            bm.faces.new((r0[3], r0[0], r1[0], r1[3]))
        # Bow & stern caps
        bm.faces.new((rings[0][0], rings[0][3], rings[0][2], rings[0][1]))
        bm.faces.new((rings[-1][0], rings[-1][1], rings[-1][2], rings[-1][3]))
        part = extract_part(bm, mat_id, sharp_deg=35.0)
        if part:
            b.parts.append(part)

    build_hull_band(0.0, 5.2, 1, 2, DARK_RED)
    build_hull_band(5.2, 15.8, 2, 3, HULL_GRAY)

    # Hangar bay openings along hull sides (dark recessed shadow rectangles)
    for side in (-1.0, 1.0):
        for z_bay in (-18.0, 26.0, 56.0):
            b.add_box(side * 13.7, 11.2, z_bay, 0.5, 4.4, 13.0, BLACK)

    # Main modern angled-style flight deck slab (y = 15.7 .. 16.90, flush at y=16.90!)
    # Wide flat bow covering both catapults + port angled-deck overhang + starboard island sponson
    deck_outline = [
        (-10.5, -86.5),
        ( 10.5, -86.5),
        ( 14.2, -62.0),
        ( 18.8, -36.0),  # Starboard island sponson
        ( 18.8,  -6.0),
        ( 15.5,  14.0),
        ( 15.2,  68.0),
        ( 13.4,  92.0),  # Stern
        (-13.4,  92.0),
        (-17.8,  66.0),  # Port angled-deck overhang
        (-19.2,  16.0),
        (-16.5, -30.0),
        (-13.2, -62.0),
    ]
    # Structural dark steel deck skirt / gallery deck beneath flight deck
    b.add_extruded_poly_y(deck_outline, 15.4, 16.72, DARK_GRAY)
    # Non-skid asphalt/steel flight deck surface right at y = 16.90
    b.add_extruded_poly_y(deck_outline, 16.72, 16.90, DECK)

    # Deck markings (thin flush slabs at y = 16.90..16.94 — under catapult test tolerance!)
    # Bow centerline & angled landing runway stripes (white)
    b.add_box(0.5, 16.92, -44.0, 0.45, 0.04, 72.0, WHITE)
    # Angled landing area centerline & side boundary lines (tilted ~8 deg port)
    b.add_box(-4.2, 16.92, 34.0, 0.55, 0.04, 102.0, WHITE, rot_y=math.radians(7.0))
    b.add_box(-11.8, 16.92, 34.0, 0.35, 0.04, 96.0, WHITE, rot_y=math.radians(7.0))
    b.add_box(3.4, 16.92, 34.0, 0.35, 0.04, 96.0, WHITE, rot_y=math.radians(7.0))
    # Yellow foul lines & bow safety markings
    b.add_box(11.4, 16.92, 24.0, 0.35, 0.04, 118.0, YELLOW)
    b.add_box(-13.5, 16.92, -42.0, 0.30, 0.04, 48.0, YELLOW, rot_y=math.radians(-6.0))
    b.add_box(0.0, 16.92, -84.5, 19.0, 0.04, 0.55, YELLOW)
    b.add_box(0.0, 16.92, 90.2, 25.0, 0.04, 0.55, YELLOW)

    # 2 Bow Catapult Tracks (matching CATAPULTS in vapour.rs!) + Jet Blast Deflectors (JBDs)
    for x0, x1 in [(-7.0, -4.0), (8.0, 5.0)]:
        xm = 0.5 * (x0 + x1)
        angle = math.atan2(x1 - x0, -59.0)
        b.add_box(xm, 16.92, -43.5, 0.55, 0.05, 60.0, DARK_GRAY, rot_y=angle)
        # Raised angled Jet Blast Deflector behind each catapult
        b.add_box(x0 + 0.2, 17.5, -10.5, 5.2, 1.4, 2.2, DARK_GRAY, rot_x=math.radians(-32.0))

    # 4 Arresting gear cables across stern landing zone
    for z_wire in (46.0, 54.0, 62.0, 70.0):
        b.add_box(-2.5, 16.93, z_wire, 16.0, 0.06, 0.16, BLACK)

    # 2 Side Deck Aircraft Elevators (outboard platforms with yellow safety border)
    for sx, ez in [(16.8, -50.0), (16.2, 34.0), (-16.8, 48.0)]:
        b.add_box(sx, 16.2, ez, 4.8, 1.35, 15.0, DARK_GRAY)
        b.add_box(sx, 16.91, ez, 4.4, 0.04, 14.4, YELLOW)
        b.add_box(sx, 16.92, ez, 3.8, 0.04, 13.6, DECK)

    # Defensive CIWS / Sea Sparrow sponsons along hull edges
    for sx, sz in [(-14.0, -68.0), (14.2, -68.0), (-15.0, 82.0), (14.6, 82.0)]:
        b.add_box(sx, 14.5, sz, 3.6, 2.4, 4.4, HULL_GRAY, bevel=0.15)
        b.add_cylinder(sx, 15.7, 17.6, sz, 0.65, 0.55, 10, WHITE)

    # Modern Stepped Starboard Island Superstructure (x=12.6..18.2, z=-34..-10)
    # Main lower island hull
    b.add_box(15.2, 21.8, -22.5, 5.4, 9.8, 22.0, HULL_GRAY, bevel=0.25)
    # Upper stepped bridge & Pri-Fly flight control deck
    b.add_box(15.0, 28.4, -24.0, 4.6, 4.2, 14.5, HULL_GRAY, bevel=0.20)
    # Wrap-around dark tinted bridge & Pri-Fly glass windows
    b.add_box(14.9, 29.2, -24.2, 4.78, 1.35, 13.2, GLASS)
    b.add_box(14.8, 25.0, -28.0, 4.95, 1.20, 9.5, GLASS)
    # Phased-array SPY-6 octagonal radar panels mounted on island faces
    b.add_box(12.42, 24.5, -24.0, 0.25, 3.2, 3.2, WHITE)
    b.add_box(15.0, 24.5, -33.6, 3.0, 3.0, 0.25, WHITE)
    b.add_box(15.0, 24.5, -11.4, 3.0, 3.0, 0.25, WHITE)
    # Aft exhaust uptake / superstructure tower
    b.add_box(15.4, 29.8, -15.5, 3.8, 6.2, 6.8, HULL_GRAY, bevel=0.2)
    b.add_box(15.4, 33.1, -15.5, 3.2, 0.6, 5.8, BLACK)

    # White SATCOM spherical radomes on island roof
    b.add_sphere(14.8, 31.8, -19.5, 1.25, 1.25, 1.25, WHITE)
    b.add_sphere(15.2, 31.4, -30.0, 0.95, 0.95, 0.95, WHITE)

    # Primary tall radar mast — peaks at EXACTLY (15.2, 43.5, -27.2) so world top = (15.2, 38.0, -27.2) == MAST!
    b.add_cylinder(15.2, 30.2, 43.5, -27.2, 0.85, 0.22, 12, HULL_GRAY)
    # Crossbars & rotating air-search radar bars on the mast
    b.add_box(15.2, 38.2, -27.2, 6.8, 0.35, 0.45, DARK_GRAY)
    b.add_box(15.2, 41.2, -27.2, 4.6, 0.85, 0.35, WHITE)
    b.add_box(15.2, 35.0, -27.2, 5.4, 0.35, 0.35, DARK_GRAY)
    # Secondary aft electronic warfare mast
    b.add_cylinder(15.4, 33.0, 39.2, -15.5, 0.42, 0.14, 10, DARK_GRAY)
    b.add_box(15.4, 37.2, -15.5, 3.4, 0.55, 0.35, WHITE)

    return b.build()


# ---------------------------------------------------------------------------
# 2. SCENERY & PROP MODELS (assets/scenery.bin)
# ---------------------------------------------------------------------------

def build_missile():
    """Sleek 16-sided AIM-9X / AMRAAM air-to-air missile (z in [-1.9, 1.6], r = 0.10)."""
    b = PropBuilder()
    # Aerodynamic main tube + tapered aft boat-tail
    b.add_loft_z([
        (-1.35, 0.0, 0.098, 0.098),
        (-1.10, 0.0, 0.100, 0.100),
        ( 1.35, 0.0, 0.100, 0.100),
        ( 1.60, 0.0, 0.082, 0.082),
    ], sides=16, mat_id=WHITE)
    # Dark seeker radome/IR dome nose cone
    b.add_loft_z([
        (-1.90, 0.0, 0.008, 0.008),
        (-1.76, 0.0, 0.056, 0.056),
        (-1.58, 0.0, 0.086, 0.086),
        (-1.35, 0.0, 0.098, 0.098),
    ], sides=16, mat_id=GLASS, sharp_deg=60.0)
    # Live high-explosive yellow warhead band & dark motor stripe
    b.add_loft_z([(-0.88, 0.0, 0.103, 0.103), (-0.74, 0.0, 0.103, 0.103)], sides=16, mat_id=YELLOW)
    b.add_loft_z([( 0.15, 0.0, 0.103, 0.103), ( 0.27, 0.0, 0.103, 0.103)], sides=16, mat_id=DARK_GRAY)
    # Rocket exhaust throat
    b.add_loft_z([(1.54, 0.0, 0.072, 0.072), (1.62, 0.0, 0.072, 0.072)], sides=14, mat_id=BLACK)
    # Cruciform forward guidance canards & aft stabilizing fins (45-deg X arrangement)
    for i in range(4):
        ang = (i * 0.5 + 0.25) * math.pi
        for z_back, long_, wide_ in [(1.58, 0.62, 0.40), (-0.52, 0.36, 0.25)]:
            bm = bmesh.new()
            c, s = math.cos(ang), math.sin(ang)
            nx, ny = -s * 0.014, c * 0.014
            pts_in = [
                (c * 0.08, s * 0.08, z_back),
                (c * wide_, s * wide_, z_back),
                (c * wide_, s * wide_, z_back - long_ * 0.38),
                (c * 0.08, s * 0.08, z_back - long_),
            ]
            v_pos = [bm.verts.new((x + nx, y + ny, z)) for x, y, z in pts_in]
            v_neg = [bm.verts.new((x - nx, y - ny, z)) for x, y, z in pts_in]
            bm.faces.new(v_pos)
            bm.faces.new(list(reversed(v_neg)))
            for k in range(4):
                kn = (k + 1) % 4
                bm.faces.new((v_pos[k], v_pos[kn], v_neg[kn], v_neg[k]))
            part = extract_part(bm, DARK_GRAY, sharp_deg=45.0)
            if part:
                b.parts.append(part)
    return b.build()


def build_shard():
    """Twisted bent metal wreckage plate (replaces old pyramid shard)."""
    bm = bmesh.new()
    top = [
        bm.verts.new((-0.85,  0.04, -0.45)),
        bm.verts.new(( 0.65,  0.14, -0.72)),
        bm.verts.new(( 0.90, -0.05,  0.38)),
        bm.verts.new((-0.28,  0.18,  0.82)),
        bm.verts.new((-0.65, -0.08,  0.42)),
    ]
    bot = [bm.verts.new((v.co.x, v.co.y - 0.09, v.co.z)) for v in top]
    bm.faces.new(top)
    bm.faces.new(list(reversed(bot)))
    for i in range(len(top)):
        j = (i + 1) % len(top)
        bm.faces.new((top[i], top[j], bot[j], bot[i]))
    return extract_part(bm, TRIM, sharp_deg=40.0)


def build_box():
    """Architectural building block (x,z in [-0.5,0.5], y in [-0.3,1.0]) with rooftop parapet rim."""
    b = PropBuilder()
    # Main wall body (leaves slight parapet recess at top)
    b.add_box(0.0, 0.33, 0.0, 1.0, 1.26, 1.0, WALL)
    # Crisp roof parapet coping walls & recessed dark tar-gravel roof deck
    b.add_box(0.0, 0.96, 0.0, 0.94, 0.04, 0.94, TRIM)
    for sx in (-0.47, 0.47):
        b.add_box(sx, 0.98, 0.0, 0.06, 0.04, 1.0, TRIM)
    for sz in (-0.47, 0.47):
        b.add_box(0.0, 0.98, sz, 0.88, 0.04, 0.06, TRIM)
    return b.build()


def build_house():
    """Sculpted Nordic/European house (x,z in [-0.5,0.5], y in [-0.3,1.0]) with overhanging eaves,
    foundation plinth, pitched roof ridge cap, and chimney stack."""
    b = PropBuilder()
    # Stone/concrete foundation plinth
    b.add_box(0.0, -0.14, 0.0, 1.02, 0.32, 1.02, TRIM)
    # Main painted walls (mat 11 gets procedural recessed windows + warm night lights!)
    b.add_box(0.0, 0.35, 0.0, 0.98, 0.72, 0.98, WALL)
    # Triangular gable end walls along X = ±0.49
    bm = bmesh.new()
    for sx in (-0.49, 0.49):
        v0 = bm.verts.new((sx, 0.71, -0.49))
        v1 = bm.verts.new((sx, 0.71,  0.49))
        v2 = bm.verts.new((sx, 0.99,  0.00))
        bm.faces.new((v0, v1, v2) if sx > 0 else (v1, v0, v2))
    part = extract_part(bm, WALL, sharp_deg=35.0)
    if part:
        b.parts.append(part)
    # Sculpted overhanging pitched roof slopes (with real thickness & overhanging eaves, capped at y <= 1.0!)
    bm = bmesh.new()
    ov_x = 0.54
    ov_z = 0.55
    eave_y = 0.65
    peak_y = 0.955
    thick = 0.035
    for side in (-1.0, 1.0):
        p0 = Vector((-ov_x, eave_y, side * ov_z))
        p1 = Vector(( ov_x, eave_y, side * ov_z))
        p2 = Vector(( ov_x, peak_y, 0.0))
        p3 = Vector((-ov_x, peak_y, 0.0))
        up = Vector((0.0, thick, 0.0))
        top = [bm.verts.new(p + up) for p in (p0, p1, p2, p3)]
        bot = [bm.verts.new(p) for p in (p0, p1, p2, p3)]
        bm.faces.new(top if side > 0 else list(reversed(top)))
        bm.faces.new(list(reversed(bot)) if side > 0 else bot)
        for i in range(4):
            j = (i + 1) % 4
            bm.faces.new((top[i], top[j], bot[j], bot[i]) if side < 0 else (top[j], top[i], bot[i], bot[j]))
    part = extract_part(bm, ROOF, sharp_deg=35.0)
    if part:
        b.parts.append(part)
    # Roof ridge beam + neat chimney stack (all <= 1.0)
    b.add_box(0.0, 0.985, 0.0, 1.09, 0.03, 0.065, ROOF)
    b.add_box(0.24, 0.90, 0.14, 0.11, 0.19, 0.11, TRIM)
    return b.build()


def build_mast():
    """Smooth 16-sided tapered tubular wind-turbine tower (y in [-0.07, 1.0], r=0.025 -> 0.013)."""
    b = PropBuilder()
    b.add_cylinder(0.0, -0.07, 1.00, 0.0, 0.025, 0.013, 16, TURBINE)
    # Base anchor foundation flange & lower service door collar
    b.add_cylinder(0.0, -0.07, 0.03, 0.0, 0.036, 0.032, 16, TRIM)
    b.add_cylinder(0.0, 0.97, 1.00, 0.0, 0.017, 0.017, 16, TRIM)
    return b.build()


def build_rotor():
    """Aerodynamic wind-turbine nose spinner + 3 tapered airfoil blades with red aviation warning tips."""
    b = PropBuilder()
    # Aerodynamic bullet nose spinner cone facing +Z
    b.add_loft_z([
        (-0.04, 0.0, 0.042, 0.042),
        ( 0.02, 0.0, 0.046, 0.046),
        ( 0.09, 0.0, 0.032, 0.032),
        ( 0.14, 0.0, 0.008, 0.008),
    ], sides=14, mat_id=TURBINE, sharp_deg=55.0)
    # 3 sculpted tapered blades with authentic red warning tip bands (last 18% of blade!)
    for i in range(3):
        ang = i * 2.0 * math.pi / 3.0
        ca, sa = math.cos(ang), math.sin(ang)
        def add_blade_seg(r_stations, mat_id):
            bm = bmesh.new()
            rings = []
            for r, w_le, w_te, thick, twist in r_stations:
                ct, st = math.cos(twist), math.sin(twist)
                # 6-point streamlined airfoil loop around blade span axis
                sec = [
                    ( w_le,  0.0),
                    ( w_le * 0.3,  thick),
                    (-w_te * 0.4,  thick * 0.7),
                    (-w_te,  0.0),
                    (-w_te * 0.4, -thick * 0.45),
                    ( w_le * 0.3, -thick * 0.75),
                ]
                ring = []
                for lx, lz in sec:
                    # Apply aerodynamic pitch twist around radial axis
                    rx = lx * ct - lz * st
                    rz = lx * st + lz * ct
                    # Rotate blade by `ang` in XY plane
                    wx = rx * ca - r * sa
                    wy = rx * sa + r * ca
                    ring.append(bm.verts.new((wx, wy, rz)))
                rings.append(ring)
            n = len(rings[0])
            for r0, r1 in zip(rings, rings[1:]):
                for k in range(n):
                    kn = (k + 1) % n
                    bm.faces.new((r0[k], r1[k], r1[kn], r0[kn]))
            bm.faces.new(list(reversed(rings[0])))
            bm.faces.new(rings[-1])
            part = extract_part(bm, mat_id, sharp_deg=48.0)
            if part:
                b.parts.append(part)

        add_blade_seg([
            (0.03, 0.018, 0.018, 0.016, 0.25),
            (0.18, 0.034, 0.044, 0.014, 0.20),
            (0.52, 0.022, 0.030, 0.009, 0.12),
            (0.82, 0.013, 0.018, 0.005, 0.06),
        ], TURBINE)
        add_blade_seg([
            (0.82, 0.013, 0.018, 0.005, 0.06),
            (1.00, 0.006, 0.009, 0.003, 0.03),
        ], DARK_RED)
    return b.build()


def build_hangar():
    """Reinforced Military Hardened Aircraft Shelter (x,z in [-0.5,0.5], y in [-0.1,1.0])
    with smooth corrugated arch, 6 external structural blast ribs, side buttresses & blast doors."""
    b = PropBuilder()
    bays = 18

    def arch_pt(k, x, scale_in=1.0):
        a = k / bays * math.pi
        return Vector((x, max(-0.1, (math.sin(a) ** 0.72) * 0.94 * scale_in), math.cos(a) * 0.49 * scale_in))

    # Main corrugated steel arch shell
    bm = bmesh.new()
    for k in range(bays):
        v0 = bm.verts.new(arch_pt(k,  0.50))
        v1 = bm.verts.new(arch_pt(k, -0.50))
        v2 = bm.verts.new(arch_pt(k + 1, -0.50))
        v3 = bm.verts.new(arch_pt(k + 1,  0.50))
        bm.faces.new((v0, v1, v2, v3))
    part = extract_part(bm, CORRUGATED, sharp_deg=45.0)
    if part:
        b.parts.append(part)

    # 6 External structural concrete/steel blast ribs wrapping over the arch
    bm = bmesh.new()
    for rx in (-0.49, -0.294, -0.098, 0.098, 0.294, 0.49):
        hw = 0.018
        for k in range(bays):
            o0 = arch_pt(k, rx - hw, 1.03)
            o1 = arch_pt(k, rx + hw, 1.03)
            o2 = arch_pt(k + 1, rx + hw, 1.03)
            o3 = arch_pt(k + 1, rx - hw, 1.03)
            i0 = arch_pt(k, rx - hw, 0.995)
            i1 = arch_pt(k, rx + hw, 0.995)
            i2 = arch_pt(k + 1, rx + hw, 0.995)
            i3 = arch_pt(k + 1, rx - hw, 0.995)
            vo = [bm.verts.new(p) for p in (o0, o1, o2, o3)]
            vi = [bm.verts.new(p) for p in (i0, i1, i2, i3)]
            bm.faces.new((vo[0], vo[3], vo[2], vo[1]))
            bm.faces.new((vi[0], vo[0], vo[3], vi[3]))
            bm.faces.new((vo[1], vi[1], vi[2], vo[2]))
    part = extract_part(bm, TRIM, sharp_deg=35.0)
    if part:
        b.parts.append(part)

    # Angled side concrete blast buttresses + rooftop exhaust cupola
    for sz in (-0.49, 0.49):
        b.add_box(0.0, 0.08, sz, 1.00, 0.36, 0.08, TRIM)
    b.add_box(0.0, 0.96, 0.0, 0.14, 0.08, 0.12, TRIM)

    # Recessed sliding armored hangar doors at both ends (x = ±0.475)
    bm = bmesh.new()
    for sx in (-0.475, 0.475):
        foot = bm.verts.new((sx, 0.0, 0.0))
        ring = [bm.verts.new(arch_pt(k, sx, 0.985)) for k in range(bays + 1)]
        for k in range(bays):
            if sx > 0:
                bm.faces.new((ring[k], ring[k + 1], foot))
            else:
                bm.faces.new((ring[k + 1], ring[k], foot))
    part = extract_part(bm, DOOR, sharp_deg=35.0)
    if part:
        b.parts.append(part)
    return b.build()


def build_radar_panel():
    """Military phased-array / early-warning radar panel (unit [-0.5..0.5, 0..1, -0.5..0.5])
    with structural steel backing frame, dipole rib grid, and aviation hazard stripe top."""
    b = PropBuilder()
    # Main steel backing panel
    b.add_box(0.0, 0.45, -0.10, 0.96, 0.88, 0.32, DARK_GRAY, bevel=0.03)
    # Beveled metallic perimeter frame
    for sx in (-0.46, 0.46):
        b.add_box(sx, 0.45, 0.12, 0.08, 0.90, 0.24, TRIM)
    for sy in (0.04, 0.86):
        b.add_box(0.0, sy, 0.12, 0.98, 0.08, 0.24, TRIM)
    # Horizontal radar emitter ribs across the front face (+Z)
    for k in range(5):
        y = 0.16 + k * 0.15
        b.add_box(0.0, y, 0.18, 0.84, 0.045, 0.14, WHITE)
    # Rear cross-truss ribs (-Z)
    for sx in (-0.28, 0.0, 0.28):
        b.add_box(sx, 0.45, -0.32, 0.07, 0.82, 0.18, TRIM)
    # High-visibility orange-red aviation warning header bar on top
    b.add_box(0.0, 0.95, 0.0, 1.0, 0.10, 0.42, DARK_RED, bevel=0.02)
    return b.build()


def main():
    argv = sys.argv[sys.argv.index("--") + 1:]
    models_bin = Path(argv[0])
    scenery_bin = Path(argv[1])

    # 1. Replace index 12 (CARRIER) in models.bin with our modern nuclear supercarrier
    data = models_bin.read_bytes()
    count, = struct.unpack_from("<I", data)
    assert count == 13, f"Expected 13 models in models.bin, got {count}"
    off = 4
    records = []
    for _ in range(count):
        _, corners = struct.unpack_from("<fI", data, off)
        end = off + 8 + 28 * corners
        records.append(data[off:end])
        off = end
    assert off == len(data)

    carrier = build_carrier()
    cv = carrier["v"].reshape(-1, 3)
    print(f"CARRIER     : {len(carrier['v']):5d} tris, lo={np.round(cv.min(0),2)}, hi={np.round(cv.max(0),2)}")
    records[12] = pack_static(carrier)
    models_bin.write_bytes(struct.pack("<I", len(records)) + b"".join(records))
    print(f"Updated carrier in {models_bin} ({models_bin.stat().st_size:,} bytes)")

    # 2. Build scenery.bin with all 8 Blender-crafted map/prop models
    scenery_specs = [
        ("MISSILE",     build_missile,     2.0),
        ("SHARD",       build_shard,       1.0),
        ("BOX",         build_box,         1.0),
        ("HOUSE",       build_house,       1.0),
        ("MAST",        build_mast,        1.0),
        ("ROTOR",       build_rotor,       1.0),
        ("HANGAR",      build_hangar,      1.0),
        ("RADAR_PANEL", build_radar_panel, 1.0),
    ]
    out_recs = []
    for name, fn, scale in scenery_specs:
        d = fn()
        pv = d["v"].reshape(-1, 3)
        actual_max = float(np.abs(pv).max())
        s = max(scale, actual_max)
        print(f"{name:12s}: {len(d['v']):5d} tris, scale={s:.2f}, lo={np.round(pv.min(0),2)}, hi={np.round(pv.max(0),2)}")
        out_recs.append(pack_static(d, scale_override=s))
    scenery_bin.write_bytes(struct.pack("<I", len(out_recs)) + b"".join(out_recs))
    print(f"Wrote {scenery_bin} ({scenery_bin.stat().st_size:,} bytes)")


if __name__ == "__main__":
    main()
