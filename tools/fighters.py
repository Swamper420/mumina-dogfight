"""Original low-poly airframes. Coordinates in metres, nose along -Z."""
import numpy as np

from surfaces import Model, RIGHT

SKIN, METAL, BLACK, GLASS = range(4)


class Mesh:
    def __init__(self):
        self.faces = []
        self.material = []
        self.controls = []

    def face(self, points, material=SKIN):
        for i in range(1, len(points) - 1):
            self.faces.append((points[0], points[i], points[i + 1]))
            self.material.append(material)

    def loft(self, stations, x=0, shape=1., material=SKIN, sides=16, rake=0.):
        """Join cross sections (z, centre height, half-width, half-height).
        Low exponents square off the intakes and the Foxhound fuselage.
        """
        angle = np.arange(sides) * (2 * np.pi / sides)
        def curve(a):
            return np.sign(a) * abs(a) ** shape
        u, v = curve(np.cos(angle)), curve(np.sin(angle))
        for i, (z, y, w, h) in enumerate(stations):
            ring = np.stack((x + w*u, y + h*v, z - rake*h*v if i == 0 else np.full(sides, z)), axis=1)
            if i == 0:
                self.face(ring[::-1], material)
            else:
                for j in range(sides):
                    self.face([last[j-1], last[j], ring[j], ring[j-1]], material)
            last = ring
        self.face(last, material)

    def panel(self, corners, thickness, hinge=None):
        """A tapered solid with a sharp trailing edge."""
        start = len(self.faces)
        p = np.array(corners)
        d = np.asarray(thickness) * np.array([.4, .4, .12, .12])[:, None]
        if np.cross(p[1]-p[0], p[2]-p[0]) @ thickness < 0:
            p, d = p[::-1], d[::-1]
        a, b = p + d, p - d
        self.face(a)
        self.face(b[::-1])
        for i in range(4):
            self.face([a[i-1], b[i-1], b[i], a[i]])
        if hinge:
            self.controls.append((start, len(self.faces), hinge))

    def cockpit(self, front, base, length, height):
        # A smoked bubble with a windscreen bow and a raised spine behind it.
        shape = [(0., .05), (.18, .77), (.34, 1.), (.55, .97), (.8, .68), (1., .08)]
        self.loft([(front+t*length, base, .5*k, height*k) for t, k in shape], material=GLASS)
        self.loft([(front+t*length, base, .457, height*.91) for t in (.245, .272)])

    def engines(self, nozzle, intake, flat=False):
        x, y, z, r = nozzle
        start, top, w, h = intake
        for sign in (-1, 1):
            # Recessed inlet, trunk and exhaust petals.
            self.loft([(start, top, w, h), (start+.42, top, w+.05, h+.03),
                       (1., y, r+.27, r+.24), (z-2., y, r+.21, r+.18),
                       (z-1., y, r+.12, r+.1)], x*sign, .48, rake=.46)
            self.loft([(start-.03, top, w*.91, h*.86), (start+.3, top, w*.91, h*.86)],
                      x*sign, .48, BLACK, rake=.535)
            width, shape = (.76, .25) if flat else (r, 1.)
            self.loft([(z-1.6, y, r+.19, r+.16), (z-.9, y, width+.11, r+.12),
                       (z, y, width, r)], x*sign, shape, METAL, 24)
            self.loft([(z-.2, y, width*.88, r*.86), (z+.01, y, width*.89, r*.86)],
                      x*sign, shape, BLACK, 24)

    def wings(self, stations, tail):
        """Wing planform stations give span, leading edge and trailing edge."""
        for s in (-1, 1):
            def section(station):
                x, front, back = station
                return np.array([[s*x, 0, z] for z in (front, back - .22*(back-front), back)])
            for i, (a, b) in enumerate(zip(stations, stations[1:])):
                p, q = section(a), section(b)
                self.panel([p[0], q[0], q[1], p[1]], [0, .22, 0])
                hinge = None
                if i > 0:
                    hinge = (p[1], (q[1]-p[1])*s, [0, -22*s, 0, 18])
                self.panel([p[1], q[1], q[2], p[2]], [0, .09, 0], hinge)
            # All-moving differential tailplanes.
            pts = [(s*x, -.16, z) for x, z in tail]
            pivot = np.mean(pts, axis=0)
            self.panel(pts, [0, .16, 0], (pivot, RIGHT, [-21, -9*s, 0, 0]))

    def fins(self, root, tip):
        for s in (-1, 1):
            def edges(station):
                x, y, front, back = station
                return np.array([[x*s, y, z] for z in (front, .31*front+.69*back, back)])
            a, b = edges(root), edges(tip)
            self.panel([a[0], b[0], b[1], a[1]], [.18, 0, 0])
            self.panel([a[1], b[1], b[2], a[2]], [.10, 0, 0],
                       (a[1], b[1]-a[1], [0, 0, 24, 22*s]))

    def model(self):
        v = np.array(self.faces)
        n = np.cross(v[:, 1]-v[:, 0], v[:, 2]-v[:, 0])
        n /= np.linalg.norm(n, axis=1, keepdims=True)
        model = Model(v.reshape(-1, 3), n.repeat(3, axis=0), np.repeat(self.material, 3))
        for start, end, hinge in self.controls:
            which = np.zeros(len(v), bool)
            which[start:end] = True
            model.hang(which, *hinge)
        return model


def f22():
    m = Mesh()
    # Broad chines, shoulder intakes, diamond wings and rectangular exhausts.
    m.loft([(-9.45, -.12, .035, .03), (-8., -.06, .52, .35), (-6.3, 0, .84, .61),
            (-4.2, 0, 1.15, .81), (-3.4, 0, 1.85, .62), (0., .04, 2.26, .63),
            (3.8, 0, 2.22, .58), (6.6, 0, 1.8, .28)], shape=1.35)
    m.cockpit(-6.8, .49, 3.8, .87)
    m.engines((.94, -.12, 7.72, .43), (-3.72, -.24, .81, .59), flat=True)
    m.wings([(.6, -6.9, 6.), (2., -2.95, 6.1), (4.9, .06, 4.12), (6.78, 2.05, 2.98)],
            [(1.72, 4.36), (4.35, 7.15), (4.35, 7.92), (1.76, 9.45)])
    m.fins((1.79, .04, 1.92, 6.97), (3.22, 3.16, 5.63, 7.28))
    return m.model()


def mig31():
    m = Mesh()
    # Long radome, tandem cockpits, high-mounted wings and tall slab tails.
    m.loft([(-11.35, -.18, .04, .04), (-9., 0, .61, .65), (-7.68, .06, .78, .77),
            (-4., .1, .95, .95), (-2.4, 0, 1.23, .98), (1., 0, 1.91, .88),
            (6.8, -.06, 1.99, .89), (9., -.12, 1.72, .66)], shape=.62)
    m.cockpit(-7.86, .73, 2.32, .8)
    m.cockpit(-5.66, .91, 2.09, .66)
    m.engines((1.05, -.24, 10.1, .73), (-3.3, -.22, .98, 1.01))
    m.wings([(.87, -2.42, 4.7), (2., -1.6, 4.68), (4.6, 1.37, 4.65), (6.73, 3.27, 4.62)],
            [(1.75, 5.8), (4.42, 9.03), (4.42, 9.8), (1.8, 10.51)])
    m.fins((1.78, .12, 3.16, 9.01), (2.12, 4.27, 7.64, 9.53))
    for s in (-1, 1):
        m.panel([(s*1.72, -.64, 5.), (s*1.91, -1.79, 7.5),
                 (s*1.91, -1.79, 8.6), (s*1.72, -.64, 8.55)], [.13, 0, 0])
    return m.model()


def su35():
    m = Mesh()
    # Curved wing roots, widely spaced engines, tip rails and a long tail sting.
    m.loft([(-10.95, -.34, .03, .03), (-9., -.12, .54, .53), (-7.45, .05, .73, .72),
            (-5.1, .11, .83, .77), (-2.6, .14, 1.05, .72), (.3, .04, 1.66, .62),
            (4., 0, 1.75, .48), (6.1, .08, .74, .4), (7.4, .1, .43, .35),
            (10.46, .06, .25, .21), (10.95, .06, .06, .07)])
    m.cockpit(-7.52, .65, 3.92, .91)
    m.engines((1.48, -.37, 8.82, .59), (-2.02, -.51, .79, .7))
    m.wings([(.58, -7.5, 6.8), (1.78, -4.13, 5.67), (2.48, -1.87, 5.23),
             (4.8, .63, 4.93), (7.35, 3.48, 4.65)],
            [(1.76, 4.68), (4.91, 8.1), (4.91, 8.71), (1.79, 9.46)])
    m.fins((1.86, -.05, 2.38, 7.8), (2.01, 3.72, 6.21, 8.0))
    for s in (-1, 1):
        m.loft([(2.56, 0, .02, .02), (3., 0, .11, .14), (5.45, 0, .09, .11)], 7.24*s, sides=8)
        m.panel([(1.95*s, -.45, 4.), (2.2*s, -1.65, 6.65),
                 (2.2*s, -1.65, 7.47), (1.95*s, -.45, 7.1)], [.14, 0, 0])
    return m.model()


def su57():
    m = Mesh()
    # Flattened centrebody, swept outer wings, short splayed fins.
    m.loft([(-10.05, -.19, .035, .03), (-8., -.06, .68, .44), (-6., 0, .87, .65),
            (-4.45, .04, 1.31, .75), (-2.08, .06, 2.53, .62), (2.3, .02, 2.75, .58),
            (5.25, 0, 2.36, .44), (6.2, 0, 1.41, .32), (7.69, .05, .55, .28),
            (10.05, .06, .23, .18)], shape=1.28)
    m.cockpit(-6.96, .54, 3.72, .84)
    m.engines((1.63, -.28, 8.46, .56), (-2.86, -.41, .78, .67))
    m.wings([(.7, -7.35, 6.15), (2.84, -2.43, 5.62), (5.45, .52, 4.49), (7.05, 2.36, 3.75)],
            [(2.02, 4.1), (5.04, 7.46), (5.04, 8.03), (2.15, 9.24)])
    m.fins((2.12, 0, 3.55, 7.52), (3.39, 2.38, 6.25, 7.75))
    return m.model()


FIGHTERS = [f22, mig31, su35, su57]
