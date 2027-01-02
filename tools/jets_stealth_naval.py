"""High-craft procedural Blender builders for US Naval & 5th-Gen Stealth jets:
F-14 Tomcat, F-35A Lightning II, F-22 Raptor, and J-20 Mighty Dragon.

Game coordinate convention: +X right, +Y up, -Z forward (nose at -Z, nozzles at +Z).
"""
from jets_common import BlenderJetBuilder, SKIN, METAL, BLACK, GLASS, SEAL, EDGE, NAV


def build_f14():
    """F-14 Tomcat: wide pancake lifting fuselage with twin-engine tunnel & beavertail,
    tandem cockpit, chin TCS pod, swept wing gloves, 46-deg variable-sweep wings,
    twin 18-petal variable-area nozzles, twin canted fins, and ventral strakes.

    Note: F-14 uses controls.w for wing sweep, so no separate airbrake is added.
    """
    b = BlenderJetBuilder("f14")
    # Narrow tandem forward fuselage flaring into the iconic wide pancake lifting body
    # and shallow twin-engine tunnel ending in the central beavertail.
    b.add_loft(
        [
            (-10.15, 0.10, 0.018, 0.018),
            (-9.84,  0.12, 0.064, 0.064),
            (-8.96,  0.14, 0.46,  0.43),
            (-7.56,  0.16, 0.68,  0.62),
            (-5.85,  0.21, 0.76,  0.74),
            (-3.50,  0.19, 0.88,  0.79),
            (-2.00,  0.13, 1.04,  0.84),
            (-0.75,  0.16, 1.62,  0.76, 0.65),
            ( 1.30,  0.28, 2.10,  0.50, 0.53),
            ( 4.70,  0.32, 1.99,  0.29, 0.39),
            ( 7.48,  0.29, 1.18,  0.18, 0.27),
            ( 9.13,  0.14, 0.68,  0.11, 0.14),
            ( 9.66,  0.08, 0.56,  0.052, 0.075),
        ],
        shape_bot=0.73, sides=24, mat_id=SKIN, subdiv=1, sharp_deg=38.0,
    )

    # Tandem bubble canopy with three structural bows + long dorsal spine.
    b.add_canopy(-7.48, 0.76, 4.65, 0.53, 0.85, frame_pos=(0.165, 0.485, 0.86), spine_end=5.35)

    # Iconic chin TCS / IRST pod with dark optical sensor aperture.
    b.fairing(0.0, -0.46, -8.19, -6.32, 0.19, 0.19, SKIN, sides=12)
    b.fairing(0.0, -0.52, -8.26, -7.91, 0.118, 0.112, SEAL, sides=12)

    # Ventral arrestor hook / fuel-dump fairing beneath the central beavertail.
    b.fairing(0.0, -0.02, 7.60, 9.56, 0.13, 0.085, EDGE, sides=10)

    # Widely spaced twin variable-ramp intakes and articulated 18-petal nozzles.
    b.add_round_nozzles(
        1.34, -0.12, 9.23, 0.55,
        -1.47, -0.28, 0.75, 0.73,
        intake_shape=0.26, intake_rake=0.69, petals=18, lean=0.16, expand_deg=11.0,
    )

    # Swept wing glove fairings, overwing pivot covers, inflatable bag seals,
    # dorsal engine shoulders, and fin-tip ECM pods.
    b.add_airfoil_wing(
        [
            (0.66, 0.32, -3.87, 4.74, 0.44),
            (2.02, 0.37, -1.76, 4.92, 0.36),
            (3.17, 0.49, -0.41, 3.54, 0.21),
            (3.92, 0.49,  0.79, 1.48, 0.09),
        ],
        camber=0.012,
    )
    for s in (-1, 1):
        b.fairing(2.24 * s, 0.48, 1.75, 5.48, 0.39, 0.135, EDGE, sides=12)
        b.fairing(1.54 * s, 0.53, 2.19, 8.48, 0.32, 0.22, SKIN, sides=12)
        b.fairing(1.93 * s, 3.55, 7.58, 8.63, 0.085, 0.085, EDGE, sides=10)

    # Variable-sweep wings pivoting cleanly around (+-2.9, 0.42, 2.2) by 46 deg.
    b.add_wing_with_controls(
        [
            (2.53, 0.61, 4.47),
            (3.42, 0.90, 4.48),
            (6.00, 1.82, 4.50),
            (9.92, 3.26, 4.53),
            (10.17, 3.51, 4.42),
        ],
        y_root=0.42, thickness_ratio=0.054,
    )

    # Zero-clipping all-moving stabilators, twin canted vertical fins, and ventral strakes.
    b.add_tailplanes([(1.92, 5.18, 10.05), (5.12, 7.87, 9.60)], y_base=0.01, thickness=0.15, root_clear=0.14)
    b.add_vertical_fins((1.49, 0.42, 3.78, 8.81, 0.19), (1.94, 3.62, 7.55, 9.32, 0.085))
    b.add_vertical_fins((1.62, -0.68, 4.70, 7.75, 0.10), (1.83, -1.34, 6.31, 7.27, 0.045), movable=False)
    return b.build()


def build_f35():
    """F-35A Lightning II: muscular stealth lifting-body fuselage with crisp creased chines,
    single-piece bubble canopy, twin DSI cheek intakes, faceted chin EOTS window,
    dorsal spine airbrake, articulated serrated F135 nozzle, and twin canted stealth fins.
    """
    b = BlenderJetBuilder("f35")
    b.add_loft(
        [
            (-7.85, -0.12, 0.02, 0.02, 0.02),
            (-6.80, -0.06, 0.40, 0.28, 0.22),
            (-5.50,  0.00, 0.78, 0.52, 0.38),
            (-4.00,  0.04, 0.91, 0.70, 0.52),
            (-2.60,  0.05, 1.07, 0.79, 0.64),
            ( 0.20,  0.04, 1.55, 0.86, 0.72),
            ( 3.00,  0.02, 1.49, 0.79, 0.64),
            ( 5.20, -0.02, 1.40, 0.58, 0.54),
            ( 6.20, -0.06, 0.88, 0.56, 0.52),
        ],
        sides=24, shape_top=1.12, shape_bot=0.62, chine=0.26, dorsal_ridge=0.07,
        mat_id=SKIN, subdiv=1, sharp_deg=35.0, crease_chine=True,
    )

    # Frameless forward-hinged single-piece stealth bubble canopy + muscular dorsal spine.
    b.add_canopy(-5.70, 0.58, 3.49, 0.53, 0.79, frame_pos=(), spine_end=5.40)

    # Twin forward-swept DSI cheek intakes and twin aft tailbooms framing the F135 nozzle.
    for s in (-1, 1):
        b.intake(
            s * 1.25,
            [
                (-3.71, -0.10, 0.48, 0.51),
                (-3.04, -0.09, 0.57, 0.60),
                ( 0.20, -0.07, 0.62, 0.68),
                ( 3.15, -0.06, 0.53, 0.58),
                ( 5.76, -0.07, 0.37, 0.36),
            ],
            shape=0.38, rake=-0.47, sweep=-0.28, lean=0.33,
        )
        b.fairing(s * 1.22,  0.13, 2.38, 6.83, 0.34, 0.245, SKIN, sides=12)
        b.fairing(s * 1.27, -0.11, 4.23, 7.07, 0.28, 0.16,  SKIN, sides=12)

    # Faceted electro-optical targeting system (EOTS) window under the nose + bezel.
    b.add_loft(
        [
            (-6.19, -0.258, 0.11,  0.075),
            (-5.78, -0.360, 0.231, 0.164),
            (-5.29, -0.390, 0.19,  0.075),
        ],
        mat_id=SEAL, sides=6, subdiv=0, sharp_deg=22.0,
    )
    b.fairing(0.0, -0.28, -6.26, -5.18, 0.20, 0.08, EDGE, sides=6)

    # Port-side GAU-22/A internal cannon fairing.
    b.fairing(-0.75, 0.48, -2.61, 1.37, 0.239, 0.237, SKIN, sides=12)

    # Dorsal spine airbrake panel.
    b.add_airbrake(1.60, 3.20, 0.88, 0.46, 0.38, thick=0.045, max_deg=36.0)

    # Articulated Pratt & Whitney F135 serrated sawtooth nozzle.
    b.add_petal_nozzle(0.0, -0.06, 7.45, 0.64, petals=15, sawtooth=0.10, expand_deg=10.5)

    # Trapezoidal stealth wings, zero-clipping stabilators, and canted twin vertical fins.
    b.add_wing_with_controls(
        [
            (0.85, -2.80, 4.10),
            (1.68, -1.94, 4.05),
            (3.75,  0.05, 3.65),
            (5.35,  1.65, 3.20),
        ],
        y_root=0.04, dihedral=-0.01, thickness_ratio=0.044,
    )
    b.add_tailplanes([(1.05, 4.30, 7.35), (3.45, 6.20, 7.05)], y_base=-0.06, thickness=0.10, root_clear=0.12)
    b.add_vertical_fins((1.18, 0.16, 3.15, 6.75, 0.13), (2.25, 2.75, 5.75, 7.15, 0.06))
    return b.build()


def build_f22():
    """F-22 Raptor: razor-sharp stealth diamond fuselage with creased chines,
    trapezoidal stealth intakes, frameless bubble canopy, twin 2D thrust-vectoring
    rectangular nozzles, dorsal airbrake, diamond wings, and canted twin stealth fins.
    """
    b = BlenderJetBuilder("f22")
    b.add_loft(
        [
            (-9.45, -0.14, 0.02, 0.02, 0.02),
            (-8.50, -0.10, 0.34, 0.22, 0.17),
            (-7.30, -0.04, 0.66, 0.44, 0.32),
            (-5.80,  0.00, 0.94, 0.66, 0.46),
            (-4.20,  0.02, 1.24, 0.78, 0.56),
            (-3.20,  0.02, 1.34, 0.76, 0.62),
            (-0.50,  0.04, 2.10, 0.78, 0.65),
            ( 3.20,  0.02, 2.24, 0.64, 0.50),
            ( 5.60,  0.00, 2.02, 0.48, 0.38),
            ( 6.85, -0.02, 1.72, 0.24, 0.22),
        ],
        sides=24, shape_top=1.18, shape_bot=0.68, chine=0.22, dorsal_ridge=0.06,
        mat_id=SKIN, subdiv=1, sharp_deg=36.0, crease_chine=True,
    )

    # Frameless gold-tinted stealth bubble canopy + blended dorsal spine.
    b.add_canopy(-6.80, 0.59, 3.87, 0.545, 0.88, frame_pos=(), spine_end=4.20)

    # Trapezoidal stealth intakes, aft tailbooms, and twin 2D TVC nozzles.
    for side in (-1, 1):
        b.intake(
            side * 1.41,
            [
                (-4.11, -0.16, 0.58, 0.61),
                (-3.31, -0.15, 0.62, 0.65),
                ( 0.26, -0.12, 0.74, 0.66),
                ( 4.34, -0.11, 0.67, 0.59),
                ( 6.16, -0.13, 0.53, 0.42),
            ],
            shape=0.26, rake=0.63, sweep=-0.24, lean=0.39,
        )
        b.fairing(side * 1.78, -0.058, 2.38, 7.92, 0.291, 0.212, SKIN, sides=12)
        b.fairing(side * 0.94,  0.14,  2.60, 6.45, 0.56,  0.34,  SKIN, sides=12)
        b.add_2d_tvc_nozzle(
            side * 0.94, -0.12, 7.72,
            half_w=0.68, half_h=0.38, expand_deg=9.0, pitch_deg=14.0,
        )

    # Dorsal spine airbrake cleanly positioned between the twin engine humps.
    b.add_airbrake(0.80, 2.70, 0.77, 0.52, 0.42, thick=0.045, max_deg=36.0)

    # Clipped-diamond stealth wings, zero-clipping stabilators, and canted twin fins.
    b.add_wing_with_controls(
        [
            (0.70, -6.70, 5.95),
            (2.05, -2.95, 5.77),
            (4.55, -0.25, 4.35),
            (6.78,  2.05, 2.98),
        ],
        y_root=0.0, dihedral=-0.015, thickness_ratio=0.042,
    )
    b.add_tailplanes([(1.74, 4.36, 9.45), (4.35, 7.15, 7.92)], y_base=-0.14, thickness=0.10, root_clear=0.14)
    b.add_vertical_fins((1.79, 0.04, 1.92, 6.97, 0.14), (3.22, 3.16, 5.63, 7.28, 0.07))
    return b.build()


def build_j20():
    """J-20 Mighty Dragon: long, sleek stealth canard-delta with crisp chines,
    DSI cheek intakes, chin EOTS prism, frameless bubble canopy, dorsal airbrake,
    twin serrated nozzles, ventral strakes, and canted all-moving vertical fins.
    """
    b = BlenderJetBuilder("j20")
    b.add_loft(
        [
            (-10.20, -0.12,  0.02, 0.02, 0.02),
            ( -9.10, -0.068, 0.43, 0.27, 0.25),
            ( -7.74,  0.01,  0.77, 0.53, 0.42),
            ( -6.22,  0.04,  0.96, 0.72, 0.56),
            ( -4.52,  0.06,  1.14, 0.83, 0.72),
            ( -2.01,  0.04,  1.51, 0.91, 0.89),
            (  1.81,  0.03,  1.62, 0.82, 0.86),
            (  5.63,  0.02,  1.64, 0.69, 0.65),
            (  8.03, -0.08,  1.32, 0.41, 0.42),
        ],
        sides=24, shape_top=1.12, shape_bot=0.59, chine=0.21,
        mat_id=SKIN, subdiv=1, sharp_deg=35.0, crease_chine=True,
    )

    # Frameless stealth bubble canopy + long blended dorsal spine.
    b.add_canopy(-7.61, 0.56, 3.54, 0.56, 0.88, frame_pos=(), spine_end=6.48)

    # Faceted chin EOTS prism under the forward nose + stealth bezel.
    b.add_loft(
        [
            (-8.08, -0.28, 0.074, 0.070),
            (-7.52, -0.41, 0.231, 0.142),
            (-7.19, -0.43, 0.123, 0.079),
        ],
        sides=6, mat_id=SEAL, subdiv=0, sharp_deg=16.0,
    )
    b.fairing(0.0, -0.32, -8.14, -7.08, 0.19, 0.075, EDGE, sides=6)

    # Twin DSI cheek intakes, long outer tailbooms, aft nacelles, and serrated nozzles.
    for s in (-1, 1):
        b.intake(
            s * 1.39,
            [
                (-4.93, -0.19, 0.555, 0.68),
                (-4.17, -0.18, 0.61,  0.72),
                ( 0.40, -0.17, 0.64,  0.74),
                ( 5.60, -0.19, 0.61,  0.62),
                ( 7.81, -0.19, 0.325, 0.378),
            ],
            shape=0.36, rake=-0.47, sweep=-0.37, lean=0.41,
        )
        b.fairing(s * 1.71,  0.031, -4.05, 9.78, 0.347, 0.319, SKIN, sides=12)
        b.fairing(s * 0.76, -0.22,   4.00, 8.48, 0.67,  0.67,  SKIN, sides=14)
        b.add_petal_nozzle(s * 0.76, -0.22, 9.40, 0.51, petals=15, sawtooth=0.095, expand_deg=10.0)

    # Dorsal spine airbrake cleanly set into the long aft spine.
    b.add_airbrake(1.60, 3.60, 0.82, 0.52, 0.44, thick=0.045, max_deg=36.0)

    # Zero-clipping close-coupled canards, delta wings with elevons,
    # canted ventral strakes, and canted all-moving vertical fins.
    b.add_tailplanes([(1.49, -4.39, -1.13), (3.86, -2.14, -0.96)], y_base=0.28, thickness=0.119, canard=True, root_clear=0.14)
    b.add_wing_with_controls(
        [
            (1.24, -3.08, 7.23),
            (2.14, -1.12, 7.17),
            (4.36,  1.64, 7.09),
            (6.51,  4.69, 6.94),
        ],
        y_root=-0.017, dihedral=-0.022, elevon=True,
    )
    b.add_vertical_fins((1.68, -0.13, 5.87, 8.46, 0.11), (2.18, -1.46, 7.63, 9.27, 0.052), movable=False)
    b.add_vertical_fins((1.78, 0.06, 5.28, 9.84, 0.169), (3.19, 2.52, 8.04, 10.19, 0.078), all_moving=True)
    return b.build()


BUILDERS = {
    "f14": build_f14,
    "f35": build_f35,
    "f22": build_f22,
    "j20": build_j20,
}
