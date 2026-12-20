//! The demos that live behind the buttons. Each one builds its meshes into
//! the shared `Scene` when it starts and fills the draw list every frame.

use crate::math::*;
use crate::models;
use crate::scene::*;
use std::f32::consts::PI;

pub const NAMES: [&str; 6] = ["emblem", "teapot", "reflections", "flight", "ripple", "bounce"];
const X: V3 = [1.0, 0.0, 0.0];
const Y: V3 = [0.0, 1.0, 0.0];

/// The demo named by an action such as "demo teapot".
pub fn kind(action: &str) -> Option<usize> {
    let mut w = action.split_whitespace();
    if w.next()? != "demo" {
        return None;
    }
    let name = w.next()?.to_ascii_lowercase();
    NAMES.iter().position(|&n| n == name)
}

/// The texture a demo starts with, or None if it takes no textures.
pub fn default_texture(kind: usize) -> Option<i32> {
    match kind {
        0 => Some(-1),
        1 => Some(0),
        2 => Some(5), // chrome
        _ => None,
    }
}

/// Drag-to-rotate with inertia, settling back to a gentle idle spin.
struct Spin {
    rot: M4,
    vel: [f32; 2],
    acc: [f32; 2],
    drag: bool,
    base: [f32; 2],
}

impl Spin {
    fn new(rot: M4, base: [f32; 2]) -> Spin {
        Spin { rot, vel: base, acc: [0.0; 2], drag: false, base }
    }
    fn update(&mut self, dt: f32) {
        let (ax, ay);
        if self.drag {
            ax = -self.acc[1] * 2.6;
            ay = self.acc[0] * 2.6;
            self.acc = [0.0; 2];
            if dt > 0.0 {
                self.vel[0] += (ax / dt - self.vel[0]) * 0.5;
                self.vel[1] += (ay / dt - self.vel[1]) * 0.5;
            }
        } else {
            let k = 1.0 - (-0.9 * dt).exp();
            self.vel[0] += (self.base[0] - self.vel[0]) * k;
            self.vel[1] += (self.base[1] - self.vel[1]) * k;
            ax = self.vel[0] * dt;
            ay = self.vel[1] * dt;
        }
        self.rot = mul(&axis_angle(Y, ay), &mul(&axis_angle(X, ax), &self.rot));
        orthonormalize(&mut self.rot);
    }
    fn key(&mut self, k: u32) {
        match k {
            0 => self.vel[1] -= 1.2,
            1 => self.vel[1] += 1.2,
            2 => self.vel[0] -= 1.2,
            3 => self.vel[0] += 1.2,
            _ => {}
        }
    }
}

/// Orbiting camera with drag and inertia.
struct Orbit {
    yaw: f32,
    pitch: f32,
    vel: f32,
    drag: bool,
    auto: f32,
}

impl Orbit {
    fn drag(&mut self, d: [f32; 2], aspect: f32) {
        self.yaw -= d[0] * aspect * 2.2;
        self.pitch = (self.pitch - d[1] * 1.6).clamp(0.08, 1.25);
        self.vel = -d[0] * aspect * 2.2 * 60.0;
    }
    fn update(&mut self, dt: f32) {
        if !self.drag {
            self.vel += (self.auto - self.vel) * (1.0 - (-1.2 * dt).exp());
            self.yaw += self.vel * dt;
        }
    }
    fn eye(&self, target: V3, dist: f32) -> V3 {
        let (c, s) = (self.pitch.cos(), self.pitch.sin());
        v_add(target, [c * self.yaw.sin() * dist, s * dist, c * self.yaw.cos() * dist])
    }
}

fn live(tex: i32) -> bool {
    tex >= 0 && crate::textures::is_live(tex as usize)
}

fn sky_mesh(sc: &mut Scene) -> usize {
    let mut m = MeshBuf::default();
    sphere(&mut m, 24, 48, WHITE);
    sc.add(m)
}

const SKY_R: f32 = 90.0;

fn mirror_y(level: f32) -> M4 {
    mul(&translation([0.0, 2.0 * level, 0.0]), &scaling([1.0, -1.0, 1.0]))
}

// ---------------------------------------------------------------- emblem

pub struct Emblem {
    spin: Spin,
    /// Until first dragged, the emblem follows the shader's camera motion.
    touched: bool,
    sky: usize,
    mesh: usize,
    floor: usize,
    grid: usize,
    t: f32,
}

const EMBLEM_FLOOR: f32 = -1.8;
const EMBLEM_SCALE: f32 = 1.15;
const EMBLEM_EYE: V3 = [0.0, 1.0, 5.6];
const EMBLEM_AT: V3 = [0.0, -0.25, 0.0];
/// The supplied shader shades the emblem as a pure mirror of its
/// environment, scaled by sqrt(0.7) (its sqrt(0.7 * env) output).
const EMBLEM_COLOR: V3 = [1.0, 1.0, 1.0];
const EMBLEM_MIRROR: f32 = 0.836;
/// Environment for the emblem's own mirror finish (a bright sky, like the
/// shader's cubemap).
const EMBLEM_ENV: i32 = crate::textures::SKY as i32;

impl Emblem {
    fn new(sc: &mut Scene) -> Emblem {
        let mesh = sc.add(models::emblem(EMBLEM_COLOR));
        let mut f = MeshBuf::default();
        quad_xz(&mut f, 30.0, [0.06, 0.07, 0.16]);
        let floor = sc.add(f);
        let mut g = MeshBuf::default();
        for k in -15..=15 {
            let k = k as f32;
            line(&mut g, [k, 0.0, -15.0], [k, 0.0, 15.0], [0.35, 0.45, 0.95]);
            line(&mut g, [-15.0, 0.0, k], [15.0, 0.0, k], [0.35, 0.45, 0.95]);
        }
        let grid = sc.add(g);
        let rot = models::emblem_view(v_sub(EMBLEM_EYE, EMBLEM_AT), 0.0);
        let mut spin = Spin::new(rot, [0.0, 0.0]);
        spin.vel = [0.0, 0.0];
        Emblem { spin, touched: false, sky: sky_mesh(sc), mesh, floor, grid, t: 0.0 }
    }

    fn update(&mut self, dt: f32, aspect: f32, sc: &mut Scene, tex: i32) {
        self.t += dt;
        if self.touched {
            self.spin.update(dt);
        } else {
            self.spin.rot = models::emblem_view(v_sub(EMBLEM_EYE, EMBLEM_AT), self.t);
        }
        let bob = 0.12 * (self.t * 1.3).sin();
        let model = mul(&translation([0.0, bob, 0.0]), &mul(&self.spin.rot, &scaling([EMBLEM_SCALE; 3])));
        sc.camera(EMBLEM_EYE, EMBLEM_AT, Y, 0.72, aspect, 200.0);
        sc.look([0.02, 0.025, 0.07], 0.07, [0.4, 0.8, 0.55]);
        let style = if live(tex) {
            sc.item(self.sky, &scaling([SKY_R; 3]), Style::backdrop());
            let p = sc.probe([0.0, bob, 0.0]);
            Style::lit([0.97, 0.97, 1.0, 1.0], 1.0, 90.0).chrome(p)
        } else if tex < 0 {
            // Plain: the shader's own finish, a pure mirror of the environment.
            let m = EMBLEM_MIRROR;
            Style::lit([m, m, m, 1.0], 0.0, 1.0).textured(EMBLEM_ENV, 1.0)
        } else {
            Style::lit([1.0; 4], 1.0, 64.0).textured(tex, 0.8)
        };
        sc.item(self.mesh, &mul(&mirror_y(EMBLEM_FLOOR), &model), style.tint([0.55, 0.55, 0.65, 1.0]));
        sc.item(self.floor, &translation([0.0, EMBLEM_FLOOR, 0.0]), Style::lit([1.0, 1.0, 1.0, 0.8], 0.4, 30.0));
        sc.item(self.grid, &translation([0.0, EMBLEM_FLOOR + 0.003, 0.0]), Style::lines([1.0, 1.0, 1.0, 0.28]));
        sc.item(self.mesh, &model, style);
    }
}

// ---------------------------------------------------------------- teapot

pub struct Teapot {
    spin: Spin,
    sky: usize,
    mesh: usize,
    shadow: usize,
    floor: usize,
}

impl Teapot {
    fn new(sc: &mut Scene) -> Teapot {
        let mesh = sc.add(models::teapot(WHITE));
        let mut d = MeshBuf::default();
        disc(&mut d, 40, [0.0; 3]);
        let shadow = sc.add(d);
        let mut f = MeshBuf::default();
        checker(&mut f, 24.0, 24, [0.16, 0.17, 0.24], [0.11, 0.12, 0.18]);
        let floor = sc.add(f);
        let rot = axis_angle(X, 0.25);
        Teapot { spin: Spin::new(rot, [0.0, 0.5]), sky: sky_mesh(sc), mesh, shadow, floor }
    }

    fn update(&mut self, dt: f32, aspect: f32, sc: &mut Scene, tex: i32) {
        self.spin.update(dt);
        let model = mul(&translation([0.0, 0.25, 0.0]), &mul(&self.spin.rot, &translation([0.0, -1.0, 0.0])));
        sc.camera([0.0, 2.2, 7.8], [0.0, 0.0, 0.0], Y, 0.72, aspect, 200.0);
        sc.look([0.05, 0.06, 0.10], 0.05, [0.5, 0.85, 0.45]);
        let chrome = live(tex);
        if chrome {
            sc.item(self.sky, &scaling([SKY_R; 3]), Style::backdrop());
        }
        sc.item(self.floor, &translation([0.0, -1.9, 0.0]), Style::lit([1.0; 4], 0.2, 20.0));
        sc.item(self.shadow, &mul(&translation([0.0, -1.89, 0.0]), &scaling([2.3, 1.0, 1.6])), Style::flat([0.0, 0.0, 0.0, 0.45]));
        let style = if chrome {
            let p = sc.probe([0.0, 0.25, 0.0]);
            Style::lit([0.97, 0.97, 1.0, 1.0], 1.0, 90.0).chrome(p)
        } else {
            Style::lit([0.95, 0.95, 0.97, 1.0], 0.9, 60.0).textured(tex, 0.9)
        };
        sc.item(self.mesh, &model, style);
    }
}

// ---------------------------------------------------------------- reflections

pub struct Reflect {
    orbit: Orbit,
    sky: usize,
    sphere: usize,
    torus: usize,
    teapot: usize,
    floor: usize,
    t: f32,
}

impl Reflect {
    fn new(sc: &mut Scene) -> Reflect {
        let mut s = MeshBuf::default();
        sphere(&mut s, 32, 48, WHITE);
        let sphere = sc.add(s);
        let mut t = MeshBuf::default();
        torus(&mut t, 0.9, 0.32, WHITE);
        let torus = sc.add(t);
        let teapot = sc.add(models::teapot(WHITE));
        let mut f = MeshBuf::default();
        checker(&mut f, 12.0, 16, [0.85, 0.85, 0.88], [0.12, 0.13, 0.22]);
        let floor = sc.add(f);
        let sky = sky_mesh(sc);
        Reflect { orbit: Orbit { yaw: 0.4, pitch: 0.32, vel: 0.15, drag: false, auto: 0.15 }, sky, sphere, torus, teapot, floor, t: 0.0 }
    }

    fn update(&mut self, dt: f32, aspect: f32, sc: &mut Scene, tex: i32) {
        self.t += dt;
        self.orbit.update(dt);
        let t = self.t;
        let target = [0.0, 1.1, 0.0];
        sc.camera(self.orbit.eye(target, 8.5), target, Y, 0.75, aspect, 200.0);
        sc.look([0.04, 0.04, 0.08], 0.05, [0.3, 0.9, 0.4]);
        let objs = [
            (self.sphere, mul(&translation([-2.2, 1.3 + 0.25 * (t * 1.4).sin(), 0.6]), &scaling([0.95; 3])), [1.0, 1.0, 1.0]),
            (
                self.torus,
                mul(&translation([2.2, 1.5 + 0.2 * (t * 1.1 + 1.0).sin(), 0.4]), &mul(&axis_angle(Y, t * 0.6), &axis_angle(X, 1.1 + t * 0.9))),
                [1.0, 0.82, 0.45],
            ),
            (
                self.teapot,
                mul(&translation([0.0, 0.55 + 0.15 * (t * 0.9 + 2.0).sin(), -1.9]), &mul(&axis_angle(Y, -t * 0.5), &scaling([0.62; 3]))),
                [0.75, 0.9, 1.0],
            ),
        ];
        let chrome = live(tex);
        let mut styles = Vec::with_capacity(3);
        for (k, (_, model, c)) in objs.iter().enumerate() {
            let base = Style::lit([c[0], c[1], c[2], 1.0], 1.0, 90.0);
            styles.push(if chrome {
                // Probe at the object's centre (the teapot's origin is its base).
                let lift = if k == 2 { 0.62 } else { 0.0 };
                base.chrome(sc.probe([model[12], model[13] + lift, model[14]]))
            } else {
                base.textured(tex, 0.92)
            });
        }
        if chrome {
            sc.item(self.sky, &scaling([SKY_R; 3]), Style::backdrop());
        }
        for (k, (mesh, model, c)) in objs.iter().enumerate() {
            let dim = [c[0] * 0.7, c[1] * 0.7, c[2] * 0.75, 1.0];
            sc.item(*mesh, &mul(&mirror_y(0.0), model), styles[k].tint(dim));
        }
        sc.item(self.floor, &translation([0.0, 0.0, 0.0]), Style::lit([1.0, 1.0, 1.0, 0.72], 0.6, 40.0));
        for (k, (mesh, model, _)) in objs.iter().enumerate() {
            sc.item(*mesh, model, styles[k]);
        }
    }
}

// ---------------------------------------------------------------- flight

const G: usize = 128;
const CELL: f32 = 1.25;

fn terrain_h(x: f32, z: f32) -> f32 {
    let e = fbm(x / 70.0, z / 70.0, 5, 1);
    let h = (e - 0.45) * 46.0;
    if h > 0.0 {
        h * (1.0 + h * 0.03)
    } else {
        h
    }
}

fn terrain_color(h: f32, slope: f32) -> V3 {
    if h < 0.0 {
        let d = (-h / 14.0).min(1.0);
        return v_lerp([0.62, 0.56, 0.38], [0.20, 0.22, 0.20], d);
    }
    let sand = [0.84, 0.78, 0.56];
    let grass = [0.30, 0.55, 0.22];
    let forest = [0.14, 0.36, 0.15];
    let rock = [0.50, 0.45, 0.40];
    let snow = [0.95, 0.96, 0.99];
    let mut c = v_lerp(sand, grass, smoothstep(0.6, 1.6, h));
    c = v_lerp(c, forest, smoothstep(6.0, 11.0, h));
    c = v_lerp(c, rock, smoothstep(14.0, 20.0, h).max(smoothstep(0.35, 0.55, slope) * smoothstep(1.0, 3.0, h)));
    v_lerp(c, snow, smoothstep(23.0, 27.0, h) * (1.0 - smoothstep(0.5, 0.7, slope)))
}

pub struct Flight {
    pos: V3,
    yaw: f32,
    bank: f32,
    vy: f32,
    cam: V3,
    steer: Option<[f32; 2]>,
    key_bank: f32,
    key_climb: f32,
    t: f32,
    jet: usize,
    ground: usize,
    water: usize,
    hs: Vec<f32>,
}

impl Flight {
    fn new(sc: &mut Scene) -> Flight {
        let jet = sc.add(models::jet());
        let ground = sc.add(MeshBuf { v: Vec::new(), i: grid_indices(G) });
        let mut w = MeshBuf::default();
        quad_xz(&mut w, 1.0, WHITE);
        let water = sc.add(w);
        let pos = [0.0, terrain_h(0.0, 0.0).max(0.0) + 12.0, 0.0];
        Flight {
            pos,
            yaw: 0.0,
            bank: 0.0,
            vy: 0.0,
            cam: v_add(pos, [0.0, 4.0, 12.0]),
            steer: None,
            key_bank: 0.0,
            key_climb: 0.0,
            t: 0.0,
            jet,
            ground,
            water,
            hs: vec![0.0; G * G],
        }
    }

    fn update(&mut self, dt: f32, aspect: f32, sc: &mut Scene) {
        self.t += dt;
        let speed = 17.0;
        let fwd = [self.yaw.sin(), 0.0, -self.yaw.cos()];
        let ground_at = |p: V3| terrain_h(p[0], p[2]).max(0.0);
        let ground = ground_at(self.pos).max(ground_at(v_add(self.pos, v_scale(fwd, 14.0))));
        self.key_bank *= (-1.5 * dt).exp();
        self.key_climb *= (-1.5 * dt).exp();
        let (bank_t, vy_t) = match self.steer {
            Some(p) => ((p[0] * 1.1).clamp(-0.95, 0.95), p[1] * 10.0),
            None => ((self.t * 0.21).sin() * 0.4 + self.key_bank, (ground + 9.0 - self.pos[1]) * 0.8 + self.key_climb),
        };
        self.bank += (bank_t.clamp(-0.95, 0.95) - self.bank) * (dt * 2.5).min(1.0);
        self.vy += (vy_t.clamp(-9.0, 9.0) - self.vy) * (dt * 2.0).min(1.0);
        self.yaw += self.bank * 0.85 * dt;
        self.pos = v_add(self.pos, v_scale(fwd, speed * dt));
        self.pos[1] += self.vy * dt;
        let floor = ground + 2.5;
        if self.pos[1] < floor {
            self.pos[1] = floor;
            self.vy = self.vy.max(0.0);
        }
        self.pos[1] = self.pos[1].min(ground + 45.0);

        // Terrain patch centred ahead of the plane, snapped to the grid.
        let centre = v_add(self.pos, v_scale(fwd, 45.0));
        let ox = (centre[0] / CELL).floor() as i32 - (G / 2) as i32;
        let oz = (centre[2] / CELL).floor() as i32 - (G / 2) as i32;
        for r in 0..G {
            for c in 0..G {
                self.hs[r * G + c] = terrain_h((ox + c as i32) as f32 * CELL, (oz + r as i32) as f32 * CELL);
            }
        }
        let mut m = MeshBuf { v: Vec::with_capacity(G * G * FPV), i: Vec::new() };
        for r in 0..G {
            for c in 0..G {
                let h = self.hs[r * G + c];
                let hx = self.hs[r * G + (c + 1).min(G - 1)] - self.hs[r * G + c.saturating_sub(1)];
                let hz = self.hs[(r + 1).min(G - 1) * G + c] - self.hs[r.saturating_sub(1) * G + c];
                let n = v_norm([-hx, 2.0 * CELL, -hz]);
                let p = [(ox + c as i32) as f32 * CELL, h, (oz + r as i32) as f32 * CELL];
                m.vert(p, n, terrain_color(h, 1.0 - n[1]), [0.0; 2]);
            }
        }
        sc.replace(self.ground, m);

        let pitch = (self.vy / speed).atan();
        let model = mul(
            &translation(self.pos),
            &mul(&axis_angle(Y, PI - self.yaw), &mul(&axis_angle(X, -pitch), &axis_angle([0.0, 0.0, 1.0], self.bank))),
        );
        let want = v_add(v_sub(self.pos, v_scale(fwd, 11.0)), [0.0, 3.4, 0.0]);
        self.cam = v_lerp(self.cam, want, (dt * 3.0).min(1.0));
        self.cam[1] = self.cam[1].max(ground_at(self.cam) + 1.5);
        let right = [self.yaw.cos(), 0.0, self.yaw.sin()];
        let up = v_add(v_scale(Y, (self.bank * 0.35).cos()), v_scale(right, (self.bank * 0.35).sin()));
        let sky = [0.64, 0.74, 0.88];
        sc.camera(self.cam, v_add(self.pos, v_add(v_scale(fwd, 4.0), [0.0, 0.8, 0.0])), up, 0.8, aspect, 400.0);
        sc.look(sky, 0.0105, [0.45, 0.75, 0.3]);
        sc.item(self.ground, &scaling([1.0; 3]), Style::lit([1.0; 4], 0.05, 8.0));
        let wc = [centre[0], 0.0, centre[2]];
        sc.item(self.water, &mul(&translation(wc), &scaling([G as f32 * CELL * 0.5, 1.0, G as f32 * CELL * 0.5])), Style::lit([0.16, 0.40, 0.62, 0.8], 1.0, 90.0));
        sc.item(self.jet, &model, Style::lit([1.0; 4], 0.8, 50.0));
    }

    fn key(&mut self, k: u32) {
        match k {
            0 => self.key_bank = (self.key_bank - 0.35).max(-0.9),
            1 => self.key_bank = (self.key_bank + 0.35).min(0.9),
            2 => self.key_climb += 4.0,
            3 => self.key_climb -= 4.0,
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- ripple

const RN: usize = 110;
const RE: f32 = 3.2;

pub struct Ripple {
    h: Vec<f32>,
    p: Vec<f32>,
    acc: f32,
    next_drop: f32,
    drag: bool,
    last_drop: Option<[f32; 2]>,
    rng: Rng,
    t: f32,
    water: usize,
    rim: usize,
}

impl Ripple {
    fn new(sc: &mut Scene) -> Ripple {
        let water = sc.add(MeshBuf { v: Vec::new(), i: grid_indices(RN) });
        let mut r = MeshBuf::default();
        let (e, w) = (RE, 0.35);
        let stone = [0.72, 0.69, 0.63];
        cuboid(&mut r, [-e - w, -0.6, -e - w], [e + w, 0.12, -e], stone);
        cuboid(&mut r, [-e - w, -0.6, e], [e + w, 0.12, e + w], stone);
        cuboid(&mut r, [-e - w, -0.6, -e], [-e, 0.12, e], stone);
        cuboid(&mut r, [e, -0.6, -e], [e + w, 0.12, e], stone);
        let rim = sc.add(r);
        Ripple {
            h: vec![0.0; RN * RN],
            p: vec![0.0; RN * RN],
            acc: 0.0,
            next_drop: 0.3,
            drag: false,
            last_drop: None,
            rng: Rng(0x2545_f491),
            t: 0.0,
            water,
            rim,
        }
    }

    fn drop(&mut self, x: f32, z: f32, amp: f32) {
        let cell = 2.0 * RE / (RN - 1) as f32;
        let (cx, cz) = ((x + RE) / cell, (z + RE) / cell);
        let rad = 3.0f32;
        for r in (cz - 3.0 * rad).max(1.0) as usize..((cz + 3.0 * rad) as usize).min(RN - 1) {
            for c in (cx - 3.0 * rad).max(1.0) as usize..((cx + 3.0 * rad) as usize).min(RN - 1) {
                let d2 = (c as f32 - cx).powi(2) + (r as f32 - cz).powi(2);
                self.h[r * RN + c] -= amp * (-d2 / (2.0 * rad * rad)).exp();
            }
        }
    }

    fn hit(sc: &Scene, p: [f32; 2]) -> Option<[f32; 2]> {
        let (o, d) = sc.ray(p);
        if d[1] >= -1e-4 {
            return None;
        }
        let t = -o[1] / d[1];
        let (x, z) = (o[0] + d[0] * t, o[2] + d[2] * t);
        (x.abs() < RE && z.abs() < RE).then_some([x, z])
    }

    fn pointer(&mut self, sc: &Scene, p: [f32; 2], first: bool) {
        if let Some(q) = Ripple::hit(sc, p) {
            let far = self.last_drop.is_none_or(|l| (l[0] - q[0]).hypot(l[1] - q[1]) > 0.15);
            if first || far {
                self.drop(q[0], q[1], if first { 1.3 } else { 0.4 });
                self.last_drop = Some(q);
            }
        }
    }

    fn update(&mut self, dt: f32, aspect: f32, sc: &mut Scene) {
        self.t += dt;
        self.next_drop -= dt;
        if self.next_drop <= 0.0 && !self.drag {
            let (x, z, a) = (self.rng.range(-2.6, 2.6), self.rng.range(-2.6, 2.6), self.rng.range(0.5, 1.1));
            self.drop(x, z, a);
            self.next_drop = self.rng.range(0.5, 1.6);
        }
        self.acc = (self.acc + dt).min(4.0 / 60.0);
        while self.acc >= 1.0 / 60.0 {
            self.acc -= 1.0 / 60.0;
            for r in 1..RN - 1 {
                for c in 1..RN - 1 {
                    let k = r * RN + c;
                    let lap = self.h[k - 1] + self.h[k + 1] + self.h[k - RN] + self.h[k + RN] - 4.0 * self.h[k];
                    self.p[k] = (2.0 * self.h[k] - self.p[k] + 0.32 * lap) * 0.993;
                }
            }
            std::mem::swap(&mut self.h, &mut self.p);
        }
        let cell = 2.0 * RE / (RN - 1) as f32;
        let ys = 0.11;
        let mut m = MeshBuf { v: Vec::with_capacity(RN * RN * FPV), i: Vec::new() };
        for r in 0..RN {
            for c in 0..RN {
                let k = r * RN + c;
                let h = self.h[k] * ys;
                let hx = (self.h[r * RN + (c + 1).min(RN - 1)] - self.h[r * RN + c.saturating_sub(1)]) * ys;
                let hz = (self.h[(r + 1).min(RN - 1) * RN + c] - self.h[r.saturating_sub(1) * RN + c]) * ys;
                let n = v_norm([-hx, 2.0 * cell, -hz]);
                let crest = (h * 6.0).clamp(0.0, 1.0);
                let col = v_lerp([0.06, 0.30, 0.50], [0.75, 0.88, 0.95], crest);
                m.vert([-RE + c as f32 * cell, h, -RE + r as f32 * cell], n, col, [0.0; 2]);
            }
        }
        sc.replace(self.water, m);
        let a = self.t * 0.06;
        sc.camera([a.sin() * 8.2, 6.2, a.cos() * 8.2], [0.0, -0.4, 0.0], Y, 0.75, aspect, 80.0);
        sc.look([0.03, 0.04, 0.09], 0.035, [-a.sin() * 0.7, 0.55, -a.cos() * 0.7]);
        sc.item(self.rim, &scaling([1.0; 3]), Style::lit([1.0; 4], 0.15, 12.0));
        sc.item(self.water, &scaling([1.0; 3]), Style::lit([1.0; 4], 0.7, 140.0));
    }
}

// ---------------------------------------------------------------- bounce

const BW: f32 = 3.0;
const BH: f32 = 4.5;

struct Ball {
    p: V3,
    v: V3,
    r: f32,
    c: V3,
}

pub struct Bounce {
    balls: Vec<Ball>,
    orbit: Orbit,
    press: Option<[f32; 2]>,
    travel: f32,
    rng: Rng,
    calm: f32,
    sphere: usize,
    floor: usize,
    frame: usize,
    shadow: usize,
}

impl Bounce {
    fn new(sc: &mut Scene) -> Bounce {
        let mut rng = Rng(0x9e37_79b9);
        let cols = [
            [0.85, 0.15, 0.18],
            [0.95, 0.62, 0.12],
            [0.92, 0.86, 0.22],
            [0.22, 0.70, 0.32],
            [0.18, 0.55, 0.90],
            [0.42, 0.32, 0.86],
            [0.78, 0.30, 0.78],
            [0.92, 0.92, 0.95],
        ];
        let balls = (0..14)
            .map(|k| Ball {
                p: [rng.range(-2.4, 2.4), rng.range(1.0, 4.0), rng.range(-2.4, 2.4)],
                v: [rng.range(-3.0, 3.0), rng.range(-1.0, 3.0), rng.range(-3.0, 3.0)],
                r: rng.range(0.28, 0.5),
                c: cols[k % cols.len()],
            })
            .collect();
        let mut s = MeshBuf::default();
        sphere(&mut s, 18, 28, WHITE);
        let sphere = sc.add(s);
        let mut f = MeshBuf::default();
        checker(&mut f, BW, 10, [0.86, 0.86, 0.9], [0.22, 0.25, 0.45]);
        let floor = sc.add(f);
        let mut l = MeshBuf::default();
        let col = [0.55, 0.72, 1.0];
        for (x, z) in [(-BW, -BW), (BW, -BW), (BW, BW), (-BW, BW)] {
            line(&mut l, [x, 0.0, z], [x, BH, z], col);
        }
        for k in 0..4 {
            let c = [(-BW, -BW), (BW, -BW), (BW, BW), (-BW, BW)];
            let (a, b) = (c[k], c[(k + 1) % 4]);
            line(&mut l, [a.0, BH, a.1], [b.0, BH, b.1], col);
        }
        let frame = sc.add(l);
        let mut d = MeshBuf::default();
        disc(&mut d, 28, [0.0; 3]);
        let shadow = sc.add(d);
        Bounce {
            balls,
            orbit: Orbit { yaw: 0.5, pitch: 0.45, vel: 0.12, drag: false, auto: 0.12 },
            press: None,
            travel: 0.0,
            rng,
            calm: 0.0,
            sphere,
            floor,
            frame,
            shadow,
        }
    }

    fn kick(&mut self) {
        for b in &mut self.balls {
            b.v = v_add(b.v, [self.rng.range(-3.5, 3.5), self.rng.range(5.0, 9.0), self.rng.range(-3.5, 3.5)]);
        }
    }

    fn update(&mut self, dt: f32, aspect: f32, sc: &mut Scene) {
        let steps = 4;
        let h = dt / steps as f32;
        let e = 0.86;
        for _ in 0..steps {
            for b in &mut self.balls {
                b.v[1] -= 9.8 * h;
                b.p = v_add(b.p, v_scale(b.v, h));
                for (ax, lo, hi) in [(0, -BW, BW), (1, 0.0, BH), (2, -BW, BW)] {
                    if b.p[ax] - b.r < lo {
                        b.p[ax] = lo + b.r;
                        b.v[ax] = b.v[ax].abs() * e;
                    } else if b.p[ax] + b.r > hi {
                        b.p[ax] = hi - b.r;
                        b.v[ax] = -b.v[ax].abs() * e;
                    }
                }
            }
            let n = self.balls.len();
            for i in 0..n {
                for j in i + 1..n {
                    let (a, b) = self.balls.split_at_mut(j);
                    let (a, b) = (&mut a[i], &mut b[0]);
                    let d = v_sub(b.p, a.p);
                    let dist = v_dot(d, d).sqrt();
                    let rr = a.r + b.r;
                    if dist < rr && dist > 1e-5 {
                        let nrm = v_scale(d, 1.0 / dist);
                        let (ma, mb) = (a.r.powi(3), b.r.powi(3));
                        let push = (rr - dist) / (ma + mb);
                        a.p = v_sub(a.p, v_scale(nrm, push * mb));
                        b.p = v_add(b.p, v_scale(nrm, push * ma));
                        let vn = v_dot(v_sub(b.v, a.v), nrm);
                        if vn < 0.0 {
                            let j = -(1.0 + 0.92) * vn / (1.0 / ma + 1.0 / mb);
                            a.v = v_sub(a.v, v_scale(nrm, j / ma));
                            b.v = v_add(b.v, v_scale(nrm, j / mb));
                        }
                    }
                }
            }
        }
        // Keep the show going: kick again once everything has settled.
        let energy: f32 = self.balls.iter().map(|b| v_dot(b.v, b.v) + 2.0 * 9.8 * b.p[1]).sum::<f32>() / self.balls.len() as f32;
        self.calm = if energy < 18.0 { self.calm + dt } else { 0.0 };
        if self.calm > 2.5 {
            self.calm = 0.0;
            self.kick();
        }

        self.orbit.update(dt);
        let target = [0.0, 1.5, 0.0];
        sc.camera(self.orbit.eye(target, 11.0), target, Y, 0.75, aspect, 100.0);
        sc.look([0.04, 0.045, 0.09], 0.025, [0.35, 0.9, 0.45]);
        sc.item(self.floor, &scaling([1.0; 3]), Style::lit([1.0; 4], 0.3, 30.0));
        sc.item(self.frame, &scaling([1.0; 3]), Style::lines([1.0, 1.0, 1.0, 0.7]));
        for k in 0..self.balls.len() {
            let b = &self.balls[k];
            let s = b.r * (1.0 + b.p[1] * 0.15);
            let a = 0.5 * (1.0 - b.p[1] / BH * 0.8);
            let m = mul(&translation([b.p[0], 0.006 + k as f32 * 0.0004, b.p[2]]), &scaling([s, 1.0, s]));
            sc.item(self.shadow, &m, Style::flat([0.0, 0.0, 0.0, a]));
        }
        for b in &self.balls {
            let m = mul(&translation(b.p), &scaling([b.r; 3]));
            sc.item(self.sphere, &m, Style::lit([b.c[0], b.c[1], b.c[2], 1.0], 0.9, 70.0));
        }
    }
}

// ---------------------------------------------------------------- dispatch

pub enum Demo {
    Emblem(Emblem),
    Teapot(Teapot),
    Reflect(Reflect),
    Flight(Flight),
    Ripple(Ripple),
    Bounce(Bounce),
}

impl Demo {
    pub fn new(kind: usize, sc: &mut Scene) -> Demo {
        sc.reset();
        match kind {
            0 => Demo::Emblem(Emblem::new(sc)),
            1 => Demo::Teapot(Teapot::new(sc)),
            2 => Demo::Reflect(Reflect::new(sc)),
            3 => Demo::Flight(Flight::new(sc)),
            4 => Demo::Ripple(Ripple::new(sc)),
            _ => Demo::Bounce(Bounce::new(sc)),
        }
    }

    pub fn update(&mut self, dt: f32, aspect: f32, sc: &mut Scene, tex: i32) {
        sc.items.clear();
        sc.probes.clear();
        let dt = dt.min(1.0 / 20.0);
        match self {
            Demo::Emblem(d) => d.update(dt, aspect, sc, tex),
            Demo::Teapot(d) => d.update(dt, aspect, sc, tex),
            Demo::Reflect(d) => d.update(dt, aspect, sc, tex),
            Demo::Flight(d) => d.update(dt, aspect, sc),
            Demo::Ripple(d) => d.update(dt, aspect, sc),
            Demo::Bounce(d) => d.update(dt, aspect, sc),
        }
    }

    pub fn down(&mut self, p: [f32; 2], sc: &Scene) {
        match self {
            Demo::Emblem(d) => {
                d.touched = true;
                d.spin.drag = true;
            }
            Demo::Teapot(Teapot { spin, .. }) => spin.drag = true,
            Demo::Reflect(d) => d.orbit.drag = true,
            Demo::Flight(d) => d.steer = Some(p),
            Demo::Ripple(d) => {
                d.drag = true;
                d.last_drop = None;
                d.pointer(sc, p, true);
            }
            Demo::Bounce(d) => {
                d.press = Some(p);
                d.travel = 0.0;
                d.orbit.drag = true;
            }
        }
    }

    pub fn moved(&mut self, p: [f32; 2], delta: [f32; 2], aspect: f32, sc: &Scene) {
        match self {
            Demo::Emblem(Emblem { spin, .. }) | Demo::Teapot(Teapot { spin, .. }) => {
                if spin.drag {
                    spin.acc[0] += delta[0] * aspect;
                    spin.acc[1] += delta[1];
                }
            }
            Demo::Reflect(d) => {
                if d.orbit.drag {
                    d.orbit.drag(delta, aspect)
                }
            }
            Demo::Flight(d) => {
                if d.steer.is_some() {
                    d.steer = Some(p)
                }
            }
            Demo::Ripple(d) => {
                if d.drag {
                    d.pointer(sc, p, false)
                }
            }
            Demo::Bounce(d) => {
                if d.press.is_some() {
                    d.travel += delta[0].hypot(delta[1]);
                    d.orbit.drag(delta, aspect);
                }
            }
        }
    }

    pub fn up(&mut self) {
        match self {
            Demo::Emblem(Emblem { spin, .. }) | Demo::Teapot(Teapot { spin, .. }) => spin.drag = false,
            Demo::Reflect(d) => d.orbit.drag = false,
            Demo::Flight(d) => d.steer = None,
            Demo::Ripple(d) => d.drag = false,
            Demo::Bounce(d) => {
                if d.press.take().is_some() && d.travel < 0.02 {
                    d.kick();
                }
                d.orbit.drag = false;
            }
        }
    }

    pub fn key(&mut self, k: u32) {
        match self {
            Demo::Emblem(d) => {
                d.touched = true;
                d.spin.key(k);
            }
            Demo::Teapot(Teapot { spin, .. }) => spin.key(k),
            Demo::Reflect(d) => match k {
                0 => d.orbit.vel -= 0.8,
                1 => d.orbit.vel += 0.8,
                2 => d.orbit.pitch = (d.orbit.pitch + 0.1).min(1.25),
                3 => d.orbit.pitch = (d.orbit.pitch - 0.1).max(0.08),
                _ => {}
            },
            Demo::Flight(d) => d.key(k),
            Demo::Ripple(d) => {
                let (x, z) = (d.rng.range(-2.5, 2.5), d.rng.range(-2.5, 2.5));
                d.drop(x, z, 1.5);
            }
            Demo::Bounce(d) => {
                if k == 4 || k == 2 {
                    d.kick()
                } else if k < 2 {
                    d.orbit.yaw += if k == 0 { -0.25 } else { 0.25 }
                }
            }
        }
    }
}
