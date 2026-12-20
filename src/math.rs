//! Tiny column-major 4x4 matrix helpers (WebGL layout).

pub type M4 = [f32; 16];

pub fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> M4 {
    let f = 1.0 / (fovy * 0.5).tan();
    let nf = 1.0 / (near - far);
    [
        f / aspect, 0.0, 0.0, 0.0, //
        0.0, f, 0.0, 0.0, //
        0.0, 0.0, (far + near) * nf, -1.0, //
        0.0, 0.0, 2.0 * far * near * nf, 0.0,
    ]
}

/// Model matrix for T(p) * Ry(ry) * Rx(rx) * S(s), plus the matching normal
/// matrix (inverse transpose of the linear part, which is R * S^-1).
pub fn trs(p: [f32; 3], ry: f32, rx: f32, s: [f32; 3]) -> (M4, M4) {
    let (sy, cy) = ry.sin_cos();
    let (sx, cx) = rx.sin_cos();
    // R = Ry * Rx, stored as columns.
    let r = [
        [cy, 0.0, -sy],            // column 0
        [sy * sx, cx, cy * sx],    // column 1
        [sy * cx, -sx, cy * cx],   // column 2
    ];
    let mut m = [0.0f32; 16];
    let mut n = [0.0f32; 16];
    for c in 0..3 {
        for row in 0..3 {
            m[c * 4 + row] = r[c][row] * s[c];
            n[c * 4 + row] = r[c][row] / s[c];
        }
    }
    m[12] = p[0];
    m[13] = p[1];
    m[14] = p[2];
    m[15] = 1.0;
    n[15] = 1.0;
    (m, n)
}

/// Geometric interpolation: constant-ratio steps, which reads as a smooth zoom.
pub fn glerp(a: f32, b: f32, t: f32) -> f32 {
    a * (b / a).powf(t)
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
    }
}

pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

// ---------------------------------------------------------------- vectors

pub type V3 = [f32; 3];

pub fn v_add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn v_sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn v_scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn v_dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn v_cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn v_norm(a: V3) -> V3 {
    let l = v_dot(a, a).sqrt().max(1e-9);
    v_scale(a, 1.0 / l)
}
pub fn v_lerp(a: V3, b: V3, t: f32) -> V3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

// ---------------------------------------------------------------- matrices

pub fn mul(a: &M4, b: &M4) -> M4 {
    let mut r = [0.0f32; 16];
    for c in 0..4 {
        for row in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + row] * b[c * 4 + k];
            }
            r[c * 4 + row] = s;
        }
    }
    r
}

pub fn translation(p: V3) -> M4 {
    let mut m = scaling([1.0; 3]);
    m[12] = p[0];
    m[13] = p[1];
    m[14] = p[2];
    m
}

pub fn scaling(s: V3) -> M4 {
    let mut m = [0.0f32; 16];
    m[0] = s[0];
    m[5] = s[1];
    m[10] = s[2];
    m[15] = 1.0;
    m
}

/// Rotation by `a` radians about the unit vector `k`.
pub fn axis_angle(k: V3, a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    let t = 1.0 - c;
    let [x, y, z] = k;
    [
        t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0.0, //
        t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0.0, //
        t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ]
}

/// Re-square a rotation matrix that has drifted after many small products.
pub fn orthonormalize(m: &mut M4) {
    let x = v_norm([m[0], m[1], m[2]]);
    let mut y = [m[4], m[5], m[6]];
    y = v_norm(v_sub(y, v_scale(x, v_dot(x, y))));
    let z = v_cross(x, y);
    m[..3].copy_from_slice(&x);
    m[4..7].copy_from_slice(&y);
    m[8..11].copy_from_slice(&z);
}

pub fn look_at(eye: V3, at: V3, up: V3) -> M4 {
    let f = v_norm(v_sub(at, eye));
    let s = v_norm(v_cross(f, up));
    let u = v_cross(s, f);
    [
        s[0], u[0], -f[0], 0.0, //
        s[1], u[1], -f[1], 0.0, //
        s[2], u[2], -f[2], 0.0, //
        -v_dot(s, eye), -v_dot(u, eye), v_dot(f, eye), 1.0,
    ]
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
