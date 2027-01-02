"""Bake roads, frontages and building types. Uses the same coordinates as Land."""
from collections import Counter, defaultdict
from dataclasses import dataclass, replace
import heapq
import math
from pathlib import Path
import random
import struct

import numpy as np


DRIVE, GRAVEL, STREET, HIGHWAY, RAIL, YARD, APRON = range(7)
COTTAGE, DORMER, HIP, BARN, WORKS, FLATS, SHOP = range(7)
REACH = 16300  # Just inside the edge of the Finnish terrain.
OUTBUILDING = 60  # Square metres. Smaller ones get no yard, drive or garden.


def terrain(folder, cell):
    raw = np.fromfile(folder / "land.bin", dtype=np.uint8).reshape(2, 2048, 2048)
    n = raw[0].astype(np.int32) + 256 * raw[1].astype(np.int32)
    h = ((n >> 1) ^ -(n & 1)).cumsum(0).cumsum(1) % 65536 / 20 - 200

    def ground(p):
        u, v = p.real / cell + 1024, p.imag / cell + 1024
        if not (0 <= u < 2047 and 0 <= v < 2047):
            return -200
        i, j = int(u), int(v)
        x, y = u-i, v-j
        return float((h[j,i]*(1-x) + h[j,i+1]*x)*(1-y) + (h[j+1,i]*(1-x) + h[j+1,i+1]*x)*y)
    return ground


def direction(radians):
    return complex(math.cos(radians), math.sin(radians))


def dot(a, b):
    return (a*b.conjugate()).real


def closest(a, b, p):
    delta = b-a
    return a + delta*min(1, max(0, dot(p-a, delta)/max(1e-6,dot(delta,delta))))


def buckets(p, radius):
    for x in range(math.floor((p.real-radius)/64), math.floor((p.real+radius)/64)+1):
        for z in range(math.floor((p.imag-radius)/64), math.floor((p.imag+radius)/64)+1):
            yield x,z


@dataclass(frozen=True)
class Plot:
    center: complex
    axis: complex
    width: int
    depth: int
    height: int
    style: int
    seed: int
    way: int = 0
    wing: int = 0

    def overlaps(self, other, gap=1.):
        def reach(plot, axis):
            return abs(dot(axis, plot.axis))*plot.width/2 + abs(dot(axis, plot.axis*1j))*plot.depth/2
        return all(abs(dot(self.center-other.center, axis)) < reach(self,axis)+reach(other,axis)+gap
                   for axis in (self.axis, self.axis*1j, other.axis, other.axis*1j))

    def intersects(self, a, b, margin):
        # Clip the street to a rectangle expanded by its shoulder.
        a = (a-self.center)*self.axis.conjugate()
        b = (b-self.center)*self.axis.conjugate()
        lo, hi = 0, 1
        for start,end,r in [(a.real,b.real,self.width/2+margin),(a.imag,b.imag,self.depth/2+margin)]:
            if abs(end-start) < 1e-5:
                if abs(start)>r:
                    return False
                continue
            t,u = (-r-start)/(end-start), (r-start)/(end-start)
            lo,hi = max(lo,min(t,u)), min(hi,max(t,u))
        return lo < hi


class District:
    def __init__(self, folder, cell, exclusions):
        self.folder = folder
        self.ground = terrain(folder.parent if folder.name == "island" else folder,cell)
        self.exclusions = exclusions
        self.routes = []
        self.street_index = defaultdict(list)
        self.plots = []
        self.houses = defaultdict(set)

    def path(self, points, width, kind):
        along = 0
        for a,b in zip(points,points[1:]):
            if abs(b-a)<.7:
                continue
            count = math.ceil(abs(b-a)/64)
            for i in range(count):
                p,q = a+(b-a)*i/count, a+(b-a)*(i+1)/count
                if max(abs(p.real),abs(p.imag),abs(q.real),abs(q.imag)) < 16383:
                    self.routes.append((p,q,width,kind,along))
                    if kind <= RAIL:
                        for cell in buckets((p+q)/2,abs(q-p)/2+width):
                            self.street_index[cell].append((p,q,width,kind))
                along += abs(q-p)

    def conflict(self, lot, invented):
        """Why this plot cannot be built on, or None. Surveyed buildings may stand on slopes."""
        p,u,w,d = lot.center,lot.axis,lot.width,lot.depth
        radius = math.hypot(w,d)/2+1
        if any(abs((p-base).real*math.cos(yaw)-(p-base).imag*math.sin(yaw)) < wide+radius and
               abs((p-base).real*math.sin(yaw)+(p-base).imag*math.cos(yaw)) < long+radius
               for base,yaw,wide,long in self.exclusions):
            return "airfield"
        levels = [self.ground(p+u*complex(x*w,z*d)*.52) for x in (-1,0,1) for z in (-1,0,1)]
        if min(levels)<.65:
            return "water"
        if invented and max(levels)-min(levels)>min(lot.height*.55,4.2):
            return "slope"
        keys = list(buckets(p,radius))
        gap = 1. if invented else .05
        if any(lot.overlaps(other,gap) for key in keys for other in self.houses[key]
               if not lot.way or lot.way!=other.way):
            return "neighbour"
        for key in keys:
            for a,b,width,_ in self.street_index[key]:
                if abs(p-closest(a,b,p))<radius+width and lot.intersects(a,b,width/2+.5):
                    return "road"

    def fit(self, lot):
        """Move or trim a surveyed building as little as possible. Roads are drawn wider than
        they are, rivers too, and neighbours can share a wall."""
        why = self.conflict(lot,False)
        if why in (None,"airfield"):
            return lot,why
        far = 90 if why=="water" else 4 if lot.wing else 20
        options = [(shift+(1-scale)*25,shift,scale,turn)
                   for shift in (0,1,2,3,4,6,8,11,15,20,30,45,60,90) if shift<=far
                   for scale in (1,.94,.87,.8,.7,.6,.5) for turn in range(8 if shift else 1)]
        for _,shift,scale,turn in sorted(options):
            moved = replace(lot,center=lot.center+shift*direction(turn*math.pi/4),
                            width=max(2,round(lot.width*scale)),depth=max(2,round(lot.depth*scale)))
            if self.conflict(moved,False) is None:
                return moved,None
        return lot,why

    def place(self, lot, invented=True):
        """Returns why there is no room, or None."""
        if invented:
            why = self.conflict(lot,True)
        else:
            lot,why = self.fit(lot)
        if why:
            return why
        p,u = lot.center,lot.axis
        nearest, distance = None, 70.
        for cell in buckets(p,max(math.hypot(lot.width,lot.depth)/2+1,70)):
            for a,b,_,kind in self.street_index[cell]:
                foot = closest(a,b,p)
                if kind != RAIL and abs(p-foot)<distance:
                    nearest,distance = foot,abs(p-foot)
        if nearest is not None and dot(nearest-p,u*1j)>0:
            u = -u
        for key in buckets(p,math.hypot(lot.width,lot.depth)/2+1):
            self.houses[key].add(lot)
        self.plots.append((lot,u,nearest))

    def plant(self):
        """Keep small garden trees and hedges clear of buildings and traffic."""
        records = bytearray()
        for plot, u, _ in self.plots:
            if plot.wing or plot.width*plot.depth<OUTBUILDING:
                continue
            rng = random.Random(plot.seed + int(plot.center.real)*100003 + int(plot.center.imag))
            w,d = plot.width/2,plot.depth/2
            side = rng.choice([-1,1])
            options = [(side*(w+4),d*.68,False), (-side*(w+4),-d*.94,False),
                       (side*w*.24,d+5,False), (0,d+3,True)]
            if plot.style in (SHOP,WORKS,BARN):
                options = options[:2]
            for x,z,hedge in options:
                if rng.random() < (.15 if self.folder.name=="island" else .45):
                    continue
                p = plot.center + complex(x,z)*u
                p = complex(round(p.real),round(p.imag))
                size = min(16,round(w*1.52)) if hedge else rng.randint(6,13)
                width,depth = (size,2) if hedge else (5,5)
                site = Plot(p,u,width,depth,0,0,0)
                heights = [self.ground(p+u*t*width/2) for t in (-1,0,1)]
                if min(heights)<1 or (hedge and max(heights)-min(heights)>.7):
                    continue
                keys = list(buckets(p,width*.5+4))
                if any(site.overlaps(other) for key in keys for other in self.houses[key]):
                    continue
                if any(site.intersects(a,b,r*.5+.8) for key in keys for a,b,r,_ in self.street_index[key]):
                    continue
                for key in keys:
                    self.houses[key].add(site)
                yaw = round(-math.atan2(u.imag,u.real)*128/math.pi)%256 if hedge else rng.randrange(256)
                records.extend(struct.pack("<hh4B",int(p.real),int(p.imag),size,yaw,hedge,rng.randrange(256)))
        (self.folder/"gardens.bin").write_bytes(records)
        print(len(records)//8,"plantings")

    def write(self):
        # Half-metre coordinates, so that the wings of a building meet.
        records = bytearray()
        for plot,u,near in self.plots:
            p,w,d = plot.center,plot.width,plot.depth
            yaw = round(-math.atan2(u.imag,u.real)*128/math.pi)%256
            records.extend(struct.pack("<hh6B",round(p.real*2),round(p.imag*2),w,d,plot.height,yaw,plot.style,plot.seed))
            if w*d<OUTBUILDING:
                continue
            industrial = plot.style in (SHOP,WORKS)
            self.path([p-u*w*.54,p+u*w*.54],min(62,d+6),APRON if industrial else YARD)
            if near is None or plot.wing:
                continue
            door = p-u*(.19*w+1j*.53*d)
            # Do not lay a drive across the adjacent house or through the river.
            if dot(near-door,-1j*u)<1:
                side = 1 if dot(near-p,u)>0 else -1
                door = p+side*u*w*.51
            if abs(door-near)>50:
                continue
            mid = (door+near)/2
            if min(self.ground(q) for q in (mid,near))<1:
                continue
            if any(other!=plot and other.intersects(door,near,1.4)
                   for key in buckets(mid,abs(door-near)/2+2) for other in self.houses[key]):
                continue
            self.path([door,near],4.6 if industrial else 2.9,DRIVE)
        self.plant()
        (self.folder/"houses.bin").write_bytes(records)
        data = bytearray()
        for p,q,width,kind,along in self.routes:
            # Half-metre coordinates, quarter-metre width and dash phase modulo 12 m.
            data.extend(struct.pack("<4h4B",*(round(x*2) for x in (p.real,p.imag,q.real,q.imag)),
                                    round(width*4),kind,round(along*16)%192,0))
        (self.folder/"roads.bin").write_bytes(data)
        print(self.folder, len(self.plots), "buildings", Counter(p.style for p,_,_ in self.plots),
              "segments",Counter(k for _,_,_,k,_ in self.routes))


def outline(points):
    """Twice the signed area."""
    return sum((a.conjugate()*b).imag for a,b in zip(points,points[1:]))


def largest(mask):
    """The largest rectangle of set cells: size, x, z, width, depth."""
    best = (0,0,0,0,0)
    tall = [0]*(mask.shape[1]+1)
    for z,row in enumerate(mask):
        stack = []
        for x in range(len(tall)):
            tall[x] = tall[x]+1 if x<len(row) and row[x] else 0
            start = x
            while stack and stack[-1][1]>=tall[x]:
                start,h = stack.pop()
                best = max(best,(h*(x-start),start,z-h+1,x-start,h))
            stack.append((start,tall[x]))
    return best


def wings(rings, u):
    """Cut a complex outline into rectangles along u, largest first, in metres."""
    local = [np.array([(q.real,q.imag) for q in (p*u.conjugate() for p in ring)]) for ring in rings]
    low = np.floor(local[0].min(0))
    size = np.ceil(local[0].max(0)-low).astype(int)
    x,z = np.meshgrid(*(low[i]+np.arange(size[i])+.5 for i in (0,1)))
    mask = np.zeros(x.shape,bool)
    for ring in local:  # Even-odd, so courtyards stay open.
        for (ax,az),(bx,bz) in zip(ring,ring[1:]):
            if az!=bz:
                mask ^= ((az>z)!=(bz>z)) & (x<(bx-ax)*(z-az)/(bz-az)+ax)
    total,found = mask.sum(),[]
    while mask.sum()>total*.05 and len(found)<9:
        area,i,j,w,d = largest(mask)
        if found and (area<16 or min(w,d)<3):
            break
        mask[j:j+d,i:i+w] = False
        found.append((complex(low[0]+i+w/2,low[1]+j+d/2)*u,w,d))
    return found


def building(tags, rings, way):
    """One plot for a simple building, and one for each wing of a complex one.
    The first ring is the outline. The others are courtyards."""
    points,seed = rings[0],way%251
    use = tags["building"]
    if use in ("ruins","construction","no"):
        return []
    line = max((b-a for a,b in zip(points,points[1:])),key=abs)
    area = abs(outline(points))/2-sum(abs(outline(ring))/2 for ring in rings[1:])
    if area<4:
        return []
    # Round the heading as the game does, or the far wings would drift apart.
    u = direction(round(math.atan2(line.imag,line.real)*128/math.pi)*math.pi/128)
    coords = [p*u.conjugate() for p in points]
    xs,zs = [p.real for p in coords],[p.imag for p in coords]
    w,d = max(xs)-min(xs),max(zs)-min(zs)
    center = complex((max(xs)+min(xs))/2,(max(zs)+min(zs))/2)*u
    if max(abs(center.real),abs(center.imag))>REACH:
        return []
    if area > w*d*(.86 if area>250 else .6) and max(w,d)<250:
        scale = min(1.,math.sqrt(area/(w*d)*1.13))
        parts = [(center,w*scale,d*scale)]
    else:
        parts = wings(rings,u)
    simple = len(parts)==1
    long,short = max(parts[0][1:]),min(parts[0][1:])
    size = area*1.13
    floors = tags.get("building:levels","")
    levels = int(floors) if floors.isdigit() else 0
    if use in ("church","chapel"):
        style,h = COTTAGE,13
    elif size<OUTBUILDING*.75 or use in ("carport","roof"):
        style,h = BARN,3+seed%2
    elif use in ("industrial","warehouse","hangar","factory") or size>1200 and not levels>=3:
        style,h = WORKS,10
    elif use in ("apartments","dormitory","school","office","hospital") or levels>=3:
        style,h = FLATS,12
    elif use in ("commercial","retail","supermarket","civic") or "shop" in tags:
        style,h = SHOP,6
    elif use in ("barn","shed","garage","garages","farm_auxiliary","stable") or (simple and long>22 and long>short*2.35):
        style,h = BARN,7 if size>90 else 4
    elif size>480:
        style,h = (WORKS,8) if seed%3 else (FLATS,10)
    else:
        style = (COTTAGE,DORMER,HIP,COTTAGE,HIP)[seed%5]
        if tags.get("roof:shape") == "hipped":
            style = HIP
        h = (6,8,6)[style] + seed%2 - (size<72)
    if levels:
        h = max(3 if size<OUTBUILDING else 5,min(48,levels*3+2))
    lots = []
    for i,(center,w,d) in enumerate(parts):
        turned = w<d
        w,d = (max(2,min(250,round(x))) for x in ((d,w) if turned else (w,d)))
        # Stepped roofs, so that wings do not share a plane where the eaves meet.
        lots.append(Plot(center,u*1j if turned else u,w,d,max(3,h-i%3),style,seed,way,i))
    return lots


def runway_detour(points, pad):
    """Divert the road cut by the fictional Aavasaksa airfield around its nearer end."""
    origin,angle,w,d = pad
    heading = direction(angle)
    local = [(p-origin)*heading for p in points]
    inside = [i for i,p in enumerate(local) if abs(p.real)<w and abs(p.imag)<d]
    if not inside:
        return points
    i,j = inside[0],inside[-1]
    if i == 0 or j+1 == len(points):
        return points
    a,b = local[i-1],local[j+1]
    if a.real*b.real>=0:
        return points
    side = math.copysign(1,a.real)
    cap = math.copysign(d+26,a.imag+b.imag)
    path = [a,complex(side*w,a.imag),complex(side*w,cap),complex(-side*w,cap),complex(-side*w,b.imag),b]
    # Cut the corners without crossing the runway safety area.
    curve = []
    for prev,p,nxt in zip(path,path[1:],path[2:]):
        r = min(75,abs(p-prev)*.46,abs(p-nxt)*.46)
        start = p+(prev-p)*r/abs(prev-p)
        end = p+(nxt-p)*r/abs(nxt-p)
        curve.extend((1-t)**2*start+2*(1-t)*t*p+t*t*end for t in (0,.25,.5,.75,1))
    return points[:i]+[origin+p/heading for p in curve]+points[j+1:]


def surveyed(area,ways):
    pads = [(-2100+4680j,1.35,360,1540)] if area.out.name=="aavasaksa" else [
        (-6500+3500j,.8,360,1540),(5300+7150j,1.2,170,390),(-6650-7000j,-.8,170,390),
        (1494+61j,0,13,26)]
    district = District(area.out,16,pads)
    lots = []
    mapped = 0
    bridges = bytearray()
    for way in ways:
        tags = way["tags"]
        if way["type"]=="relation" and "building" in tags:
            # Buildings with courtyards, or with several blocks.
            rings = [(m["role"],[complex(*area.point(p)) for p in m["geometry"]])
                     for m in way["members"] if m["type"]=="way"]
            assert all(ring[0]==ring[-1] for _,ring in rings), way["id"]
            holes = [ring for role,ring in rings if role=="inner"]
            for role,ring in rings:
                if role=="outer":
                    lot = building(tags,[ring]+(holes if sum(r=="outer" for r,_ in rings)==1 else []),way["id"])
                    mapped += bool(lot)
                    lots.extend(lot)
            continue
        if way["type"]!="way" or "waterway" in tags:
            continue
        pts = [complex(*area.point(p)) for p in way["geometry"]]
        if "building" in tags:
            lot = building(tags,[pts],way["id"]) if len(pts)>=4 else []
            mapped += bool(lot)
            lots.extend(lot)
            continue
        road = tags.get("highway")
        if "railway" in tags:
            width,kind = 4.2,RAIL
        elif tags.get("surface") in ("unpaved","gravel","fine_gravel","sand","dirt/sand","compacted"):
            width,kind = 4.8,GRAVEL
        elif road in ("trunk","primary","secondary","tertiary"):
            width,kind = {"trunk":9,"primary":8,"secondary":7.5,"tertiary":6.5}[road],HIGHWAY
        else:
            width,kind = 5.5,STREET
        if area.out.name=="aavasaksa" and road:
            pts = runway_detour(pts,pads[0])
        district.path(pts,width,kind)
        if area.out.name=="aavasaksa" and tags.get("bridge")=="yes" and road:
            # The long border crossing consists of two ways and is placed as one span in Rust.
            a,b = pts[0],pts[-1]
            if 25<abs(b-a)<200 and max(abs(a.real),abs(a.imag),abs(b.real),abs(b.imag))<14500:
                bridges.extend(struct.pack("<4h",round(a.real),round(a.imag),round(b.real),round(b.imag)))
    if bridges:
        (area.out/"bridges.bin").write_bytes(bridges)
    left = defaultdict(set)
    for lot in sorted(lots,key=lambda lot:-lot.width*lot.depth):
        why = district.place(lot,invented=False)
        if why:
            left[why].add(lot.way)
    stands = {lot.way for lot,_,_ in district.plots}
    print(mapped,"mapped,",len(stands),"stand, left out:",
          {why:sorted(ways-stands) for why,ways in left.items() if ways-stands})
    district.write()


def link(district, start, end):
    """Least-cost road around the coast. Avoid water, ridges and the runway."""
    cell = 84
    def snap(p):
        return complex(round(p.real/cell),round(p.imag/cell))
    first,last = snap(start),snap(end)
    costs,parents = {first:0},{}
    heights = {}
    queue = [(0,0,first.real,first.imag)]
    while queue:
        _,cost,x,z = heapq.heappop(queue)
        p = complex(x,z)
        if cost>costs[p]:
            continue
        if p==last:
            route = [end]
            while p!=first:
                route.append(p*cell)
                p = parents[p]
            route.append(start)
            # Round off changes in heading inside the surveyed corridor.
            district.path([route[0]]+[a+(b-a)*t for a,b in zip(route,route[1:]) for t in (.25,.75)]+[start],6.5,HIGHWAY)
            return True
        for step in (1,-1,1j,-1j,1+1j,1-1j,-1+1j,-1-1j):
            q = p+step
            if q not in heights:
                heights[q] = district.ground(q*cell)
            if heights[q]<5 or abs(q*cell-(3300+5200j))<1700:
                continue
            rise = abs(heights[q]-district.ground(p*cell))
            if rise>24*abs(step) or district.ground((p+q)*cell*.5)<5:
                continue
            turn = p in parents and p-parents[p]!=step
            total = cost+abs(step)+.023*rise**2+.42*turn
            if total < costs.get(q,math.inf):
                costs[q],parents[q] = total,p
                heapq.heappush(queue,(total+abs(q-last),total,q.real,q.imag))
    return False


def island():
    rng = random.Random(731)
    folder = Path("assets/island")
    folder.mkdir(exist_ok=True)
    town = District(folder,12,[])
    sites = []
    for _ in range(14000):
        p = complex(rng.randrange(-123,124),rng.randrange(-123,124))*84
        if abs(p-(3300+5200j))<2300 or not 6<town.ground(p)<270:
            continue
        levels = [town.ground(p+direction(i*math.pi/6)*r) for r in (100,220) for i in range(12)]
        if min(levels)>4:
            sites.append((max(levels)-min(levels)+town.ground(p)*.052,p))
    centers,lots,gates = [],[],{}
    for _,p in sorted(sites,key=lambda pair:pair[0]):
        if any(abs(q-p)<2180 for q in centers):
            continue
        centers.append(p)
        dx = town.ground(p+190)-town.ground(p-190)
        dz = town.ground(p+190j)-town.ground(p-190j)
        u = direction(math.atan2(dz,dx)+math.pi/2)
        def world(x,z):
            return p+u*complex(x,z+15*math.sin(x/110))
        gates[p] = [world(x,0) for x in (-174,174)] + [world(x,z) for z in (-120,120) for x in (-58,58)]
        for row in [-120,-60,0,60,120]:
            town.path([world(x,row) for x in range(-174,175,29)],7 if not row else 5.5,HIGHWAY if not row else STREET)
            for x in range(-159,160,29):
                for side in (-1,1):
                    if rng.random()<.14:
                        continue
                    position = world(x+rng.uniform(-1.6,1.6),row+side*rng.uniform(15,18))
                    angle = u*direction(.135*math.cos(x/110)+rng.uniform(-.06,.06))
                    main = row==0 and abs(x)<125
                    style = rng.choice([FLATS,SHOP,SHOP,HIP]) if main else rng.choice([COTTAGE,HIP,DORMER,HIP])
                    height = rng.randint(12,21) if style==FLATS else rng.randint(6,9)
                    lots.append(Plot(position,angle,rng.randint(12,21),rng.randint(9,15),height,style,rng.randrange(251)))
        for x in (-174,-58,58,174):
            town.path([world(x,z) for z in range(-120,121,60)],5.5,STREET)
        if len(centers)==6:
            break
    assert len(centers)>=4
    for i,p in enumerate(centers[1:],1):
        for other in sorted(centers[:i],key=lambda q:abs(p-q))[:2]:
            start = min(gates[p],key=lambda q: abs(q-other))
            end = min(gates[other],key=lambda q: abs(q-p))
            if link(town,start,end):
                break
    for lot in lots:
        town.place(lot)
    (folder/"towns.bin").write_bytes(b"".join(struct.pack("<hh",int(p.real),int(p.imag)) for p in centers))
    town.write()


if __name__=="__main__":
    island()
