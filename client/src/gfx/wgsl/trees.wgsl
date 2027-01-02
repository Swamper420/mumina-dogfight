// Shade from other trees and houses. Starts outside of the own crown.
fn neighbours(near: vec3f, n: vec3f) -> f32 {
    let q = s.wide * vec4f(near + n * 1.2 + s.sun.xyz * 4.5, 1.);
    if max(abs(q.x), abs(q.y)) > 0.97 || q.z >= 1. { return 1.; }
    return mix(0.25, 1., textureSampleCompareLevel(wide_shadows, compares, q.xy * vec2f(0.5, -0.5) + 0.5, q.z));
}

struct Tree {
    @builtin(position) at: vec4f,
    @location(0) color: vec3f,
    @location(1) near: vec3f,
    @location(2) own: vec3f,                      // where on the tree, for needles and bark
    @location(3) @interpolate(flat) kind: vec4f,  // sort, surface, how near, burnt
    @location(4) spray: vec2f,
    @location(5) lit: f32,                        // sun visibility for backlit translucency
}

const SPRUCE = 0;
const PINE = 1;
const BIRCH = 2;

// Skirts of branches on top of each other: how many there are, and corners around each.
const TIERS = array<u32, 3>(6u, 3u, 1u);
const SIDES = array<u32, 3>(8u, 5u, 5u);

// Each skirt from the lowest at 0 to the highest at 1: where it starts, how wide and how tall it is.
fn skirt(sort: i32, f: f32) -> vec3f {
    switch sort {
        case SPRUCE: { return vec3f(mix(1.1, 10.4, f), mix(3.1, 0.75, f), mix(4.6, 3.4, f)); }
        case PINE: { return vec3f(mix(6.6, 10.8, f), 2.9 * sqrt(1. - 0.72 * f * f) * (0.78 + 0.5 * f * (1. - f)), 2.5); }
        default: { return vec3f(mix(4.4, 9.6, f), 2.9 * sqrt(1. - 0.80 * pow(1.55 * f - 0.55, 2.)), mix(3.2, 1.5, f)); }
    }
}

// Coarse crown for the shadow map. Match the valley trees' spread, lean
// and irregular branch heights without rasterizing hundreds of cutouts.
@vertex fn shade(@builtin(vertex_index) all: u32, @location(0) block: vec4f) -> @builtin(position) vec4f {
    let corners = select(12u,24u,valley());
    let i = all / corners;
    let v = all % corners;
    let cell = block.xy + vec2f(f32(i % 16u), f32(i / 16u));
    let r = hash2(cell);
    let q = hash2(cell + 71.3);
    let at = (cell + r) * block.z;
    let wood = textureSampleLevel(relief, once, on_land(at), 0.).a;
    let near_xz = at - s.eye.xz;
    let bush = wood < q.x * 0.95 + 0.04;
    if bush && (!valley() || wood <= .03 || length(near_xz)>180. || s.quality.z<1000.) {
        return vec4f(0.,0.,-1.,1.);
    }
    for (var k = 0; k < 16; k++) {
        let mark = s.scorch[k];
        if mark.z <= 0. { break; }
        if distance(near_xz, mark.xy) < mark.z * 0.72 { return vec4f(0., 0., -1., 1.); }
    }
    let sort = sort_of(cell, r, q);
    if valley() {
        let k = (v/3u+v%3u)%8u;
        let jitter = hash2(vec2f(f32(k),r.y*73.));
        let turn = f32(k)*PI*.25 + r.x*6.;
        let breadth = select(.83,1.12,sort == BIRCH) + r.y*.29;
        let bare = sort == BIRCH && winter();
        let kelo = sort != BIRCH && hash2(cell + 19.3).x < 0.04;
        let width = select(3.13*select(1.,.51,bare),1.37,bush) * (.67+.45*jitter.y) * breadth * select(1., 0.18, kelo);
        let low = select(select(5.35,1.75,sort == SPRUCE)+jitter.x*1.6,.38,bush);
        let point = v%3u == 2u;
        let height = select(low,select(13.71,2.1,bush),point);
        let lean = (r - .5) * select(.105, .21, sort == BIRCH);
        let offset = vec2f(cos(turn),sin(turn))*select(width,0.,point) + lean*height;
        let p = vec3f(offset.x,height,offset.y);
        return s.wide * vec4f(vec3f(at.x,land_height(at),at.y)-s.eye.xyz + p*(.7+q.y*.9),1.);
    }
    let wide = select(2.5, 2.9, sort == SPRUCE);
    let low = select(4.6, 1.3, sort == SPRUCE);
    let turn = f32(v / 3u + v % 3u) * 2. * PI / 4. + r.x * 6.;
    let p = select(vec3f(cos(turn) * wide, low, sin(turn) * wide), vec3f(0., 13.8, 0.), v % 3u == 2u);
    return s.wide * vec4f(vec3f(at.x, land_height(at), at.y) - s.eye.xyz + p * (0.7 + q.y * 0.9), 1.);
}

// Like stands with like, with a few strangers in between.
fn sort_of(cell: vec2f, r: vec2f, q: vec2f) -> i32 {
    let stand = hash2(floor(cell / 7. + r * 0.6) + 13.7).x * 0.75 + q.x * 0.25;
    return select(select(BIRCH, PINE, stand < 0.72), SPRUCE, stand < 0.46);
}

// Each instance is a block of 16 by 16 cells, which have a tree or not. The nearest blocks
// grow individual phyllotaxis branches, then use three skirts and finally a single cone.
@vertex fn grow(@builtin(vertex_index) all: u32, @location(0) block: vec4f) -> Tree {
    let level = u32(block.w + 0.5);
    let tiers = TIERS[level];
    let sides = SIDES[level];
    let detailed = level == 0u;
    let leaves = select(tiers * sides * 3u, 40u * 12u, detailed);
    let corners = leaves + select(select(9u, 0u, level == 2u), 36u, detailed);
    let i = all / corners;
    let v = all % corners;
    let cell = block.xy + vec2f(f32(i % 16u), f32(i / 16u));
    let r = hash2(cell);
    let q = hash2(cell + 71.3);
    let at = (cell + r) * block.z;
    let map = on_land(at);
    let wood = textureSampleLevel(relief, once, map, 0.).a;
    var out: Tree;
    let h = land_height(at);
    let near = vec3f(at.x, h, at.y) - s.eye.xyz;
    let far = length(near);
    // Where no tree grows there may be a bush, on slopes a boulder, and on flat forest floor a fallen mossy log.
    let empty = wood < q.x * 0.95 + 0.04;
    var small = 0;
    let relief_xy = textureSampleLevel(relief, once, map, 0.).xy * 2. - 1.;
    let slope = length(relief_xy);
    if empty && level == 0u && far < 420. {
        if wood > 0.03 { small = 1; }
        if h > 4. && q.y < smoothstep(0.30, 0.75, slope) * 0.8 {
            small = 2;
        } else if wood > 0.12 && slope < 0.25 && q.y < 0.22 {
            small = 3;
        }
    }
    if (empty && small == 0) || (small > 0 && v >= 144u) || far > s.quality.z || dot(near, s.forward.xyz) < -20. {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }
    let sort = select(sort_of(cell, r, q), BIRCH, small > 0);
    // ~4% of conifers become iconic Finnish Lapland silver-grey kelo deadwood snags.
    let kelo = small == 0 && sort != BIRCH && hash2(cell + 19.3).x < 0.04;
    // Inside a blast crater trees are obliterated; in the blast ring they lean radially outward & char.
    var burnt = 0.;
    var blast_lean = vec2f(0.);
    for (var k = 0; k < 16; k++) {
        let mark = s.scorch[k];
        if mark.z <= 0. { break; }
        let delta = near.xz - mark.xy;
        let dist = length(delta);
        if dist < mark.z * 0.72 && small != 2 {
            out.at = vec4f(0., 0., -1., 1.);
            return out;
        }
        let ring = (1. - smoothstep(mark.z * 0.72, mark.z * 1.95 + 0.01, dist)) * step(1., mark.z);
        burnt = max(burnt, ring);
        if ring > 0.01 && small < 2 {
            blast_lean += (delta / max(dist, 0.1)) * ring * (0.45 + 0.35 * q.y);
        }
    }
    burnt = step(0.32 + q.x * 0.28, burnt);
    let grown = (0.7 + q.y * 0.9) * (1. - smoothstep(0.82, 1., far / s.quality.z));

    var p: vec3f;
    var n: vec3f;
    var inner = 1.;
    var tip = 0.;
    let bark = v >= leaves;
    let branch = detailed && !bark && small < 2;
    let uv = array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(1,1),vec2f(0,0),vec2f(1,1),vec2f(0,1))[v%6u];
    if small == 3 {
        // Fallen mossy timber log (8-sided x 2-segment barrel + 2 closed end caps = 144 verts).
        let yaw = r.x * 2. * PI;
        let ground_n = normalize(vec3f(relief_xy.x, sqrt(max(1. - dot(relief_xy, relief_xy), 0.02)), relief_xy.y));
        let base_dir = vec3f(cos(yaw), 0., sin(yaw));
        let dy_along = -(ground_n.x * base_dir.x + ground_n.z * base_dir.z) / max(ground_n.y, 0.25);
        let log_dir = normalize(vec3f(base_dir.x, dy_along, base_dir.z));
        let log_up = normalize(vec3f(0., 1., 0.) - log_dir * log_dir.y);
        let log_side = normalize(cross(log_up, log_dir));
        let log_len = mix(3.4, 6.2, q.x);
        let log_r = mix(0.24, 0.42, r.y);
        let center_y = log_r * 0.56 - 0.07;
        if v < 96u {
            let seg = v / 48u;
            let side_idx = (v % 48u) / 6u;
            let du = uv.x;
            let dv = uv.y;
            let s_idx = (side_idx + u32(du)) % 8u;
            let a = (f32(side_idx) + du) * 2. * PI / 8.;
            let t = (f32(seg) + dv) * 0.5;
            let along = (t - 0.5) * log_len;
            let crook = sin(t * PI) * (r.y - 0.5) * 0.34;
            let warp = (hash2(vec2f(f32(s_idx), t * 13. + r.x * 29.)).x - 0.5) * 0.14;
            let rad = log_r * mix(1.12, 0.78, t) * (1. + warp);
            let local_d = log_side * cos(a) + log_up * sin(a);
            p = log_dir * along + log_side * crook + log_up * center_y + local_d * rad;
            n = normalize(local_d);
            inner = mix(0.45, 1.12, smoothstep(-0.85, 0.85, n.y));
            tip = smoothstep(0.35, 0.75, n.y);
            out.spray = vec2f(n.y, 0.);
        } else {
            let cv = v - 96u;
            let cap = cv / 24u;
            let tri = (cv % 24u) / 3u;
            let corner = cv % 3u;
            let t = f32(cap);
            let along = (t - 0.5) * log_len;
            let sign_end = select(-1., 1., cap == 1u);
            if corner == 2u {
                p = log_dir * along + log_up * center_y;
            } else {
                let s_idx = (tri + corner) % 8u;
                let a = f32(tri + corner) * 2. * PI / 8.;
                let warp = (hash2(vec2f(f32(s_idx), t * 13. + r.x * 29.)).x - 0.5) * 0.14;
                let rad = log_r * mix(1.12, 0.78, t) * (1. + warp);
                let local_d = log_side * cos(a) + log_up * sin(a);
                p = log_dir * along + log_up * center_y + local_d * rad;
            }
            n = log_dir * sign_end;
            inner = 0.88;
            tip = 0.;
            out.spray = vec2f(n.y, 1.);
        }
    } else if detailed && bark {
        tip = uv.y;
        let twist = select(0., tip * 0.88 * select(-1., 1., r.x > 0.5), kelo);
        let a = (f32((v-leaves)/6u) + uv.x) * PI / 3. + r.y * 6. + twist;
        let root_t = max(1. - tip / 0.14, 0.);
        let root_buttress = root_t * root_t;
        // 4-lobe root flare anchoring trunks seamlessly into the mossy forest floor.
        let flare = 1. + 0.55 * (0.5 + 0.5 * cos(a * 4. + r.x * 6.28)) * root_buttress;
        n = normalize(vec3f(cos(a), 0.016 + 0.28 * root_buttress, sin(a)));
        inner = mix(0.68, 0.85, smoothstep(0., 0.12, tip)) * mix(1., 0.52, tip);
        let base_r = select(.21, .26, sort == PINE);
        let top_r = select(.024, .055, kelo);
        let rad = mix(base_r, top_r, tip) * flare;
        p = vec3f(cos(a) * rad, mix(-.55, select(select(13.45, 11.24, sort == BIRCH), mix(9.4, 13.6, q.x), kelo), tip), sin(a) * rad);
    } else if branch {
        // Spiral phyllotaxis. A pair of intersecting fans follows each limb
        // so the sprays retain depth in a dive and when seen edge-on.
        let k = f32(v / 12u);
        if kelo && (k >= 10. || v % 12u >= 6u) {
            out.at = vec4f(0., 0., -1., 1.);
            return out;
        }
        let jitter = hash2(vec2f(k,r.y*73.));
        let f = (k + jitter.x) / select(select(40.,12.,small == 1), 10., kelo);
        let a = k * 2.399963 + r.x * 6. + jitter.y * 1.49;
        let radial = vec3f(cos(a),0.,sin(a));
        let across = vec3f(-radial.z,0.,radial.x);
        var base = mix(1.95,13.3,f);
        var span = 3.72 - f * 2.59;
        var rise = mix(-.77,.67,f);
        if sort == PINE {
            base = mix(5.45,12.95,f);
            span = 3.21 * sqrt(1. - .94*f*f);
            rise = .61 + .71*(1.-f);
        } else if sort == BIRCH {
            base = mix(2.42,10.94,f);
            span = 3.34 * sqrt(1. - .93*pow(abs(f*1.6-.6),2.));
            rise = 1.53 + 1.25*jitter.x;
        }
        if kelo {
            // Sparse stripped gnarled silver limbs near the upper trunk.
            base = mix(5.6, mix(9.0, 12.6, q.x), f);
            span = mix(1.65, 0.55, f);
            rise = mix(-0.18, 1.35, jitter.x);
        } else if small == 1 {
            base = -.19;
            span = 1.59 - .66*f;
            rise = .48 + f*1.78;
        }
        span *= (.63 + .54*jitter.y) * mix(1.,.15,burnt);
        let limb = radial*span + vec3f(0.,rise + (jitter.x-.5)*1.21,0.);
        let up = normalize(cross(across,limb));
        let roll = jitter.x*1.6 + select(-.84,.73,v%12u >= 6u);
        let fan = across*cos(roll) + up*sin(roll);
        let fan_w = select(span*1.04, mix(0.24, 0.045, uv.x), kelo);
        p = vec3f(0.,base,0.) + limb*uv.x + fan*(uv.y-.5)*fan_w;
        n = normalize(radial*.76 + vec3f(0.,.42+.63*f,0.) + across*(uv.y-.5));
        inner = mix(.29,1.14,uv.x) * (.69 + .41*f);
        tip = .6*uv.x+.4*f;
        out.spray = uv;
    } else if bark {
        // A pointed pole of three sides.
        let k = v - leaves;
        let turn = f32(k / 3u + k % 3u) * 2. * PI / 3. + r.y * 6.;
        let wide = select(0.24, 0.30, sort == PINE);
        p = select(vec3f(cos(turn) * wide, -0.6, sin(turn) * wide), vec3f(0., 11.2, 0.), k % 3u == 2u);
        let middle = (f32(k / 3u) + 0.5) * 2. * PI / 3. + r.y * 6.;
        n = vec3f(cos(middle), 0.1, sin(middle));
        inner = 0.8;
        tip = f32(k % 3u == 2u);
    } else if level == 0u && (sort != SPRUCE || small > 0) {
        // Six triangles per sector form two end caps and two bands. Neighbouring
        // triangles share the same perturbed ring positions, even at the seam.
        let sector = v / 18u;
        let corner = v % 18u;
        let rings = array<u32,18>(0,1,1, 1,2,1, 1,2,2, 2,3,2, 2,3,3, 3,4,3);
        let next = array<u32,18>(0,0,1, 0,0,1, 1,0,1, 0,0,1, 1,0,1, 0,0,1);
        let ring = rings[corner];
        let k = (sector+next[corner]) % sides;
        let f = f32(ring)*.25;
        let pole = ring == 0u || ring == 4u;
        let ragged = hash2(vec2f(f32(k) + f*29., r.x*57.)) - .5;
        let a = f32(k)*2.*PI/f32(sides) + r.x*6. + f*.64;
        let radial = vec2f(cos(a),sin(a));
        var radius = select(3.12,2.93,sort == PINE);
        var bottom = select(2.56,5.31,sort == PINE);
        var top = select(11.9,13.43,sort == PINE);
        if small > 0 {
            bottom = -1.32;
            top = select(2.8,1.56,small == 2);
            radius = select(1.63,2.35,small == 2);
        }
        let profile = array<f32,5>(0.,.78,1.,.73,0.);
        let width = radius * profile[ring] * (1.+ragged.x*.55) * mix(1.,.16,burnt);
        let h_own = mix(bottom,top,f + select(ragged.y*.19,0.,pole));
        p = vec3f(radial.x*width,h_own,radial.y*width);
        n = normalize(vec3f(radial.x*profile[ring],2.*f-1.,radial.y*profile[ring]));
        tip = f;
        inner = mix(.51,1.1,f);
    } else {
        let tier = v / (sides * 3u);
        let side = (v % (sides * 3u)) / 3u;
        let corner = v % 3u;
        let f = select(f32(tier) / f32(max(tiers, 2u) - 1u), 0., level == 2u);
        var shape = skirt(sort, f);
        if level == 1u {
            // With only three tiers the same branch length would leave gaps in the crown.
            shape.z += (1.-f)*select(1.65, 2.4, sort == SPRUCE);
        }
        if level == 2u {
            // One cone as large as the whole crown.
            shape = select(vec3f(shape.x, 2.9, 14.2 - shape.x), vec3f(1.6, 3.0, 12.2), sort == SPRUCE);
        }
        if kelo {
            // Skeletal silver deadwood snag spire at medium/far LODs.
            shape.y *= 0.14;
        }
        let around = f32(side) + f32(corner);
        // The same for both sides that meet there. Branches are of different lengths and hang.
        let ragged = hash2(vec2f(f32((side + corner) % sides) + f32(tier) * 9.1, r.x * 57.)) - 0.5;
        let turn = around * 2. * PI / f32(sides) + r.x * 6. + f32(tier) * 0.7;
        let wide = shape.y * (1. + ragged.x * select(0.55, 0., level == 2u && !valley())) * mix(1., 0.16, burnt);
        p = vec3f(cos(turn) * wide, shape.x + ragged.y * select(1.1, 0., level == 2u), sin(turn) * wide);
        if corner == 2u { p = vec3f(0., shape.x + shape.z, 0.); tip = 1.; }
        // The lowest leaves of the round ones close the crown from below.
        let under = tier == 0u && level != 2u && sort != SPRUCE;
        if under && corner == 2u { p.y = shape.x - select(1.0, 2.0, sort == BIRCH); tip = 0.; }
        let middle = (f32(side) + 0.5) * 2. * PI / f32(sides) + r.x * 6. + f32(tier) * 0.7;
        n = normalize(vec3f(cos(middle), select(select(0.8, 0.5, sort == SPRUCE), -0.5, under), sin(middle)));
        inner = mix(0.46, 1., tip) * (0.70 + 0.34 * f);
        if valley() && level == 2u {
            // Light the exposed crown above the shaded skirt, even on a single cone.
            n = normalize(mix(n, vec3f(0., 1., 0.), tip * .72));
            inner = mix(.38, 1.21, tip);
        }
    }
    // Bushes and boulders have no trunk.
    if small > 0 && bark {
        out.at = vec4f(0., 0., -1., 1.);
        return out;
    }
    // The wind, and the directional jet wash of low-flying aircraft right above the treetops.
    var wash = 0.;
    var push = vec2f(0.);
    let world_tree = vec3f(at.x, h, at.y);
    for (var k = 0; k < 8; k++) {
        let st = s.stirs[k * 2];
        let vel = s.stirs[k * 2 + 1];
        if st.w <= 0. || vel.w == 0. { continue; }
        let dist = length(world_tree - st.xyz);
        let hit = smoothstep(140., 28., dist);
        if hit > 0. {
            wash = max(wash, hit);
            push += normalize(world_tree.xz - st.xz + vec2f(0.01)) * hit * 0.14;
        }
    }
    let sway = sin(s.eye.w * 1.3 + r.x * 9.) * 0.03 + sin(s.eye.w * 13. + r.y * 40.) * 0.045 * wash;
    // A continuous trunk lean, blast blowdown, wider spreading birches and asymmetric pine crowns.
    let lean = (r - .5) * select(.105, .21, sort == BIRCH) + blast_lean;
    let scale = select(.83,1.12,sort == BIRCH) + r.y*.29;
    let blast_drop = min(dot(blast_lean, blast_lean) * 0.28, 0.42);
    if small != 3 {
        p = vec3f(p.x*scale + lean.x*p.y, p.y * (1. - blast_drop), p.z*scale + lean.y*p.y);
    }
    let own = p;
    if small == 3 {
        p = p * (1. - smoothstep(0.82, 1., far / s.quality.z));
    } else {
        p = p * grown + vec3f((sway + push.x) * p.y, 0., (sway + push.y) * p.y) * select(1., 0., small == 2 || kelo);
    }

    let lit = textureSampleLevel(daylight, once, map, 0.);
    let open = lit.r * deep_shadow(near + p, 1) * cloud_shadow(near + s.eye.xyz) * neighbours(near + p, n);
    let facing = dot(n, s.sun.xyz);
    // Thin leaves glow when the sun is behind them.
    let through = max(-facing, 0.) * select(0.10, 0.34, sort == BIRCH) * select(1., 0., kelo || small >= 2);
    let sun = open * (max(facing, 0.) * 0.85 + 0.10 + through);
    var tint: vec3f;
    switch sort {
        case SPRUCE: { tint = mix(vec3f(0.018, 0.052, 0.024), vec3f(0.045, 0.086, 0.030), q.y * r.y); }
        case PINE: { tint = mix(vec3f(0.038, 0.078, 0.030), vec3f(0.076, 0.112, 0.038), r.y); }
        default: { tint = mix(vec3f(0.078, 0.125, 0.022), vec3f(0.155, 0.162, 0.032), r.y); }
    }
    if autumn() && sort == BIRCH && small < 2 {
        tint = mix(vec3f(0.28, 0.15, 0.018), vec3f(0.36, 0.22, 0.024), r.y);
    }
    if small == 1 { tint = mix(vec3f(0.055, 0.075, 0.022), vec3f(0.105, 0.110, 0.034), r.y); }
    if small == 2 {
        tint = mix(vec3f(0.19, 0.185, 0.175), vec3f(0.30, 0.285, 0.265), r.y);
        let moss = smoothstep(0.42, 0.80, n.y) * smoothstep(0.28, 0.72, puff(own * 0.45 + r.x * 7.));
        let moss_col = select(
            mix(vec3f(0.082, 0.115, 0.038), vec3f(0.20, 0.23, 0.16), r.x),
            vec3f(0.15, 0.125, 0.052),
            autumn(),
        );
        tint = mix(tint, select(moss_col, vec3f(0.68, 0.76, 0.84), winter()), moss * select(0.76, 0.88, winter()));
    } else if small == 3 {
        // Rough weathered bark underneath, heartwood on cut ends, moss/snow on upper face in fragment shader.
        if out.spray.y > 0.5 {
            tint = mix(vec3f(0.16, 0.105, 0.055), vec3f(0.24, 0.16, 0.09), r.y);
        } else {
            tint = mix(vec3f(0.062, 0.042, 0.026), vec3f(0.095, 0.064, 0.038), r.y);
        }
    }
    if winter() && small < 2 {
        if kelo {
            tint = mix(vec3f(0.30, 0.295, 0.285), vec3f(0.48, 0.475, 0.455), q.y * 0.5 + tip * 0.5);
            tint = mix(tint, vec3f(0.72, 0.80, 0.88), 0.30 * max(n.y, 0.));
        } else {
            // Birches have only twigs left.
            if sort == BIRCH { tint = vec3f(0.115, 0.095, 0.085); }
            let frost = mix(0.24, select(0.62, 0.42, level == 2u), tip) * (0.6 + r.y * 0.6);
            tint = mix(tint, vec3f(0.70, 0.79, 0.86), frost * select(1.,.13,branch && sort == BIRCH));
        }
    }
    if valley() && !winter() && small < 2 && !kelo {
        // Blue-green spruce and pine with occasional lighter deciduous crowns.
        let grey = dot(tint, vec3f(.22, .67, .11));
        tint = mix(tint, vec3f(grey), .19) * vec3f(.88, .86, 1.);
    }
    if kelo {
        // Pale silver-ash Lapland deadwood snag (bark + bare stripped limbs + spire LOD).
        tint = mix(vec3f(0.28, 0.275, 0.265), vec3f(0.46, 0.455, 0.435), q.y * 0.5 + tip * 0.5);
        if winter() {
            tint = mix(tint, vec3f(0.72, 0.80, 0.88), 0.26 * max(n.y, 0.));
        }
    } else if bark {
        switch sort {
            case SPRUCE: { tint = vec3f(0.060, 0.042, 0.030); }
            case PINE: { tint = mix(vec3f(0.085, 0.060, 0.045), vec3f(0.27, 0.115, 0.045), tip); }
            default: { tint = vec3f(0.33, 0.32, 0.30); }
        }
    }
    tint = mix(tint, vec3f(0.008, 0.0075, 0.007), burnt);
    out.near = near + p;
    out.own = own + vec3f(r.x * 31., 0., r.y * 31.);
    let detail = 1. - smoothstep(90., select(680., 1580., valley()), far);
    var surface = select(f32(u32(bark)), 2., small == 2);
    if branch { surface = 3.; }
    if kelo { surface = 4.; }
    if small == 3 { surface = 5.; }
    out.kind = vec4f(f32(sort), surface, detail, burnt);
    out.lit = open;
    let light_sum = s.sunlight.rgb * sun + sky_ambient(n) * lit.g + lamplight(out.near, n);
    out.color = tint * light_sum * inner * 1.25;
    out.at = s.view * vec4f(out.near, 1.);
    return out;
}

@fragment fn leaves(in: Tree) -> @location(0) vec4f {
    let far = max(length(in.near), 0.001);
    let view_dir = in.near / far;
    var c = in.color;
    let dx = dpdx(in.spray);
    let dy = dpdy(in.spray);
    if in.kind.y == 3. {
        let density = textureSampleGrad(bumps, tiles, in.spray, 5, dx*.39, dy*.39);
        let bare = winter() && in.kind.x == 2.;
        let leaf = density[select(i32(in.kind.x),3,bare)];
        let tuft = puff(in.own * vec3f(.71,.93,.71)) - .385;
        let needle = puff(in.own.zxy * 1.79) - .385;
        let variation = tuft + needle*.68;
        if leaf + variation*.38 < select(.248,.085,bare) { discard; }
        // Crisper needle/leaf cluster lighting contrast with deeper inner bough occlusion.
        let cluster = clamp(.46 + leaf * 1.02 + variation * 2.18, .24, 1.94);
        c *= cluster;
        // Warm backlit subsurface translucency when looking toward the sun through thin foliage.
        if !bare && in.kind.w < 0.5 {
            let back = pow(max(dot(view_dir, s.sun.xyz), 0.), 3.4);
            let thin = 1. - smoothstep(0.24, 0.86, leaf);
            let is_birch = in.kind.x > 1.5;
            var glow_col = select(vec3f(0.085, 0.145, 0.028), vec3f(0.18, 0.22, 0.032), is_birch);
            if autumn() && is_birch { glow_col = vec3f(0.38, 0.20, 0.024); }
            if winter() { glow_col = vec3f(0.09, 0.12, 0.14); }
            c += glow_col * s.sunlight.rgb * in.lit * back * (0.28 + 0.72 * thin) * select(0.75, 1.15, is_birch);
        }
    } else if in.kind.y == 5. {
        // Fallen mossy timber log: dark rough bark underneath, velvet moss (or snow) on top, heartwood ends.
        if in.spray.y > 0.5 {
            let rings = 0.72 + 0.28 * sin(dot(in.own, vec3f(18., 28., 14.)) + puff(in.own * 2.4) * 4.);
            c *= mix(0.68, 1.24, rings);
        } else {
            let bark_groove = smoothstep(0.25, 0.70, puff(in.own * vec3f(1.8, 1.8, 0.55)));
            let bark_col = c * mix(0.42, 1.32, bark_groove);
            let moss_noise = puff(in.own * vec3f(1.4, 1.4, 1.4) + 5.7);
            let moss_mask = smoothstep(0.33, 0.60, in.spray.x + (moss_noise - 0.5) * 0.28) * (1. - in.kind.w * 0.85);
            let moss_tint = select(
                select(
                    mix(vec3f(0.075, 0.165, 0.024), vec3f(0.135, 0.215, 0.036), moss_noise),
                    mix(vec3f(0.125, 0.142, 0.028), vec3f(0.19, 0.175, 0.045), moss_noise),
                    autumn(),
                ),
                vec3f(0.74, 0.82, 0.90),
                winter(),
            );
            let luma = dot(in.color, vec3f(0.3, 0.55, 0.15));
            let moss_lit = moss_tint * (luma * 16.5) * (0.78 + 0.42 * puff(in.own * 4.2));
            c = mix(bark_col, moss_lit, moss_mask);
        }
    } else if in.kind.y == 4. {
        // Kelo silver deadwood: deep sun-checked vertical cracks & weathered pale ash grain.
        let check_line = puff(in.own * vec3f(2.6, 0.20, 2.6));
        let grain = puff(in.own * vec3f(1.2, 0.55, 1.2) + 7.1);
        let crack = smoothstep(0.24, 0.52, check_line);
        c *= mix(0.46, 1.26, crack) * (0.86 + 0.28 * grain);
    } else if in.kind.z > 0.01 {
        var spots = 1.;
        if valley() && in.kind.y < .5 {
            // Fixed in branch space, so wind moves the silhouette and gaps together.
            let conifer = in.kind.x < 1.5;
            let p = in.own * select(vec3f(.23), vec3f(.22, .47, .22), conifer);
            let limb = puff(p) - .385;
            let twig = puff(p.yzx * 2.71) - .385;
            let tuft = limb + twig * .57;
            let gaps = select(.11, .13, conifer);
            if tuft * sqrt(in.kind.z) < -gaps { discard; }
            spots = clamp(.83 + 3.2 * tuft + .88 * twig, .27, 1.68);
        } else if in.kind.y > 1.5 {
            // Granite boulders: speckled crystal grain, fine fissures & subtle weathering contrast.
            let grain = puff(in.own * 0.65);
            let crack = smoothstep(0.28, 0.44, puff(in.own * vec3f(0.34, 0.58, 0.34) + 3.1));
            spots = mix(0.42, 1.24, grain) * mix(0.68, 1.04, crack);
        } else if in.kind.y > 0.5 {
            // Peeling white/black lenticel birch bark vs deeply fissured conifer bark plates.
            if in.kind.x > 1.5 {
                let band = puff(vec3f(in.own.x * 0.16, in.own.y * 0.72, in.own.z * 0.16));
                let peel = puff(in.own * vec3f(1.2, 2.4, 1.2));
                let dark_knot = smoothstep(0.34, 0.44, band);
                let base_fissure = smoothstep(0.22, 0.62, puff(in.own * vec3f(1.5, 0.35, 1.5)));
                spots = mix(0.11, 1.14, dark_knot) * mix(0.84, 1.08, peel) * mix(0.76, 1.0, base_fissure);
            } else {
                let plate = puff(in.own * vec3f(1.9, 0.28, 1.9));
                let furrow = smoothstep(0.26, 0.68, plate);
                let scale = puff(in.own * vec3f(0.85, 0.48, 0.85) + 4.3);
                spots = mix(0.36, 1.28, furrow) * (0.78 + 0.44 * scale);
            }
        } else {
            // Clumps of needles or leaves with dark gaps between them.
            let fine = puff(in.own * 0.19) * 0.6 + puff(in.own.zxy * 0.47) * 0.4;
            spots = mix(0.30, 1.62, smoothstep(0.30, 0.66, fine));
        }
        c *= mix(1., spots, in.kind.z * (1. - in.kind.w * 0.5));
    }
    return vec4f(haze(c, view_dir, far), 1.);
}
