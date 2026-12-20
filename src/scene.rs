//! A small retained scene that the demos fill and the host draws: meshes
//! (vertex + index buffers with a version stamp, so the host re-uploads only
//! what changed) and a draw list of items.
//!
//! Vertex layout, 11 floats: position xyz, normal xyz, colour rgb, uv.
//! Item layout, `ITEM` floats: mesh, primitive (0 triangles, 1 lines),
//! specular, shininess, unlit, rgba tint, texture mode (0 none, 1 uv, 2 env
//! map, 3 live chrome, 4 sky backdrop), texture id, reflectivity, reflection
//! probe (-1 none), then the model matrix (16).
//!
//! A probe is a point from which the host renders the scene into a cube map
//! each frame; items carrying that probe reflect it and are left out of it.

use crate::math::*;
use std::f32::consts::PI;

pub const FPV: usize = 11;
pub const ITEM: usize = 29;

pub struct Mesh {
    pub v: Vec<f32>,
    pub i: Vec<u16>,
    pub version: u32,
    /// Version at which the index list last changed.
    pub iversion: u32,
}

#[derive(Default)]
pub struct MeshBuf {
    pub v: Vec<f32>,
    pub i: Vec<u16>,
}

impl MeshBuf {
    pub fn count(&self) -> u16 {
        (self.v.len() / FPV) as u16
    }
    pub fn vert(&mut self, p: V3, n: V3, c: V3, uv: [f32; 2]) -> u16 {
        let k = self.count();
        self.v.extend_from_slice(&[p[0], p[1], p[2], n[0], n[1], n[2], c[0], c[1], c[2], uv[0], uv[1]]);
        k
    }
    pub fn tri(&mut self, a: u16, b: u16, c: u16) {
        self.i.extend_from_slice(&[a, b, c]);
    }
    pub fn quad(&mut self, a: u16, b: u16, c: u16, d: u16) {
        self.i.extend_from_slice(&[a, b, c, a, c, d]);
    }
    /// Apply `m` to the positions and normals of vertices from `from` on.
    pub fn transform(&mut self, from: u16, m: &M4) {
        let xf = |p: V3, w: f32| {
            [
                m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12] * w,
                m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13] * w,
                m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14] * w,
            ]
        };
        for k in (from as usize * FPV..self.v.len()).step_by(FPV) {
            let p = xf([self.v[k], self.v[k + 1], self.v[k + 2]], 1.0);
            let n = v_norm(xf([self.v[k + 3], self.v[k + 4], self.v[k + 5]], 0.0));
            self.v[k..k + 3].copy_from_slice(&p);
            self.v[k + 3..k + 6].copy_from_slice(&n);
        }
    }
}

pub struct Scene {
    pub meshes: Vec<Mesh>,
    pub items: Vec<f32>,
    pub vp: M4,
    /// clear rgb, eye xyz, fog density, light direction xyz
    pub params: [f32; 10],
    pub probes: Vec<V3>,
    pub probe_mat: M4,
    next_version: u32,
    eye: V3,
    fwd: V3,
    right: V3,
    up: V3,
    tan_half: f32,
    aspect: f32,
}

impl Scene {
    pub fn new() -> Scene {
        Scene {
            meshes: Vec::new(),
            items: Vec::new(),
            vp: [0.0; 16],
            params: [0.0; 10],
            probes: Vec::new(),
            probe_mat: [0.0; 16],
            next_version: 0,
            eye: [0.0; 3],
            fwd: [0.0, 0.0, -1.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            tan_half: 0.4,
            aspect: 1.0,
        }
    }

    pub fn reset(&mut self) {
        self.meshes.clear();
        self.items.clear();
        self.probes.clear();
    }

    pub fn probe(&mut self, at: V3) -> i32 {
        self.probes.push(at);
        self.probes.len() as i32 - 1
    }

    /// View-projection for one cube-map face of a probe (GL face order).
    pub fn probe_face(&mut self, p: usize, face: usize) {
        let c = self.probes[p];
        let (d, up) = [
            ([1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
            ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
            ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.0, -1.0, 0.0], [0.0, 0.0, -1.0]),
            ([0.0, 0.0, 1.0], [0.0, -1.0, 0.0]),
            ([0.0, 0.0, -1.0], [0.0, -1.0, 0.0]),
        ][face % 6];
        self.probe_mat = mul(&perspective(0.5 * PI, 1.0, 0.05, 200.0), &look_at(c, v_add(c, d), up));
    }

    pub fn add(&mut self, m: MeshBuf) -> usize {
        self.next_version += 1;
        self.meshes.push(Mesh { v: m.v, i: m.i, version: self.next_version, iversion: self.next_version });
        self.meshes.len() - 1
    }

    /// Replace a mesh's contents (for meshes rebuilt every frame).
    pub fn replace(&mut self, id: usize, m: MeshBuf) {
        self.next_version += 1;
        let mesh = &mut self.meshes[id];
        mesh.v = m.v;
        if !m.i.is_empty() {
            mesh.i = m.i;
            mesh.iversion = self.next_version;
        }
        mesh.version = self.next_version;
    }

    pub fn camera(&mut self, eye: V3, at: V3, up: V3, fov: f32, aspect: f32, far: f32) {
        let view = look_at(eye, at, up);
        self.vp = mul(&perspective(fov, aspect, 0.05, far), &view);
        self.eye = eye;
        self.fwd = v_norm(v_sub(at, eye));
        self.right = v_norm(v_cross(self.fwd, up));
        self.up = v_cross(self.right, self.fwd);
        self.tan_half = (fov * 0.5).tan();
        self.aspect = aspect;
        self.params[3..6].copy_from_slice(&eye);
    }

    pub fn look(&mut self, clear: V3, fog: f32, light: V3) {
        self.params[0..3].copy_from_slice(&clear);
        self.params[6] = fog;
        self.params[7..10].copy_from_slice(&v_norm(light));
    }

    /// World-space ray through a point in normalised device coordinates.
    pub fn ray(&self, p: [f32; 2]) -> (V3, V3) {
        let d = v_add(
            self.fwd,
            v_add(v_scale(self.right, p[0] * self.tan_half * self.aspect), v_scale(self.up, p[1] * self.tan_half)),
        );
        (self.eye, v_norm(d))
    }

    pub fn item(&mut self, mesh: usize, model: &M4, s: Style) {
        self.items.extend_from_slice(&[
            mesh as f32,
            if s.lines { 1.0 } else { 0.0 },
            s.spec,
            s.shin,
            if s.unlit { 1.0 } else { 0.0 },
            s.tint[0],
            s.tint[1],
            s.tint[2],
            s.tint[3],
            s.tex_mode as f32,
            s.tex as f32,
            s.reflect,
            s.probe as f32,
        ]);
        self.items.extend_from_slice(model);
    }
}

#[derive(Clone, Copy)]
pub struct Style {
    pub tint: [f32; 4],
    pub spec: f32,
    pub shin: f32,
    pub unlit: bool,
    pub lines: bool,
    pub tex_mode: u32,
    pub tex: i32,
    pub reflect: f32,
    pub probe: i32,
}

impl Style {
    pub fn lit(tint: [f32; 4], spec: f32, shin: f32) -> Style {
        Style { tint, spec, shin, unlit: false, lines: false, tex_mode: 0, tex: -1, reflect: 0.0, probe: -1 }
    }
    pub fn flat(tint: [f32; 4]) -> Style {
        Style { unlit: true, ..Style::lit(tint, 0.0, 1.0) }
    }
    pub fn lines(tint: [f32; 4]) -> Style {
        Style { lines: true, ..Style::flat(tint) }
    }
    /// Apply a texture choice: surface maps use the mesh uvs, environment
    /// maps are looked up by reflection vector. Live chrome needs a probe:
    /// use `chrome` for that.
    pub fn textured(mut self, tex: i32, reflect: f32) -> Style {
        if tex >= 0 && !crate::textures::is_live(tex as usize) {
            self.tex = tex;
            if crate::textures::is_env(tex as usize) {
                self.tex_mode = 2;
                self.reflect = reflect;
            } else {
                self.tex_mode = 1;
            }
        }
        self
    }
    /// The sky sphere that surrounds a scene finished in live chrome.
    pub fn backdrop() -> Style {
        Style { tex_mode: 4, tex: crate::textures::SKY as i32, ..Style::flat([1.0; 4]) }
    }
    /// A fully reflective mirror finish reflecting probe `probe`.
    pub fn chrome(mut self, probe: i32) -> Style {
        self.tex_mode = 3;
        self.probe = probe;
        self.reflect = 1.0;
        self
    }
    pub fn tint(mut self, t: [f32; 4]) -> Style {
        self.tint = t;
        self
    }
}

// ---------------------------------------------------------------- builders

pub const WHITE: V3 = [1.0, 1.0, 1.0];

/// Catmull-Rom through `pts`, `per` samples per span, ends included.
pub fn spline2(pts: &[[f32; 2]], per: usize) -> Vec<[f32; 2]> {
    let n = pts.len();
    let mut out = Vec::new();
    for s in 0..n - 1 {
        let p0 = pts[s.saturating_sub(1)];
        let p1 = pts[s];
        let p2 = pts[s + 1];
        let p3 = pts[(s + 2).min(n - 1)];
        for k in 0..per {
            let t = k as f32 / per as f32;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2.0 * b + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3)
            };
            out.push([f(p0[0], p1[0], p2[0], p3[0]), f(p0[1], p1[1], p2[1], p3[1])]);
        }
    }
    out.push(pts[n - 1]);
    out
}

/// Surface of revolution about +y from a profile of (radius, height) points.
pub fn lathe(m: &mut MeshBuf, prof: &[[f32; 2]], segs: usize, color: V3) {
    let base = m.count();
    let n = prof.len();
    for (k, p) in prof.iter().enumerate() {
        let a = prof[k.saturating_sub(1)];
        let b = prof[(k + 1).min(n - 1)];
        let (dr, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dr * dr + dy * dy).sqrt().max(1e-6);
        let (nr, ny) = (dy / l, -dr / l);
        for j in 0..=segs {
            let th = j as f32 / segs as f32 * 2.0 * PI;
            let (s, c) = th.sin_cos();
            m.vert([p[0] * c, p[1], p[0] * s], [nr * c, ny, nr * s], color, [j as f32 / segs as f32, k as f32 / (n - 1) as f32]);
        }
    }
    let row = (segs + 1) as u16;
    for k in 0..n as u16 - 1 {
        for j in 0..segs as u16 {
            let a = base + k * row + j;
            m.quad(a, a + 1, a + row + 1, a + row);
        }
    }
}

/// Sweep an ellipse (half-axes `r * (ra, rb)`) along a path. Closed paths wrap.
pub fn sweep(m: &mut MeshBuf, path: &[V3], radius: &dyn Fn(f32) -> f32, ra: f32, rb: f32, sides: usize, closed: bool, color: V3) {
    let n = path.len();
    let base = m.count();
    let tangent = |i: usize| {
        let (a, b) = if closed {
            (path[(i + n - 1) % n], path[(i + 1) % n])
        } else {
            (path[i.saturating_sub(1)], path[(i + 1).min(n - 1)])
        };
        v_norm(v_sub(b, a))
    };
    // Parallel-transported frame.
    let t0 = tangent(0);
    let seed = if t0[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let mut nrm = v_norm(v_cross(v_cross(t0, seed), t0));
    let rings = if closed { n + 1 } else { n };
    for k in 0..rings {
        let i = k % n;
        let t = tangent(i);
        nrm = v_norm(v_sub(nrm, v_scale(t, v_dot(nrm, t))));
        let bin = v_cross(t, nrm);
        let u = k as f32 / (rings - 1) as f32;
        let r = radius(u);
        for j in 0..=sides {
            let a = j as f32 / sides as f32 * 2.0 * PI;
            let (s, c) = a.sin_cos();
            let off = v_add(v_scale(nrm, c * r * ra), v_scale(bin, s * r * rb));
            let nn = v_norm(v_add(v_scale(nrm, c / ra), v_scale(bin, s / rb)));
            m.vert(v_add(path[i], off), nn, color, [u, j as f32 / sides as f32]);
        }
    }
    let row = (sides + 1) as u16;
    for k in 0..rings as u16 - 1 {
        for j in 0..sides as u16 {
            let a = base + k * row + j;
            m.quad(a, a + row, a + row + 1, a + 1);
        }
    }
}

pub fn sphere(m: &mut MeshBuf, lat: usize, lon: usize, color: V3) {
    let prof: Vec<[f32; 2]> = (0..=lat)
        .map(|k| {
            let a = PI * k as f32 / lat as f32;
            [a.sin(), -a.cos()]
        })
        .collect();
    lathe(m, &prof, lon, color);
}

pub fn torus(m: &mut MeshBuf, big: f32, small: f32, color: V3) {
    let path: Vec<V3> = (0..64)
        .map(|k| {
            let a = k as f32 / 64.0 * 2.0 * PI;
            [big * a.cos(), 0.0, big * a.sin()]
        })
        .collect();
    sweep(m, &path, &|_| small, 1.0, 1.0, 24, true, color);
}

/// Axis-aligned box.
pub fn cuboid(m: &mut MeshBuf, lo: V3, hi: V3, color: V3) {
    let faces: [(V3, [usize; 4]); 6] = [
        ([1.0, 0.0, 0.0], [1, 3, 7, 5]),
        ([-1.0, 0.0, 0.0], [0, 4, 6, 2]),
        ([0.0, 1.0, 0.0], [2, 6, 7, 3]),
        ([0.0, -1.0, 0.0], [0, 1, 5, 4]),
        ([0.0, 0.0, 1.0], [4, 5, 7, 6]),
        ([0.0, 0.0, -1.0], [0, 2, 3, 1]),
    ];
    let corner = |k: usize| {
        [
            if k & 1 != 0 { hi[0] } else { lo[0] },
            if k & 2 != 0 { hi[1] } else { lo[1] },
            if k & 4 != 0 { hi[2] } else { lo[2] },
        ]
    };
    for (n, idx) in faces {
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let b = m.count();
        for (q, &k) in idx.iter().enumerate() {
            m.vert(corner(k), n, color, uvs[q]);
        }
        m.quad(b, b + 1, b + 2, b + 3);
    }
}

/// A slab: polygon `pts` (x, z) at height 0, `t` thick, with side walls.
pub fn slab(m: &mut MeshBuf, pts: &[[f32; 2]], t: f32, color: V3) {
    let n = pts.len();
    for (y, ny) in [(t * 0.5, 1.0f32), (-t * 0.5, -1.0)] {
        let b = m.count();
        for p in pts {
            m.vert([p[0], y, p[1]], [0.0, ny, 0.0], color, [p[0], p[1]]);
        }
        for k in 1..n as u16 - 1 {
            m.tri(b, b + k, b + k + 1);
        }
    }
    for k in 0..n {
        let (a, c) = (pts[k], pts[(k + 1) % n]);
        let mut nrm = v_norm([c[1] - a[1], 0.0, a[0] - c[0]]);
        let mid = [(a[0] + c[0]) * 0.5, (a[1] + c[1]) * 0.5];
        let cx = pts.iter().map(|p| p[0]).sum::<f32>() / n as f32;
        let cz = pts.iter().map(|p| p[1]).sum::<f32>() / n as f32;
        if nrm[0] * (mid[0] - cx) + nrm[2] * (mid[1] - cz) < 0.0 {
            nrm = v_scale(nrm, -1.0);
        }
        let b = m.count();
        m.vert([a[0], t * 0.5, a[1]], nrm, color, [0.0, 0.0]);
        m.vert([c[0], t * 0.5, c[1]], nrm, color, [1.0, 0.0]);
        m.vert([c[0], -t * 0.5, c[1]], nrm, color, [1.0, 1.0]);
        m.vert([a[0], -t * 0.5, a[1]], nrm, color, [0.0, 1.0]);
        m.quad(b, b + 1, b + 2, b + 3);
    }
}

/// Flat square in the xz plane, `half` wide, tiled into `n` x `n` checks.
pub fn checker(m: &mut MeshBuf, half: f32, n: usize, a: V3, b: V3) {
    let step = 2.0 * half / n as f32;
    for r in 0..n {
        for c in 0..n {
            let col = if (r + c) % 2 == 0 { a } else { b };
            let (x0, z0) = (-half + c as f32 * step, -half + r as f32 * step);
            let k = m.count();
            for (dx, dz) in [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)] {
                let (x, z) = (x0 + dx * step, z0 + dz * step);
                m.vert([x, 0.0, z], [0.0, 1.0, 0.0], col, [(x + half) / (2.0 * half), (z + half) / (2.0 * half)]);
            }
            m.quad(k, k + 1, k + 2, k + 3);
        }
    }
}

pub fn quad_xz(m: &mut MeshBuf, half: f32, color: V3) {
    checker(m, half, 1, color, color);
}

pub fn disc(m: &mut MeshBuf, segs: usize, color: V3) {
    let c = m.vert([0.0; 3], [0.0, 1.0, 0.0], color, [0.5, 0.5]);
    for k in 0..=segs {
        let a = k as f32 / segs as f32 * 2.0 * PI;
        m.vert([a.cos(), 0.0, a.sin()], [0.0, 1.0, 0.0], color, [0.5, 0.5]);
    }
    for k in 0..segs as u16 {
        m.tri(c, c + 1 + k, c + 2 + k);
    }
}

pub fn line(m: &mut MeshBuf, a: V3, b: V3, color: V3) {
    let k = m.vert(a, [0.0, 1.0, 0.0], color, [0.0; 2]);
    m.vert(b, [0.0, 1.0, 0.0], color, [0.0; 2]);
    m.i.extend_from_slice(&[k, k + 1]);
}

/// Index list for an `n` x `n` vertex grid.
pub fn grid_indices(n: usize) -> Vec<u16> {
    let mut i = Vec::with_capacity((n - 1) * (n - 1) * 6);
    for r in 0..n - 1 {
        for c in 0..n - 1 {
            let a = (r * n + c) as u16;
            let b = a + n as u16;
            i.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    i
}

// ---------------------------------------------------------------- random, noise

pub struct Rng(pub u32);

impl Rng {
    pub fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / 16_777_216.0
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

/// Smooth value noise in [0, 1].
pub fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (ix, iy) = (xi as i32, yi as i32);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash(ix, iy, seed);
    let b = hash(ix + 1, iy, seed);
    let c = hash(ix, iy + 1, seed);
    let d = hash(ix + 1, iy + 1, seed);
    let top = a + (b - a) * sx;
    let bot = c + (d - c) * sx;
    top + (bot - top) * sy
}

/// Fractal sum of `oct` octaves, normalised to about [0, 1].
pub fn fbm(x: f32, y: f32, oct: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut f, mut norm) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..oct {
        sum += noise(x * f, y * f, seed + o) * amp;
        norm += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    sum / norm
}
