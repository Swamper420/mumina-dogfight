"""Blender procedural builders for the 4 Russian heavy / supermaneuverable fighters:
MiG-29 Fulcrum, MiG-31 Foxhound, Su-35S Flanker-E, and Su-57 Felon.

Game coordinate convention: +X right, +Y up, -Z forward (nose at -Z, nozzles at +Z).
"""
from jets_common import BlenderJetBuilder, SKIN, METAL, BLACK, GLASS, SEAL, EDGE, NAV


def build_mig29():
    """MiG-29 Fulcrum: sleek blended LERX lifting fuselage, dorsal auxiliary intake louvres,
    offset IRST ball ahead of windscreen, twin underslung wedge intakes, articulated
    variable-area twin nozzles, dorsal spine airbrake, and zero-clipping tail surfaces."""
    b = BlenderJetBuilder("mig29")
    # Sleek blended lifting fuselage with smooth radome nose (-8.06m) and wide central tunnel.
    b.add_loft(
        [
            (-8.06, -0.18, 0.018, 0.018, 0.018),
            (-7.53, -0.16, 0.045, 0.040, 0.040),
            (-6.68, -0.08, 0.41, 0.38, 0.36),
            (-5.52,  0.045, 0.64, 0.59, 0.54),
            (-3.74,  0.07, 0.74, 0.72, 0.64),
            (-1.41,  0.10, 0.95, 0.72, 0.56),
            ( 0.35,  0.09, 1.42, 0.58, 0.41),
            ( 3.50,  0.03, 1.52, 0.42, 0.29),
            ( 5.49,  0.025, 1.18, 0.29, 0.21),
            ( 6.56,  0.04, 0.32, 0.11, 0.09),
        ],
        sides=24, shape_top=0.94, shape_bot=0.86, dorsal_ridge=0.04,
        mat_id=SKIN, subdiv=1, sharp_deg=38.0,
    )
    # Bubble canopy with windscreen bow + smooth blended dorsal spine.
    b.add_canopy(-5.46, 0.60, 3.01, 0.50, 0.81, frame_pos=(0.236,), spine_end=4.91)
    # Offset starboard OEPS-29 IRST sensor housing & optical glass ball ahead of windscreen.
    b.fairing(0.205, 0.63, -5.80, -5.07, 0.156, 0.141)
    b.fairing(0.205, 0.67, -5.85, -5.50, 0.125, 0.110, SEAL)
    # Port LERX GSh-30-1 30mm cannon barrel fairing.
    b.fairing(-0.98, 0.19, -3.55, -2.05, 0.095, 0.085, EDGE, 8)

    # Twin underslung wedge intakes + articulated RD-33 variable-area nozzles (nozzle=(0.93, -0.30, 6.75), r=0.45).
    b.add_round_nozzles(
        0.93, -0.30, 6.75, 0.45,
        -2.14, -0.50, 0.61, 0.56,
        intake_shape=0.32, intake_rake=0.72, petals=16, lean=0.19, expand_deg=10.5,
    )

    # Blended LERX + swept trapezoidal wings (tip=(5.71, -0.16, 4.12)).
    b.add_wing_with_controls(
        [
            (0.53, -5.16, 4.24),
            (1.24, -3.11, 4.11),
            (1.85, -1.23, 4.04),
            (3.81,  0.67, 4.09),
            (5.71,  2.52, 4.13),
        ],
        y_root=0.079, dihedral=-0.046, thickness_ratio=0.044,
    )

    for s in (-1, 1):
        # Broad blended inner shoulders + 5 rows of iconic dorsal auxiliary intake louvres.
        b.fairing(s * 1.12, 0.112, -3.32, 2.93, 0.44, 0.201)
        for i in range(5):
            z = -1.99 + 0.231 * i
            b.add_loft(
                [(z, 0.286, 0.255, 0.039), (z + 0.083, 0.296, 0.260, 0.033)],
                x_offset=s * 1.16, sides=8, shape_top=0.35, mat_id=EDGE, subdiv=0,
            )
        # Engine tailbooms, chaff/flare fin-root extensions, and fin-tip RWR caps.
        b.fairing(s * 1.52, 0.01, 1.52, 7.19, 0.205, 0.211)
        b.fairing(s * 1.55, 0.29, 2.61, 6.55, 0.140, 0.181)
        b.fairing(s * 1.91, 2.92, 5.25, 6.42, 0.078, 0.082, EDGE, 8)

    # Dorsal spine airbrake sitting cleanly on the aft central deck between the fins.
    b.add_airbrake(3.30, 4.95, 0.43, 0.36, 0.26, thick=0.045, max_deg=38.0)

    # Zero-clipping all-moving stabilators & twin outward-canted vertical fins.
    b.add_tailplanes([(1.49, 4.43, 8.06), (3.91, 6.76, 7.62)], y_base=-0.12, thickness=0.128, root_clear=0.12)
    b.add_vertical_fins((1.51, 0.031, 2.44, 6.62, 0.159), (1.91, 2.94, 5.38, 6.94, 0.085))
    return b.build()


def build_mig31():
    """MiG-31 Foxhound: massive Mach 2+ heavy interceptor with squared-off ramp intakes
    and tall diverter plates, tandem framed canopy, chin IRST fairing, mid-span wing fences,
    twin ventral fins, huge articulated D-30F6 nozzles, dorsal airbrake, and tall twin fins."""
    b = BlenderJetBuilder("mig31")
    # Heavy, muscular squared-off Mach 2+ interceptor fuselage (nose=-11.35m).
    b.add_loft(
        [
            (-11.35, -0.18, 0.02, 0.02, 0.02),
            (-10.87, -0.15, 0.043, 0.048, 0.048),
            (-10.10, -0.10, 0.36, 0.36, 0.36),
            ( -8.60,  0.00, 0.66, 0.66, 0.62),
            ( -7.20,  0.06, 0.82, 0.78, 0.72),
            ( -4.20,  0.08, 1.00, 0.94, 0.82),
            ( -2.40,  0.02, 1.14, 0.96, 0.86),
            (  1.20,  0.00, 1.94, 0.90, 0.84),
            (  6.80, -0.06, 2.00, 0.88, 0.82),
            (  8.95, -0.12, 1.72, 0.64, 0.62),
        ],
        sides=24, shape_top=0.64, shape_bot=0.58, dorsal_ridge=0.05,
        mat_id=SKIN, subdiv=1, sharp_deg=35.0,
    )
    # Iconic tandem heavily-framed interceptor canopy + long heavy dorsal spine.
    b.add_canopy(-7.86, 0.81, 4.50, 0.532, 0.73, frame_pos=(0.20, 0.438, 0.57, 0.88), spine_end=7.5)

    # Massive squared-off ramp intakes + huge articulated D-30F6 nozzles (nozzle=(1.05, -0.24, 10.10), r=0.73).
    b.add_round_nozzles(
        1.05, -0.24, 10.10, 0.73,
        -3.30, -0.22, 0.98, 1.00,
        intake_shape=0.24, intake_rake=0.65, petals=18, lean=0.092, expand_deg=11.0,
    )

    for s in (-1, 1):
        # Tall vertical boundary-layer diverter plates ahead of the squared-off ramp intakes.
        b.add_loft(
            [(-3.52, -0.195, 0.044, 1.015), (-2.41, -0.19, 0.069, 1.038)],
            x_offset=s * 1.14, sides=8, shape_top=0.27, shape_bot=0.27, rake_front=0.65, subdiv=0,
        )
        # Squared-off dorsal intake ramp bleed vents, raised fin roots, and fin-tip sensor pods.
        b.add_loft(
            [(-2.45, 0.80, 0.42, 0.032), (-1.45, 0.81, 0.42, 0.032)],
            x_offset=s * 1.56, sides=8, shape_top=0.30, mat_id=EDGE, subdiv=0,
        )
        b.fairing(s * 1.74, 0.34, 1.66, 9.37, 0.337, 0.419)
        b.fairing(s * 1.91, -0.129, 4.90, 9.34, 0.234, 0.260)
        b.fairing(s * 2.114, 4.214, 7.50, 8.52, 0.092, 0.110, EDGE)

    # Retractable chin IRST fairing & optical sensor window under forward fuselage.
    b.fairing(0.0, -0.738, -7.21, -5.58, 0.211, 0.180)
    b.fairing(0.0, -0.808, -7.17, -6.79, 0.154, 0.103, SEAL)
    # Starboard belly GSh-6-23 rotary cannon fairing.
    b.fairing(0.95, -0.76, -1.80, 1.40, 0.13, 0.11, EDGE, 8)

    # Broad dorsal spine airbrake forward of fin_z=3.30.
    b.add_airbrake(1.10, 3.20, 0.96, 0.46, 0.44, thick=0.050, max_deg=36.0)

    # High-mounted swept Mach 2+ interceptor wings (tip=(6.73, 0.0, 4.62)).
    b.add_wing_with_controls(
        [
            (0.95, -2.42, 4.70),
            (2.05, -1.60, 4.68),
            (4.60,  1.37, 4.65),
            (6.73,  3.27, 4.62),
        ],
        y_root=0.14, dihedral=-0.035, thickness_ratio=0.044,
    )
    # Iconic upper-wing boundary-layer fences.
    for s in (-1, 1):
        b.add_loft(
            [(0.43, 0.123, 0.020, 0.094), (0.81, 0.160, 0.031, 0.179), (3.99, 0.126, 0.024, 0.094)],
            x_offset=s * 3.85, sides=8, mat_id=SKIN, subdiv=0, sharp_deg=30.0,
        )

    # Zero-clipping all-moving stabilators, tall twin vertical fins, and twin ventral strakes.
    b.add_tailplanes([(1.78, 5.80, 10.14), (4.42, 9.03, 9.80)], y_base=-0.16, thickness=0.11, root_clear=0.14)
    b.add_vertical_fins((1.78, 0.12, 3.16, 9.01, 0.14), (2.12, 4.27, 7.64, 9.53, 0.07))
    b.add_vertical_fins((1.72, -0.68, 5.00, 8.55, 0.08), (1.92, -1.78, 7.50, 8.60, 0.04), movable=False)
    return b.build()


def build_su35():
    """Su-35S Flanker-E: iconic drooping swan-neck nose & long rear tail sting, offset IRST
    ball, blended sweeping LERX, wingtip Khibiny ECM pods + nav lights, twin underslung
    nacelles with articulated AL-41F1S nozzles, iconic large dorsal spine airbrake,
    zero-clipping stabilators, twin vertical fins & ventral strakes."""
    b = BlenderJetBuilder("su35")
    # Iconic drooping swan-neck nose (-10.95m) flowing smoothly into the long central tail sting (+10.95m).
    b.add_loft(
        [
            (-10.95, -0.36, 0.02, 0.02, 0.02),
            ( -9.60, -0.18, 0.36, 0.35, 0.35),
            ( -8.10, -0.02, 0.62, 0.62, 0.58),
            ( -6.50,  0.08, 0.78, 0.75, 0.68),
            ( -4.60,  0.12, 0.88, 0.78, 0.68),
            ( -2.40,  0.12, 1.16, 0.72, 0.58),
            (  0.40,  0.04, 1.68, 0.64, 0.44),
            (  3.80,  0.02, 1.76, 0.52, 0.34),
            (  5.90,  0.06, 0.82, 0.42, 0.32),
            (  7.60,  0.10, 0.46, 0.35, 0.28),
            ( 10.40,  0.06, 0.26, 0.22, 0.18),
            ( 10.95,  0.06, 0.05, 0.06, 0.05),
        ],
        sides=24, shape_top=0.96, shape_bot=0.88, dorsal_ridge=0.06,
        mat_id=SKIN, subdiv=1, sharp_deg=38.0,
    )
    # Offset starboard OLS-35 IRST ball & streamlined fairing ahead of windscreen.
    b.add_loft(
        [(-7.88, 0.64, 0.03, 0.03), (-7.74, 0.70, 0.11, 0.11), (-7.56, 0.66, 0.08, 0.08)],
        x_offset=0.19, sides=12, mat_id=SEAL, subdiv=0, sharp_deg=60.0,
    )
    b.fairing(0.19, 0.686, -7.76, -7.07, 0.188, 0.180)
    # High-visibility Flanker bubble canopy + long sculpted dorsal spine.
    b.add_canopy(-7.52, 0.74, 3.83, 0.55, 0.88, frame_pos=(0.245,), spine_end=5.4)
    # Starboard LERX GSh-30-1 30mm cannon barrel fairing.
    b.fairing(1.22, 0.20, -4.10, -2.25, 0.105, 0.092, EDGE, 8)

    # Iconic large Flanker dorsal spine airbrake right behind the cockpit (forward of fin_z=2.60).
    b.add_airbrake(-1.35, 1.65, 0.96, 0.48, 0.42, thick=0.052, max_deg=42.0)

    # Twin widely-spaced underslung nacelles + articulated AL-41F1S nozzles (nozzle=(1.48, -0.37, 8.82), r=0.59).
    b.add_round_nozzles(
        1.48, -0.37, 8.82, 0.59,
        -2.02, -0.50, 0.78, 0.68,
        intake_shape=0.32, intake_rake=0.62, petals=16, lean=0.18, expand_deg=11.0,
    )

    # Long sweeping blended LERX & large Flanker planform wings (tip=(7.35, 0.0, 4.65)).
    b.add_wing_with_controls(
        [
            (0.60, -7.45, 6.60),
            (1.78, -4.13, 5.67),
            (2.48, -1.87, 5.23),
            (4.80,  0.63, 4.93),
            (7.35,  3.48, 4.65),
        ],
        y_root=0.02, dihedral=-0.015, thickness_ratio=0.044,
    )

    for s in (-1, 1):
        # Dorsal engine nacelle humps, tailplane actuator booms, fin-tip caps, and wingtip ECM pods + nav lights.
        b.fairing(1.43 * s, 0.146, -1.62, 7.61, 0.71, 0.454)
        b.fairing(1.96 * s, -0.13, 3.35, 8.69, 0.211, 0.235)
        b.fairing(2.01 * s, 3.61, 5.88, 7.08, 0.099, 0.131, EDGE)
        b.fairing(7.397 * s, -0.079, 3.02, 3.47, 0.049, 0.068, NAV, 8)
        b.add_loft(
            [
                (2.50, -0.08, 0.02, 0.02),
                (2.95, -0.08, 0.11, 0.13),
                (5.25, -0.08, 0.10, 0.12),
                (5.55, -0.08, 0.03, 0.03),
            ],
            x_offset=7.30 * s, sides=12, mat_id=SKIN, subdiv=0, sharp_deg=42.0,
        )

    # Rear tail sting fairing & dielectric tailcone cap.
    b.fairing(0.0, 0.142, 7.47, 10.44, 0.32, 0.227)
    b.fairing(0.0, 0.077, 10.18, 10.91, 0.121, 0.129, EDGE)

    # Zero-clipping all-moving stabilators, tall twin vertical fins, and twin ventral strakes.
    b.add_tailplanes([(1.78, 4.68, 9.46), (4.91, 8.10, 8.71)], y_base=-0.16, thickness=0.10, root_clear=0.14)
    b.add_vertical_fins((1.86, -0.05, 2.38, 7.80, 0.13), (2.01, 3.72, 6.21, 8.00, 0.07))
    b.add_vertical_fins((1.95, -0.45, 4.00, 7.10, 0.08), (2.20, -1.65, 6.65, 7.47, 0.04), movable=False)
    return b.build()


def build_su57():
    """Su-57 Felon: wide, flat stealth lifting-body fuselage with crisp creased chines,
    widely separated dorsal engine humps, stealth cheek intakes, offset IRST ball,
    long tail sting, twin articulated variable-area nozzles, dorsal airbrake,
    zero-clipping stabilators, and canted all-moving twin vertical fins."""
    b = BlenderJetBuilder("su57")
    # Wide, flat stealth lifting-body fuselage with crisp creased chines (nose=-10.05m, tail sting=+10.05m).
    b.add_loft(
        [
            (-10.05, -0.20, 0.02, 0.02, 0.02),
            ( -8.80, -0.10, 0.42, 0.28, 0.22),
            ( -7.20, -0.02, 0.76, 0.50, 0.36),
            ( -5.40,  0.02, 1.02, 0.68, 0.46),
            ( -4.20,  0.04, 1.48, 0.74, 0.48),
            ( -2.05,  0.05, 2.54, 0.64, 0.44),
            (  2.30,  0.02, 2.75, 0.60, 0.42),
            (  5.25,  0.00, 2.36, 0.44, 0.34),
            (  6.35,  0.02, 1.38, 0.32, 0.26),
            (  7.80,  0.05, 0.56, 0.28, 0.22),
            ( 10.05,  0.06, 0.16, 0.14, 0.12),
        ],
        sides=24, shape_top=1.15, shape_bot=0.72, chine=0.25, dorsal_ridge=0.05,
        mat_id=SKIN, subdiv=1, sharp_deg=36.0, crease_chine=True,
    )
    # Sleek stealth canopy + low-profile dorsal spine.
    b.add_canopy(-6.96, 0.61, 3.72, 0.53, 0.86, frame_pos=(0.24,), spine_end=5.0)
    # Offset starboard 101KS-V IRST fairing & optical dome ahead of windscreen.
    b.fairing(0.205, 0.654, -7.42, -6.61, 0.189, 0.168)
    b.fairing(0.205, 0.697, -7.46, -7.14, 0.136, 0.129, SEAL)

    # Dorsal spine airbrake recessed cleanly between the widely separated engine humps (forward of fin_z=3.60).
    b.add_airbrake(-0.45, 2.10, 0.78, 0.46, 0.38, thick=0.046, max_deg=38.0)

    # Stealth cheek intakes + widely separated articulated variable-area nozzles (nozzle=(1.63, -0.28, 8.46), r=0.56).
    b.add_round_nozzles(
        1.63, -0.28, 8.46, 0.56,
        -2.86, -0.40, 0.78, 0.64,
        intake_shape=0.31, intake_rake=0.60, petals=16, lean=0.35, sweep=0.25, expand_deg=10.5,
    )

    for side in (-1, 1):
        # Widely separated dorsal engine humps, LEVCON/tailboom fairings, and outer wing-root bays.
        b.add_loft(
            [
                (-2.51, 0.190, 0.175, 0.110),
                ( 0.95, 0.205, 0.604, 0.426),
                ( 4.34, 0.145, 0.690, 0.447),
                ( 6.51, 0.061, 0.570, 0.324),
                ( 7.32, -0.110, 0.410, 0.190),
            ],
            x_offset=side * 1.63, sides=16,
        )
        # LEVCON hinge-line accent edge along forward cheek LERX.
        b.fairing(side * 1.98, 0.10, -4.35, -2.55, 0.14, 0.085, EDGE, 8)
        b.fairing(side * 2.33, -0.046, 3.54, 8.35, 0.312, 0.234)
        b.fairing(side * 3.13, -0.112, -0.94, 3.69, 0.303, 0.213)

    # Long stealth rear tail sting fairing & dielectric cap.
    b.fairing(0.0, 0.071, 7.63, 10.05, 0.357, 0.246)
    b.fairing(0.0, 0.065, 9.65, 10.08, 0.115, 0.105, EDGE, 8)

    # Wide blended stealth diamond-trapezoidal wings (tip=(7.05, 0.0, 3.75)).
    b.add_wing_with_controls(
        [
            (0.75, -7.30, 6.10),
            (2.75, -2.43, 5.62),
            (5.20,  0.30, 4.62),
            (7.05,  2.36, 3.75),
        ],
        y_root=0.02, dihedral=-0.01, thickness_ratio=0.042,
    )

    # Zero-clipping all-moving stabilators & canted all-moving twin vertical fins.
    b.add_tailplanes([(2.04, 4.10, 9.24), (5.04, 7.46, 8.03)], y_base=-0.12, thickness=0.10, root_clear=0.14)
    b.add_vertical_fins((2.12, 0.00, 3.55, 7.52, 0.12), (3.39, 2.38, 6.25, 7.75, 0.06), all_moving=True)
    return b.build()


BUILDERS = {
    "mig29": build_mig29,
    "mig31": build_mig31,
    "su35": build_su35,
    "su57": build_su57,
}
