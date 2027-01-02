"""High-craft, zero-clipping Blender procedural builders for Western agile / canard-delta jets:
F-16C Viper, Eurofighter Typhoon, Dassault Rafale, and JAS 39 Gripen.

Game coordinate convention: +X right, +Y up, -Z forward (nose at -Z, nozzles at +Z).
"""

from jets_common import BlenderJetBuilder, SKIN, METAL, BLACK, GLASS, SEAL, EDGE, NAV


def build_f16():
    """F-16C Fighting Falcon (Viper): sleek blended lifting-body fuselage, ventral smiling
    chin intake, frameless teardrop bubble canopy, cropped-delta wings with tip rails,
    twin split rear speedbrakes on the tail strakes, and variable-area F110 petal nozzle."""
    b = BlenderJetBuilder("f16")

    # Sleek blended Viper fuselage (24-sided) with crisp nose radome and curved LERX shoulders
    b.add_loft(
        [
            (-7.50, -0.160, 0.018, 0.018, 0.018),
            (-7.18, -0.148, 0.042, 0.040, 0.040),
            (-6.50, -0.100, 0.320, 0.310, 0.290),
            (-5.25, -0.020, 0.565, 0.525, 0.440),
            (-3.80,  0.040, 0.815, 0.620, 0.480),
            (-2.10,  0.040, 1.180, 0.660, 0.520),
            ( 0.40,  0.020, 1.320, 0.660, 0.560),
            ( 3.20,  0.000, 1.140, 0.620, 0.560),
            ( 5.20, -0.080, 0.810, 0.575, 0.535),
            ( 6.00, -0.120, 0.710, 0.545, 0.525),
        ],
        sides=24, shape_top=0.92, shape_bot=0.86, chine=0.15, dorsal_ridge=0.04,
        mat_id=SKIN, subdiv=1, sharp_deg=38.0,
    )

    # Iconic frameless high-visibility Viper bubble canopy (rear bow only) + sleek dorsal spine
    b.add_canopy(-5.15, 0.53, 3.21, 0.50, 0.83, frame_pos=(0.76,), spine_end=4.55)

    # Ventral smiling chin intake (f16-specific lip shaping in jets_common.intake)
    b.intake(
        0.0,
        [
            (-3.38, -0.74, 0.65, 0.42),
            (-2.87, -0.71, 0.70, 0.46),
            (-0.25, -0.53, 0.76, 0.53),
            ( 3.40, -0.26, 0.76, 0.57),
            ( 5.96, -0.14, 0.69, 0.65),
        ],
        shape=0.77, rake=0.32,
    )
    # Boundary-layer diverter splitter fairing tucked above the upper intake lip
    b.add_loft(
        [
            (-3.46, -0.44, 0.42, 0.032, 0.028),
            (-2.82, -0.42, 0.48, 0.036, 0.030),
            (-2.15, -0.40, 0.46, 0.032, 0.026),
        ],
        sides=10, shape_top=0.35, shape_bot=0.35, mat_id=EDGE, subdiv=0, sharp_deg=34.0,
    )

    # Shoulder strakes tapering into the twin split rear speedbrake housings
    for side in (-1, 1):
        b.add_loft(
            [
                (-4.30,  0.030, 0.035, 0.038),
                (-2.45,  0.025, 0.320, 0.115),
                ( 0.05,  0.010, 0.500, 0.185),
                ( 3.80, -0.025, 0.410, 0.175),
                ( 5.92, -0.100, 0.250, 0.120),
                ( 6.48, -0.100, 0.155, 0.068),
            ],
            x_offset=side * 0.88, sides=14, shape_top=0.68, shape_bot=0.54,
        )
        b.fairing(side * 0.88, -0.10, 5.55, 6.50, 0.165, 0.082, EDGE)

    # Twin split rear speedbrakes on the tail strakes (clear of nozzle shroud & stabilators)
    b.add_airbrake(
        z_hinge=5.48, z_rear=6.42, y_top=-0.01,
        w_front=0.145, w_rear=0.115, thick=0.040, max_deg=38.0,
        x_offset=0.88, mirror=True,
    )

    # Port-side M61A1 Vulcan 20mm rotary cannon fairing and recessed dark muzzle port
    b.fairing(-0.79, 0.15, -2.58, -0.38, 0.165, 0.140)
    b.fairing(-0.79, 0.19, -2.62, -2.20, 0.092, 0.075, SEAL)

    # Variable-area animated F110/F100 petal nozzle (exact match to rules/src/planes.rs)
    b.add_petal_nozzle(0.0, -0.14, 7.25, 0.56, petals=15, expand_deg=10.0)

    # Cropped-delta mid-wings with smooth LERX transition & zero-clipping flaperons
    b.add_wing_with_controls(
        [
            (0.58, -4.40, 3.60),
            (1.38, -1.65, 3.50),
            (3.30,  0.35, 3.32),
            (4.98,  1.88, 3.12),
        ],
        y_root=0.02, dihedral=0.0, thickness_ratio=0.042,
    )
    b.rails(4.96, 0.02, 1.10, 3.55)

    # All-moving horizontal stabilators with generous root clearance outboard of speedbrake strakes
    b.add_tailplanes(
        [(0.94, 4.12, 6.68), (2.95, 5.75, 6.40)],
        y_base=-0.10, thickness=0.09, root_clear=0.12,
    )

    # Single tall swept vertical fin, dorsal root fairing, ECM tailcone & RWR tip pod
    b.add_vertical_fins(
        (0.0, 0.36, 1.95, 6.45, 0.14),
        (0.0, 3.55, 5.15, 6.72, 0.06),
        mirror=False,
    )
    b.fairing(0.0, 0.69, 1.18, 6.56, 0.235, 0.220)
    b.fairing(0.0, 3.49, 4.92, 5.72, 0.094, 0.084, EDGE)
    b.add_loft(
        [
            (2.20, 0.56, 0.16, 0.22),
            (6.60, 0.42, 0.13, 0.18),
            (7.05, 0.40, 0.04, 0.06),
        ],
        sides=12, mat_id=SKIN, subdiv=0, sharp_deg=38.0,
    )

    # Twin canted ventral stability fins
    b.add_vertical_fins(
        (0.46, -0.52, 3.55, 5.75, 0.06),
        (0.82, -1.24, 4.85, 5.85, 0.03),
        mirror=True, movable=False,
    )
    return b.build()


def build_typhoon():
    """Eurofighter Typhoon: slender supersonic fuselage, long-coupled forward canards,
    PIRATE IRST sensor, twin-barrel chin intake with splitter, dorsal spine airbrake,
    clean delta wing with DASS wingtip pods, and twin close-set EJ200 petal nozzles."""
    b = BlenderJetBuilder("typhoon")

    # Slender high-speed fuselage (24-sided) tapering cleanly into twin engine nacelles
    b.add_loft(
        [
            (-7.89, -0.140, 0.020, 0.020, 0.020),
            (-7.52, -0.120, 0.085, 0.080, 0.080),
            (-6.98, -0.085, 0.325, 0.310, 0.300),
            (-5.44, -0.020, 0.580, 0.540, 0.490),
            (-4.20,  0.060, 0.690, 0.620, 0.560),
            (-2.51,  0.120, 0.760, 0.690, 0.600),
            (-1.60,  0.180, 0.870, 0.680, 0.620),
            ( 1.00,  0.230, 1.040, 0.620, 0.650),
            ( 4.50,  0.200, 1.020, 0.550, 0.540),
            ( 5.63,  0.190, 0.950, 0.460, 0.490),
        ],
        sides=24, shape_top=0.92, shape_bot=0.72, dorsal_ridge=0.03,
        mat_id=SKIN, subdiv=1, sharp_deg=38.0,
    )

    # High-visibility bubble canopy with windscreen bow + smooth dorsal spine
    b.add_canopy(-5.15, 0.52, 3.10, 0.47, 0.77, frame_pos=(0.24,), spine_end=4.55)

    # PIRATE IRST optical housing on the port forward nose cheek
    b.fairing(-0.34, 0.446, -5.42, -4.32, 0.160, 0.165)
    b.fairing(-0.34, 0.490, -5.46, -5.19, 0.110, 0.102, SEAL)
    # Subtle starboard retractable refueling probe bay blister
    b.fairing(0.42, 0.34, -5.30, -4.05, 0.085, 0.075, SKIN, 10)

    # Dedicated dorsal spine airbrake cleanly behind the canopy and ahead of the vertical fin
    b.add_airbrake(
        z_hinge=-1.20, z_rear=0.55, y_top=0.84,
        w_front=0.34, w_rear=0.27, thick=0.045, max_deg=38.0,
    )

    # Iconic rectangular chin intake trunk with central vertical splitter plate & diverter
    b.intake(
        0.0,
        [
            (-2.99, -0.48, 0.93, 0.43),
            (-2.30, -0.48, 0.99, 0.47),
            ( 0.19, -0.36, 1.05, 0.51),
            ( 3.85, -0.06, 0.96, 0.46),
            ( 5.49,  0.18, 0.82, 0.39),
        ],
        shape=0.26, rake=0.66,
    )
    b.add_loft(
        [
            (-3.04, -0.47, 0.034, 0.45),
            (-2.38, -0.47, 0.042, 0.46),
        ],
        sides=8, shape_top=0.23, shape_bot=0.23, rake_front=0.66, subdiv=0,
    )
    # Boundary-layer diverter plate above the chin intake lip
    b.add_loft(
        [
            (-3.26, -0.06, 0.72, 0.028, 0.028),
            (-2.40, -0.05, 0.78, 0.030, 0.030),
        ],
        sides=8, shape_top=0.25, shape_bot=0.25, mat_id=EDGE, subdiv=0, sharp_deg=30.0,
    )

    # Twin close-set EJ200 variable-area petal nozzles & blended engine fairings
    for s in (-1, 1):
        b.add_petal_nozzle(s * 0.51, 0.20, 6.83, 0.37, petals=14, expand_deg=10.0)
        b.fairing(s * 0.51, 0.22, 0.71, 5.88, 0.505, 0.535)
        # Canard actuator blister cleanly inboard of canard root
        b.fairing(s * 0.68, 0.055, -4.92, -3.76, 0.095, 0.098, EDGE)

    # Long-coupled forward canards with generous root clearance (zero fuselage clipping!)
    b.add_tailplanes(
        [(0.68, -5.42, -3.72), (2.02, -4.05, -3.61)],
        y_base=0.06, thickness=0.092, canard=True, root_clear=0.12,
    )

    # Clean 53-deg delta wing with zero-clipping elevons & wingtip DASS ECM pods
    b.add_wing_with_controls(
        [
            (0.65, -2.05, 4.97),
            (1.25, -1.47, 4.93),
            (3.18,  0.56, 4.76),
            (5.28,  2.88, 4.49),
        ],
        y_root=-0.19, dihedral=-0.005, thickness_ratio=0.044, elevon=True,
    )
    b.rails(5.26, -0.21, 2.51, 4.92, 0.11)

    # Subtle underwing elevon actuator fairings (clear of missile racks at x=2.2, 3.6)
    for s in (-1, 1):
        b.fairing(s * 1.65, -0.34, 2.45, 3.85, 0.065, 0.065, SKIN, 10)
        b.fairing(s * 2.90, -0.35, 2.65, 3.80, 0.060, 0.060, SKIN, 10)

    # Tall single vertical fin with base cooling scoop fairing & tip RWR pod
    b.add_vertical_fins(
        (0.0, 0.48, 1.30, 6.14, 0.17),
        (0.0, 3.52, 4.64, 6.97, 0.067),
        mirror=False,
    )
    b.fairing(0.0, 0.84, 1.57, 6.34, 0.174, 0.230)
    b.fairing(0.0, 3.46, 4.48, 5.33, 0.092, 0.081, EDGE)
    return b.build()


def build_rafale():
    """Dassault Rafale: sculpted blended French canard-delta, fixed starboard refueling
    probe, OSF nose electro-optics, semi-ventral kidney intakes, dorsal spine airbrake,
    close-coupled active canards, compound-sweep delta wing, and twin M88 petal nozzles."""
    b = BlenderJetBuilder("rafale")

    # Smooth sculptural area-ruled fuselage (24-sided) with blended chines
    b.add_loft(
        [
            (-7.62, -0.220, 0.020, 0.020, 0.020),
            (-7.22, -0.185, 0.115, 0.105, 0.100),
            (-6.64, -0.130, 0.370, 0.310, 0.300),
            (-5.18,  0.000, 0.600, 0.520, 0.480),
            (-3.82,  0.060, 0.710, 0.650, 0.580),
            (-2.02,  0.080, 0.820, 0.710, 0.620),
            ( 0.00,  0.030, 1.150, 0.650, 0.580),
            ( 2.43,  0.010, 1.260, 0.590, 0.560),
            ( 5.32, -0.090, 1.180, 0.430, 0.480),
        ],
        sides=24, shape_top=0.94, shape_bot=0.80, chine=0.10, dorsal_ridge=0.03,
        mat_id=SKIN, subdiv=1, sharp_deg=38.0,
    )

    # Frameless-look bubble canopy with single forward arch + smooth dorsal spine
    b.add_canopy(-4.83, 0.56, 3.04, 0.49, 0.79, frame_pos=(0.22,), spine_end=4.35)

    # Iconic fixed bent refueling probe on the starboard cheek
    b.add_loft(
        [
            (-6.97, 0.50, 0.042, 0.042),
            (-6.36, 0.51, 0.048, 0.045),
            (-5.65, 0.25, 0.056, 0.060),
            (-5.08, 0.23, 0.110, 0.130),
            (-4.52, 0.23, 0.060, 0.080),
        ],
        x_offset=0.625, sides=10, subdiv=0,
    )
    b.fairing(0.625, 0.50, -7.12, -6.76, 0.078, 0.073, EDGE)

    # OSF (Optronique Secteur Frontal) dual-aperture sensor pod ahead of windscreen
    b.fairing(0.0, 0.565, -5.31, -4.47, 0.162, 0.135)
    b.fairing(-0.07, 0.625, -5.33, -5.03, 0.095, 0.082, SEAL)
    b.fairing( 0.07, 0.615, -5.29, -5.04, 0.072, 0.066, EDGE)

    # Dedicated dorsal spine airbrake cleanly behind the canopy and ahead of the vertical fin
    b.add_airbrake(
        z_hinge=-1.05, z_rear=0.45, y_top=0.78,
        w_front=0.33, w_rear=0.26, thick=0.045, max_deg=38.0,
    )

    # Semi-ventral kidney intakes, dorsal shoulder fairings & twin M88 variable-area nozzles
    for s in (-1, 1):
        b.intake(
            s * 0.81,
            [
                (-2.82, -0.24, 0.46, 0.49),
                (-2.28, -0.20, 0.55, 0.57),
                ( 0.54, -0.14, 0.67, 0.67),
                ( 3.64, -0.14, 0.62, 0.65),
                ( 5.33, -0.14, 0.50, 0.58),
            ],
            shape=0.78, rake=-0.36, sweep=0.33, lean=0.24,
        )
        b.add_petal_nozzle(s * 0.65, -0.14, 6.51, 0.48, petals=16, expand_deg=10.0)
        # Sleek shoulder fairing kept cleanly inboard of canard root
        b.fairing(s * 0.98, 0.17, -2.62, 0.55, 0.16, 0.16)

    # High-mounted close-coupled active canards with zero-clipping root & wing clearance
    b.add_tailplanes(
        [(1.04, -2.47, -0.50), (2.78, -1.06, -0.41)],
        y_base=0.24, thickness=0.100, canard=True, root_clear=0.12,
    )

    # Compound-sweep delta wing with subtle anhedral, zero-clipping elevons & MICA rails
    b.add_wing_with_controls(
        [
            (0.77, -1.92, 5.25),
            (1.54, -1.02, 5.16),
            (3.36,  0.98, 5.04),
            (5.34,  3.56, 4.92),
        ],
        y_root=-0.19, dihedral=-0.081, thickness_ratio=0.044, elevon=True,
    )
    b.rails(5.32, -0.56, 3.18, 5.59)

    # Swept single vertical fin, dorsal root strake & SPECTRA EW fin-tip pod
    b.add_vertical_fins(
        (0.0, 0.28, 0.97, 6.38, 0.19),
        (0.0, 3.11, 4.86, 6.32, 0.082),
        mirror=False,
    )
    b.fairing(0.0, 0.65, 1.64, 6.84, 0.184, 0.200)
    b.fairing(0.0, 2.96, 4.51, 6.52, 0.105, 0.148, EDGE)
    return b.build()


def build_gripen():
    """JAS 39 Gripen: ultra-sleek compact Swedish canard-delta with close-coupled high
    canards, lateral boxy canted intakes, dorsal spine airbrake, crisp delta wing with
    tip rails, tall slender single fin, and single RM12 variable-area petal nozzle."""
    b = BlenderJetBuilder("gripen")

    # Compact, slender Nordic fuselage (24-sided) with crisp nose radome & dorsal ridge
    b.add_loft(
        [
            (-7.05, -0.140, 0.018, 0.018, 0.018),
            (-6.68, -0.120, 0.082, 0.078, 0.075),
            (-6.00, -0.080, 0.300, 0.280, 0.260),
            (-4.70,  0.000, 0.540, 0.500, 0.440),
            (-3.20,  0.040, 0.660, 0.580, 0.500),
            (-1.20,  0.020, 0.850, 0.640, 0.540),
            ( 2.00,  0.000, 0.890, 0.620, 0.520),
            ( 4.60, -0.040, 0.770, 0.560, 0.500),
            ( 5.65, -0.080, 0.635, 0.520, 0.480),
        ],
        sides=24, shape_top=0.88, shape_bot=0.76, chine=0.08, dorsal_ridge=0.05,
        mat_id=SKIN, subdiv=1, sharp_deg=36.0,
    )

    # Sculpted Gripen bubble canopy with forward windscreen frame + sleek dorsal spine
    b.add_canopy(-4.70, 0.49, 2.87, 0.46, 0.76, frame_pos=(0.232,), spine_end=4.25)

    # Dedicated dorsal spine airbrake cleanly behind the canopy and ahead of the vertical fin
    b.add_airbrake(
        z_hinge=-1.10, z_rear=0.50, y_top=0.75,
        w_front=0.27, w_rear=0.21, thick=0.040, max_deg=38.0,
    )

    # Lateral rectangular canted side intakes with boundary-layer splitter plates & shoulder fairings
    for s in (-1, 1):
        b.intake(
            s * 0.917,
            [
                (-2.39, -0.142, 0.337, 0.42),
                (-1.81, -0.140, 0.380, 0.48),
                ( 0.57, -0.110, 0.410, 0.49),
                ( 3.40, -0.080, 0.305, 0.42),
                ( 4.83, -0.080, 0.155, 0.31),
            ],
            shape=0.29, rake=0.27, lean=0.16,
        )
        # Inboard intake splitter plate
        b.add_loft(
            [
                (-2.52, -0.14, 0.025, 0.39),
                (-1.90, -0.14, 0.032, 0.43),
            ],
            x_offset=s * 0.62, sides=8, shape_top=0.25, shape_bot=0.25,
            rake_front=0.27, mat_id=EDGE, subdiv=0, sharp_deg=30.0,
        )
        # Upper intake shoulder fairing kept cleanly inboard of canard root
        b.fairing(s * 0.80, 0.220, -2.61, 0.62, 0.170, 0.150)
        # Rear fuselage avionics / chaff-flare fairing
        b.fairing(s * 0.72, 0.012, 2.54, 5.86, 0.183, 0.220, EDGE)

    # Single RM12 / F414 variable-area petal nozzle (exact match to rules/src/planes.rs)
    b.add_petal_nozzle(0.0, -0.08, 6.75, 0.50, petals=14, expand_deg=10.0)

    # High-mounted close-coupled Gripen canards with zero-clipping root & wing clearance
    b.add_tailplanes(
        [(0.88, -2.75, -0.85), (2.30, -1.15, -0.60)],
        y_base=0.29, thickness=0.075, canard=True, root_clear=0.12,
    )

    # Clean compact delta wing with zero-clipping elevons & wingtip missile rails
    b.add_wing_with_controls(
        [
            (0.65, -1.35, 5.15),
            (1.25, -0.35, 5.05),
            (2.85,  1.80, 4.75),
            (4.20,  3.55, 4.45),
        ],
        y_root=-0.06, dihedral=-0.015, thickness_ratio=0.042, elevon=True,
    )
    b.rails(4.18, -0.114, 2.87, 4.87)

    # Tall slender single vertical fin with base dorsal fairing & RWR tip pod
    b.add_vertical_fins(
        (0.0, 0.34, 1.50, 6.15, 0.13),
        (0.0, 3.25, 4.95, 6.38, 0.06),
        mirror=False,
    )
    b.fairing(0.0, 0.66, 1.26, 6.29, 0.170, 0.184)
    b.fairing(0.0, 3.15, 4.63, 6.51, 0.086, 0.102, EDGE)
    return b.build()


BUILDERS = {
    "f16": build_f16,
    "typhoon": build_typhoon,
    "rafale": build_rafale,
    "gripen": build_gripen,
}
