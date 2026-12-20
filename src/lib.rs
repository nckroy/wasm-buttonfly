//! buttonfly in WebAssembly: the menu tree, layout, picking and the flying /
//! flipping animation all live here. The JavaScript host only uploads the
//! mesh and label textures and issues one draw call per button.
//!
//! Per frame the host calls `frame(dt)`, which returns the number of buttons
//! to draw; `instances()` points at that many records of `STRIDE` floats:
//! model matrix (16), normal matrix (16), rgb (3), label texture layer (1).

mod demos;
mod math;
mod menu;
mod mesh;
mod models;
mod scene;
mod textures;

use math::*;
use menu::Node;
use std::cell::UnsafeCell;
use std::f32::consts::PI;

const FOV: f32 = 0.70; // vertical field of view, radians (about 40 degrees)
const D: f32 = 10.0; // distance from the eye to the button plane
const DF: f32 = 3.5; // distance at which an opened button fills the view
const STRIDE: usize = 36;

const T_OPEN: f32 = 0.95;
const T_CLOSE: f32 = 0.85;
const T_FLY: f32 = 0.75; // one child's flight when a menu emerges
const T_LAUNCH: f32 = 0.9;
const T_FADE_IN: f32 = 0.45;
const T_FADE_OUT: f32 = 0.3;

#[derive(Clone, Copy, PartialEq)]
enum After {
    Close,
    Top,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Idle,
    /// The current menu's buttons fly out from the centre.
    Emerge(f32),
    /// A button (child of current) flips over and flies forward to fill the view.
    Open(usize, f32),
    /// The current menu's buttons fly back into the centre.
    Collapse(f32, After),
    /// A button (child of current) flips back from filling the view to its slot.
    Close(usize, f32),
    /// A leaf button spins in place, then its action runs.
    Launch(usize, f32),
    /// A demo button has opened: its demo runs, fading in from the button's colour.
    Demo(usize, f32),
    /// Leaving a demo: fade back to the button's colour, then close it.
    DemoOut(usize, f32, After),
}

struct Layout {
    cols: usize,
    rows: usize,
    s: f32,
    pos: Vec<[f32; 2]>,
}

struct App {
    nodes: Vec<Node>,
    aspect: f32,
    current: usize,
    mode: Mode,
    hover: Option<usize>,
    hl: Vec<f32>,
    ptr: Option<[f32; 2]>,
    ptr_dirty: bool,
    kbd: bool,
    speed: f32,
    action: i32,
    out: Vec<f32>,
    vp: M4,
    mesh: Vec<f32>,
    sbuf: Vec<u8>,
    demo: Option<demos::Demo>,
    scene: scene::Scene,
    tex: i32,
    pending_top: bool,
    last_ptr: Option<[f32; 2]>,
    tex_buf: Vec<u8>,
}

struct Global(UnsafeCell<Option<App>>);
// wasm32-unknown-unknown is single threaded.
unsafe impl Sync for Global {}
static APP: Global = Global(UnsafeCell::new(None));

fn app() -> &'static mut App {
    unsafe { (*APP.0.get()).get_or_insert_with(App::new) }
}

fn half_h(dist: f32) -> f32 {
    dist * (FOV * 0.5).tan()
}

impl App {
    fn new() -> App {
        let m = menu::parse("\"buttonfly\"\n").unwrap();
        App {
            hl: vec![0.0; m.nodes.len()],
            nodes: m.nodes,
            aspect: 1.6,
            current: 0,
            mode: Mode::Emerge(0.0),
            hover: None,
            ptr: None,
            ptr_dirty: false,
            kbd: false,
            speed: 1.0,
            action: -1,
            out: Vec::new(),
            vp: perspective(FOV, 1.6, 0.1, 200.0),
            mesh: mesh::build(),
            sbuf: Vec::new(),
            demo: None,
            scene: scene::Scene::new(),
            tex: -1,
            pending_top: false,
            last_ptr: None,
            tex_buf: Vec::new(),
        }
    }

    fn layout(&self, menu: usize) -> Layout {
        let n = self.nodes[menu].children.len().max(1);
        let hh = half_h(D);
        let hw = hh * self.aspect;
        let (gx, gy) = (1.22, 1.45); // cell size relative to the button
        let (avail_w, avail_h) = (2.0 * hw * 0.9, 2.0 * hh * 0.8);
        let (mut cols, mut s) = (1, 0.0f32);
        for c in 1..=n {
            let r = n.div_ceil(c);
            let sc = (avail_w / (c as f32 * 2.0 * mesh::HW * gx)).min(avail_h / (r as f32 * 2.0 * mesh::HH * gy));
            if sc > s + 1e-4 {
                s = sc;
                cols = c;
            }
        }
        let s = s.min(hh * 0.3);
        let rows = n.div_ceil(cols);
        let (cw, ch) = (2.0 * mesh::HW * gx * s, 2.0 * mesh::HH * gy * s);
        let mut pos = Vec::with_capacity(n);
        for i in 0..n {
            let (row, col) = (i / cols, i % cols);
            let in_row = if row == rows - 1 { n - cols * (rows - 1) } else { cols };
            let x = (col as f32 - (in_row as f32 - 1.0) * 0.5) * cw;
            let y = ((rows as f32 - 1.0) * 0.5 - row as f32) * ch;
            pos.push([x, y]);
        }
        Layout { cols, rows, s, pos }
    }

    fn demo_of(&self, id: usize) -> Option<usize> {
        if self.nodes[id].children.is_empty() {
            demos::kind(&self.nodes[id].action)
        } else {
            None
        }
    }

    fn in_demo(&self) -> bool {
        matches!(self.mode, Mode::Demo(..) | Mode::DemoOut(..))
    }

    fn load(&mut self, m: menu::Menu) {
        self.demo = None;
        self.scene.reset();
        self.hl = vec![0.0; m.nodes.len()];
        self.nodes = m.nodes;
        self.current = 0;
        self.hover = None;
        self.mode = Mode::Emerge(0.0);
    }

    fn emerge_time(&self) -> (f32, f32) {
        let n = self.nodes[self.current].children.len() as f32;
        let stagger = (0.45 / n).min(0.06);
        (stagger, T_FLY + stagger * (n - 1.0))
    }

    fn hit(&self, p: [f32; 2]) -> Option<usize> {
        let hh = half_h(D);
        let (x, y) = (p[0] * hh * self.aspect, p[1] * hh);
        let lay = self.layout(self.current);
        let (bw, bh) = (mesh::HW * lay.s, mesh::HH * lay.s);
        let kids = &self.nodes[self.current].children;
        kids.iter()
            .zip(lay.pos.iter())
            .find(|(_, q)| (x - q[0]).abs() <= bw && (y - q[1]).abs() <= bh)
            .map(|(&id, _)| id)
    }

    fn select(&mut self, id: usize) {
        if self.mode != Mode::Idle || self.nodes[id].parent != self.current || id == 0 {
            return;
        }
        let opens = !self.nodes[id].children.is_empty() || self.demo_of(id).is_some();
        self.mode = if opens { Mode::Open(id, 0.0) } else { Mode::Launch(id, 0.0) };
    }

    fn back(&mut self, after: After) {
        if let Mode::Demo(id, t) = self.mode {
            // Leave from however far the fade-in had got.
            let t = (1.0 - (t / T_FADE_IN).min(1.0)) * T_FADE_OUT;
            self.mode = Mode::DemoOut(id, t, after);
            return;
        }
        if self.current != 0 {
            match self.mode {
                Mode::Idle => {
                    let (_, total) = self.emerge_time();
                    self.mode = Mode::Collapse(total, after);
                }
                // Reverse an emerging menu from wherever it has got to.
                Mode::Emerge(t) => self.mode = Mode::Collapse(t, after),
                _ => {}
            }
        }
    }

    fn to_idle(&mut self) {
        self.mode = Mode::Idle;
        if !self.kbd {
            self.ptr_dirty = true;
        }
        if std::mem::take(&mut self.pending_top) {
            self.back(After::Top);
        }
    }

    fn step(&mut self, dt: f32) {
        match self.mode {
            Mode::Idle => {}
            Mode::Emerge(t) => {
                let t = t + dt;
                if t >= self.emerge_time().1 {
                    self.to_idle()
                } else {
                    self.mode = Mode::Emerge(t)
                }
            }
            Mode::Open(id, t) => {
                let t = t + dt;
                if t >= T_OPEN {
                    if let Some(kind) = self.demo_of(id) {
                        self.demo = Some(demos::Demo::new(kind, &mut self.scene));
                        if let Some(t) = demos::default_texture(kind) {
                            self.tex = t;
                        }
                        self.mode = Mode::Demo(id, 0.0);
                    } else {
                        self.current = id;
                        self.hover = None;
                        self.mode = Mode::Emerge(0.0);
                    }
                } else {
                    self.mode = Mode::Open(id, t)
                }
            }
            Mode::Collapse(t, after) => {
                let t = t - dt * 1.5;
                if t > 0.0 {
                    self.mode = Mode::Collapse(t, after);
                } else if after == After::Top {
                    self.current = 0;
                    self.hover = None;
                    self.mode = Mode::Emerge(0.0);
                } else {
                    let id = self.current;
                    self.current = self.nodes[id].parent;
                    self.hover = Some(id);
                    self.mode = Mode::Close(id, 0.0);
                }
            }
            Mode::Close(id, t) => {
                let t = t + dt;
                if t >= T_CLOSE {
                    self.to_idle()
                } else {
                    self.mode = Mode::Close(id, t)
                }
            }
            Mode::Launch(id, t) => {
                let t = t + dt;
                if t >= T_LAUNCH {
                    self.action = id as i32;
                    self.to_idle();
                } else {
                    self.mode = Mode::Launch(id, t)
                }
            }
            Mode::Demo(id, t) => self.mode = Mode::Demo(id, t + dt),
            Mode::DemoOut(id, t, after) => {
                let t = t + dt;
                if t >= T_FADE_OUT {
                    self.demo = None;
                    self.scene.reset();
                    self.pending_top = after == After::Top;
                    self.hover = Some(id);
                    self.mode = Mode::Close(id, 0.0);
                } else {
                    self.mode = Mode::DemoOut(id, t, after)
                }
            }
        }
    }

    /// How much of the screen the button's colour covers while a demo fades.
    fn fade(&self) -> f32 {
        match self.mode {
            Mode::Demo(_, t) => 1.0 - ease_in_out(t / T_FADE_IN),
            Mode::DemoOut(_, t, _) => ease_in_out(t / T_FADE_OUT),
            _ => 0.0,
        }
    }

    fn emit(&mut self, id: usize, p: [f32; 3], ry: f32, rx: f32, s: [f32; 3]) {
        let (m, n) = trs(p, ry, rx, s);
        self.out.extend_from_slice(&m);
        self.out.extend_from_slice(&n);
        let h = self.hl[id];
        let c = self.nodes[id].color;
        for v in c {
            self.out.push((v * (1.0 + 0.28 * h) + 0.07 * h).min(1.0));
        }
        self.out.push(id as f32);
    }

    /// The transform of a button that is opening (e = 0 at its slot, e = 1
    /// flipped over and filling the view).
    fn opening(&mut self, id: usize, slot: [f32; 2], s: f32, e: f32) {
        let dist = glerp(D, DF, e);
        let k = (1.0 - e) * dist / D; // keeps the on-screen path a straight line
        let hf = half_h(DF) * 1.07;
        let full = [hf * self.aspect / (mesh::HW - mesh::BV), hf / (mesh::HH - mesh::BV)];
        let sc = [glerp(s, full[0], e), glerp(s, full[1], e), s];
        let lift = (PI * e).sin() * 0.25 * dist / D;
        self.emit(id, [slot[0] * k, slot[1] * k + lift, -dist], PI * e, 0.0, sc);
    }

    fn build(&mut self) -> usize {
        self.out.clear();
        if self.in_demo() {
            return 0;
        }
        let cur = self.current;
        let kids = self.nodes[cur].children.clone();
        let lay = self.layout(cur);
        let s = lay.s;
        match self.mode {
            Mode::Emerge(t) | Mode::Collapse(t, _) => {
                let (stagger, _) = self.emerge_time();
                for (k, &id) in kids.iter().enumerate() {
                    let e = ease_out((t - k as f32 * stagger) / T_FLY);
                    if e <= 0.0 {
                        continue;
                    }
                    let dist = glerp(D * 2.6, D, e);
                    let q = lay.pos[k];
                    let k2 = e * dist / D;
                    let sc = s * (0.35 + 0.65 * e);
                    self.emit(id, [q[0] * k2, q[1] * k2, -dist], (1.0 - e) * PI, (1.0 - e) * -0.6, [sc; 3]);
                }
            }
            _ => {
                let special = match self.mode {
                    Mode::Open(id, _) | Mode::Close(id, _) | Mode::Launch(id, _) => Some(id),
                    _ => None,
                };
                for (k, &id) in kids.iter().enumerate() {
                    let q = lay.pos[k];
                    if Some(id) == special {
                        match self.mode {
                            Mode::Open(_, t) => self.opening(id, q, s, ease_in_out(t / T_OPEN)),
                            Mode::Close(_, t) => self.opening(id, q, s, 1.0 - ease_in_out(t / T_CLOSE)),
                            Mode::Launch(_, t) => {
                                let u = t / T_LAUNCH;
                                let bump = (PI * u).sin();
                                let sc = s * (1.0 + 0.12 * bump);
                                self.emit(id, [q[0], q[1], -D + 1.6 * bump], 2.0 * PI * ease_in_out(u), 0.0, [sc; 3]);
                            }
                            _ => {}
                        }
                    } else {
                        let z = -D + 0.35 * self.hl[id];
                        self.emit(id, [q[0], q[1], z], 0.0, 0.0, [s; 3]);
                    }
                }
            }
        }
        self.out.len() / STRIDE
    }

    fn key(&mut self, k: u32) {
        self.kbd = true;
        if let (Mode::Demo(..), Some(d)) = (self.mode, self.demo.as_mut()) {
            match k {
                5 => self.back(After::Close),
                6 => self.back(After::Top),
                _ => d.key(k),
            }
            return;
        }
        match k {
            0..=3 => {
                if self.mode != Mode::Idle {
                    return;
                }
                let kids = &self.nodes[self.current].children;
                let n = kids.len();
                let lay = self.layout(self.current);
                let (cols, rows) = (lay.cols, lay.rows);
                let i = match self.hover.and_then(|h| kids.iter().position(|&c| c == h)) {
                    None => 0,
                    Some(i) => {
                        let (row, col) = (i / cols, i % cols);
                        match k {
                            0 if col > 0 => i - 1,
                            1 if col + 1 < cols && i + 1 < n => i + 1,
                            2 if row > 0 => i - cols,
                            3 if row + 1 < rows => (i + cols).min(n - 1),
                            _ => i,
                        }
                    }
                };
                self.hover = Some(kids[i]);
                self.ptr_dirty = false;
            }
            4 => {
                if let Some(h) = self.hover {
                    self.select(h)
                }
            }
            5 => self.back(After::Close),
            6 => self.back(After::Top),
            _ => {}
        }
    }

    fn frame(&mut self, dt: f32) -> usize {
        let raw = dt.clamp(0.0, 0.1);
        let dt = raw * self.speed;
        self.step(dt);
        if let Some(d) = self.demo.as_mut() {
            d.update(raw, self.aspect, &mut self.scene, self.tex);
        }
        if self.mode == Mode::Idle && self.ptr_dirty {
            self.ptr_dirty = false;
            self.hover = self.ptr.and_then(|p| self.hit(p));
        }
        let rate = (dt * 12.0).min(1.0);
        for (id, h) in self.hl.iter_mut().enumerate() {
            let target = if self.mode == Mode::Idle && self.hover == Some(id) { 1.0 } else { 0.0 };
            *h += (target - *h) * rate;
        }
        self.build()
    }

    fn put_str(&mut self, s: &str) -> u32 {
        self.sbuf.clear();
        self.sbuf.extend_from_slice(s.as_bytes());
        self.sbuf.len() as u32
    }
}

// ---------------------------------------------------------------- exports

#[no_mangle]
pub extern "C" fn alloc(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// `p` and `n` must come from one earlier `alloc` call.
#[no_mangle]
pub unsafe extern "C" fn dealloc(p: *mut u8, n: usize) {
    drop(Vec::from_raw_parts(p, 0, n.max(1)));
}

/// Parse a menu file held at `p..p+n`. Returns 0 on success; otherwise the
/// line number of the error, with its message ready via `str_ptr`.
///
/// # Safety
/// `p..p+n` must be readable memory, e.g. from `alloc`.
#[no_mangle]
pub unsafe extern "C" fn load_menu(p: *const u8, n: usize) -> i32 {
    let bytes = std::slice::from_raw_parts(p, n);
    let a = app();
    let src = String::from_utf8_lossy(bytes);
    match menu::parse(&src) {
        Ok(m) => {
            a.load(m);
            0
        }
        Err((line, msg)) => {
            a.put_str(&msg);
            line.max(1) as i32
        }
    }
}

#[no_mangle]
pub extern "C" fn error_len() -> u32 {
    app().sbuf.len() as u32
}

#[no_mangle]
pub extern "C" fn str_ptr() -> *const u8 {
    app().sbuf.as_ptr()
}

#[no_mangle]
pub extern "C" fn node_count() -> u32 {
    app().nodes.len() as u32
}

#[no_mangle]
pub extern "C" fn node_label(id: usize) -> u32 {
    let a = app();
    let s = a.nodes.get(id).map(|n| n.label.clone()).unwrap_or_default();
    a.put_str(&s)
}

#[no_mangle]
pub extern "C" fn node_action(id: usize) -> u32 {
    let a = app();
    let s = a.nodes.get(id).map(|n| n.action.clone()).unwrap_or_default();
    a.put_str(&s)
}

#[no_mangle]
pub extern "C" fn node_parent(id: usize) -> i32 {
    match app().nodes.get(id) {
        Some(n) if id != 0 => n.parent as i32,
        _ => -1,
    }
}

#[no_mangle]
pub extern "C" fn node_color(id: usize, ch: usize) -> f32 {
    app().nodes.get(id).map(|n| n.color[ch.min(2)]).unwrap_or(0.0)
}

#[no_mangle]
pub extern "C" fn current_node() -> u32 {
    app().current as u32
}

/// The node whose colour fills the background: the menu being shown.
#[no_mangle]
pub extern "C" fn background(ch: usize) -> f32 {
    let a = app();
    let id = match a.mode {
        Mode::Demo(id, _) | Mode::DemoOut(id, _, _) => id,
        _ => a.current,
    };
    a.nodes[id].color[ch.min(2)]
}

#[no_mangle]
pub extern "C" fn hover_node() -> i32 {
    let a = app();
    match (a.mode, a.hover) {
        (Mode::Idle, Some(h)) => h as i32,
        _ => -1,
    }
}

#[no_mangle]
pub extern "C" fn is_idle() -> u32 {
    (app().mode == Mode::Idle) as u32
}

#[no_mangle]
pub extern "C" fn resize(w: f32, h: f32) {
    let a = app();
    a.aspect = (w / h.max(1.0)).max(0.1);
    a.vp = perspective(FOV, a.aspect, 0.1, 200.0);
}

/// 1.0 is normal speed; the host raises it for prefers-reduced-motion.
#[no_mangle]
pub extern "C" fn set_speed(s: f32) {
    app().speed = s.max(0.05);
}

#[no_mangle]
pub extern "C" fn frame(dt: f32) -> u32 {
    app().frame(dt) as u32
}

#[no_mangle]
pub extern "C" fn instances() -> *const f32 {
    app().out.as_ptr()
}

#[no_mangle]
pub extern "C" fn view_proj() -> *const f32 {
    app().vp.as_ptr()
}

#[no_mangle]
pub extern "C" fn mesh_ptr() -> *const f32 {
    app().mesh.as_ptr()
}

#[no_mangle]
pub extern "C" fn mesh_vertices() -> u32 {
    (app().mesh.len() / mesh::FLOATS_PER_VERTEX) as u32
}

/// Pointer position in normalised device coordinates (-1..1, y up).
#[no_mangle]
pub extern "C" fn pointer_move(x: f32, y: f32) {
    let a = app();
    a.ptr = Some([x, y]);
    a.ptr_dirty = true;
    a.kbd = false;
    let delta = a.last_ptr.map(|l| [x - l[0], y - l[1]]).unwrap_or([0.0; 2]);
    a.last_ptr = Some([x, y]);
    if let (Mode::Demo(..), Some(d)) = (a.mode, a.demo.as_mut()) {
        d.moved([x, y], delta, a.aspect, &a.scene);
    }
}

#[no_mangle]
pub extern "C" fn pointer_up() {
    if let Some(d) = app().demo.as_mut() {
        d.up();
    }
}

#[no_mangle]
pub extern "C" fn pointer_leave() {
    let a = app();
    a.ptr = None;
    if !a.kbd {
        a.ptr_dirty = true;
    }
}

/// Returns 1 if the press landed on a button.
#[no_mangle]
pub extern "C" fn pointer_down(x: f32, y: f32) -> u32 {
    let a = app();
    a.kbd = false;
    a.ptr = Some([x, y]);
    a.last_ptr = Some([x, y]);
    if let Mode::Demo(..) = a.mode {
        if let Some(d) = a.demo.as_mut() {
            d.down([x, y], &a.scene);
        }
        return 1;
    }
    if a.mode != Mode::Idle {
        return 0;
    }
    match a.hit([x, y]) {
        Some(id) => {
            a.hover = Some(id);
            a.select(id);
            1
        }
        None => {
            // Like the original: clicking the background flies back a level.
            a.back(After::Close);
            0
        }
    }
}

/// 0 left, 1 right, 2 up, 3 down, 4 select, 5 back, 6 top.
#[no_mangle]
pub extern "C" fn key(k: u32) {
    app().key(k)
}

#[no_mangle]
pub extern "C" fn go_back() {
    app().back(After::Close)
}

#[no_mangle]
pub extern "C" fn go_top() {
    app().back(After::Top)
}

/// The leaf whose launch animation just finished, once; otherwise -1.
#[no_mangle]
pub extern "C" fn take_action() -> i32 {
    std::mem::replace(&mut app().action, -1)
}

// ---------------------------------------------------------------- demos

/// 1 while a demo is on screen (including its fades).
#[no_mangle]
pub extern "C" fn scene_active() -> u32 {
    app().in_demo() as u32
}

/// The menu node of the demo on screen, or -1.
#[no_mangle]
pub extern "C" fn demo_node() -> i32 {
    match app().mode {
        Mode::Demo(id, _) | Mode::DemoOut(id, _, _) => id as i32,
        _ => -1,
    }
}

/// Index into the demo list of the demo on screen, or -1.
#[no_mangle]
pub extern "C" fn demo_kind() -> i32 {
    let a = app();
    match a.mode {
        Mode::Demo(id, _) | Mode::DemoOut(id, _, _) => a.demo_of(id).map_or(-1, |k| k as i32),
        _ => -1,
    }
}

/// 1 if the demo on screen takes texture maps.
#[no_mangle]
pub extern "C" fn demo_textured() -> u32 {
    let k = demo_kind();
    (k >= 0 && demos::default_texture(k as usize).is_some()) as u32
}

/// Opacity of the button-coloured cover during demo fades.
#[no_mangle]
pub extern "C" fn fade() -> f32 {
    app().fade()
}

/// Whether a "back" would act right now (used to step up several levels).
#[no_mangle]
pub extern "C" fn can_back() -> u32 {
    matches!(app().mode, Mode::Idle | Mode::Demo(..)) as u32
}

#[no_mangle]
pub extern "C" fn scene_mesh_count() -> u32 {
    app().scene.meshes.len() as u32
}

#[no_mangle]
pub extern "C" fn scene_mesh_version(i: usize) -> u32 {
    app().scene.meshes.get(i).map_or(0, |m| m.version)
}

#[no_mangle]
pub extern "C" fn scene_mesh_iversion(i: usize) -> u32 {
    app().scene.meshes.get(i).map_or(0, |m| m.iversion)
}

#[no_mangle]
pub extern "C" fn scene_mesh_vptr(i: usize) -> *const f32 {
    app().scene.meshes[i].v.as_ptr()
}

#[no_mangle]
pub extern "C" fn scene_mesh_vlen(i: usize) -> u32 {
    app().scene.meshes[i].v.len() as u32
}

#[no_mangle]
pub extern "C" fn scene_mesh_iptr(i: usize) -> *const u16 {
    app().scene.meshes[i].i.as_ptr()
}

#[no_mangle]
pub extern "C" fn scene_mesh_ilen(i: usize) -> u32 {
    app().scene.meshes[i].i.len() as u32
}

#[no_mangle]
pub extern "C" fn scene_items() -> *const f32 {
    app().scene.items.as_ptr()
}

#[no_mangle]
pub extern "C" fn scene_item_count() -> u32 {
    (app().scene.items.len() / scene::ITEM) as u32
}

#[no_mangle]
pub extern "C" fn scene_vp() -> *const f32 {
    app().scene.vp.as_ptr()
}

/// 0..2 clear colour, 3..5 eye, 6 fog density, 7..9 light direction.
#[no_mangle]
pub extern "C" fn scene_param(k: usize) -> f32 {
    app().scene.params[k.min(9)]
}

// ---------------------------------------------------------------- textures

#[no_mangle]
pub extern "C" fn tex_count() -> u32 {
    textures::TEXTURES.len() as u32
}

#[no_mangle]
pub extern "C" fn tex_name(id: usize) -> u32 {
    let name = textures::TEXTURES.get(id).map_or("", |t| t.name);
    app().put_str(name)
}

/// 0 surface map, 1 environment map, 2 live chrome (no bitmap).
#[no_mangle]
pub extern "C" fn tex_kind(id: usize) -> u32 {
    if textures::is_live(id) {
        2
    } else {
        textures::is_env(id) as u32
    }
}

#[no_mangle]
pub extern "C" fn probe_count() -> u32 {
    app().scene.probes.len() as u32
}

#[no_mangle]
pub extern "C" fn probe_pos(p: usize, ch: usize) -> f32 {
    app().scene.probes.get(p).map_or(0.0, |v| v[ch.min(2)])
}

/// View-projection for cube face `face` (GL order +X -X +Y -Y +Z -Z) of probe `p`.
#[no_mangle]
pub extern "C" fn probe_vp(p: usize, face: usize) -> *const f32 {
    let a = app();
    if p < a.scene.probes.len() {
        a.scene.probe_face(p, face);
    }
    a.scene.probe_mat.as_ptr()
}

#[no_mangle]
pub extern "C" fn tex_width(id: usize) -> u32 {
    textures::size(id).0 as u32
}

#[no_mangle]
pub extern "C" fn tex_height(id: usize) -> u32 {
    textures::size(id).1 as u32
}

/// Generate texture `id` as RGBA bytes; returns a pointer to them.
#[no_mangle]
pub extern "C" fn tex_build(id: usize) -> *const u8 {
    let a = app();
    a.tex_buf = textures::build(id);
    a.tex_buf.as_ptr()
}

/// Choose the texture for textured demos; -1 for none.
#[no_mangle]
pub extern "C" fn set_texture(id: i32) {
    let a = app();
    a.tex = if id >= 0 && (id as usize) < textures::TEXTURES.len() { id } else { -1 };
}

#[no_mangle]
pub extern "C" fn texture() -> i32 {
    app().tex
}
