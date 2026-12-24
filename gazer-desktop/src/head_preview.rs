//! Software copy of the Qt in-page head preview.
//!
//! Mesh prep matches `HeadPreviewRenderer` / `StlMesh`. Pose, lighting, eyes,
//! and the drop shadow match `PreviewGeometry`. The live cell uploads one
//! `egui` texture and rewrites it in place.

use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use gazer_core::Pose;

use crate::theme::Rgba;

const PI: f64 = std::f64::consts::PI;
const HEAD_R: f32 = 175.0 / 255.0;
const HEAD_G: f32 = 178.0 / 255.0;
const HEAD_B: f32 = 188.0 / 255.0;
const EYE_Y_NUDGE: f32 = 0.0;
const EYE_Z_RECESS: f32 = 0.28;
const EYE_RADIUS_SCALE: f32 = 1.0;
const EYE_RADIUS_MIN: f32 = 0.15;
const EYE_RADIUS_MAX: f32 = 0.3;
const HEAD_REST_Z_CM: f64 = 55.0;
const HEAD_POS_Z_SCALE: f64 = 0.025;
const IRIS_RADIUS_OF_EYE: f64 = 0.3;
const PUPIL_OF_IRIS: f64 = 0.35;
const LID_CLOSED: f64 = 0.16;
const GAZE_GAIN: f64 = 0.5;
const LOOK_SMOOTH: f64 = 0.42;
const LID_SMOOTH: f64 = 0.55;
const FOCAL: f32 = 3.4;
const PAINT_MIN_MS: u64 = 33;

#[derive(Clone, Copy, Debug, Default)]
struct Vec3 {
    x: f64,
    y: f64,
    z: f64,
}

impl Vec3 {
    fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    fn from_f32(v: [f32; 3]) -> Self {
        Self::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2]))
    }

    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    fn mul(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    fn normalized(self) -> Self {
        let len = self.length();
        if len < 1e-12 {
            Self::default()
        } else {
            self.mul(1.0 / len)
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Tri {
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
}

impl Tri {
    fn centroid(self) -> [f32; 3] {
        [
            (self.a[0] + self.b[0] + self.c[0]) / 3.0,
            (self.a[1] + self.b[1] + self.c[1]) / 3.0,
            (self.a[2] + self.b[2] + self.c[2]) / 3.0,
        ]
    }
}

/// Prepared `head.obj`: centered, scaled into a 2-unit box, Y-flipped, mirrored.
#[derive(Clone, Debug)]
pub struct HeadMesh {
    tris: Vec<Tri>,
    eye_left: [f32; 3],
    eye_right: [f32; 3],
    eye_radius: f32,
}

impl HeadMesh {
    #[cfg(test)]
    fn tri_count(&self) -> usize {
        self.tris.len()
    }

    #[cfg(test)]
    fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        mesh_bounds(&self.tris)
    }
}

/// Live preview state: mesh, gaze smoothing, and one reused texture.
pub struct HeadPreview {
    mesh: Option<HeadMesh>,
    mesh_tried: bool,
    look_x: f64,
    look_y: f64,
    eye_open: f64,
    texture: Option<TextureHandle>,
    last_paint: Option<Instant>,
    last_key: Option<PaintKey>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PaintKey {
    width: u32,
    height: u32,
    bg: u32,
    yaw: i32,
    pitch: i32,
    roll: i32,
    x: i32,
    y: i32,
    z: i32,
    origin_set: bool,
    look_x: i32,
    look_y: i32,
    eye_open: i32,
}

/// Inputs for one preview frame.
#[derive(Clone, Copy, Debug)]
pub struct PreviewFrame {
    pub pose: Pose,
    pub origin: Pose,
    pub origin_set: bool,
    pub gaze: Option<(f64, f64)>,
    pub desktop: (f64, f64),
    pub bg: Rgba,
    pub width: u32,
    pub height: u32,
}

impl HeadPreview {
    pub fn new() -> Self {
        Self {
            mesh: None,
            mesh_tried: false,
            look_x: 0.0,
            look_y: 0.0,
            eye_open: 1.0,
            texture: None,
            last_paint: None,
            last_key: None,
        }
    }

    pub fn mesh_ready(&mut self) -> bool {
        self.ensure_mesh();
        self.mesh.is_some()
    }

    /// Rasterize when the cell is large enough, then return the cached texture.
    pub fn texture(&mut self, ctx: &egui::Context, frame: PreviewFrame) -> Option<egui::TextureId> {
        self.ensure_mesh();
        self.mesh.as_ref()?;
        if frame.width < 8 || frame.height < 8 {
            return None;
        }
        self.step_gaze(frame.gaze, frame.desktop);
        let display = display_pose(frame.pose, frame.origin, frame.origin_set);
        let key = paint_key(frame, display, self.look_x, self.look_y, self.eye_open);
        let due = self
            .last_paint
            .map(|at| at.elapsed() >= Duration::from_millis(PAINT_MIN_MS))
            .unwrap_or(true);
        let dirty = self.last_key != Some(key) || self.texture.is_none();
        if dirty && (due || self.texture.is_none() || size_changed(self.last_key, key)) {
            let image = rasterize(
                self.mesh.as_ref().expect("mesh"),
                display,
                frame.origin_set,
                self.look_x,
                self.look_y,
                self.eye_open,
                frame.bg,
                frame.width,
                frame.height,
            );
            match self.texture.as_mut() {
                Some(handle) => handle.set(image, TextureOptions::LINEAR),
                None => {
                    self.texture =
                        Some(ctx.load_texture("head-preview", image, TextureOptions::LINEAR));
                }
            }
            self.last_paint = Some(Instant::now());
            self.last_key = Some(key);
        }
        self.texture.as_ref().map(TextureHandle::id)
    }

    fn ensure_mesh(&mut self) {
        if self.mesh_tried {
            return;
        }
        self.mesh_tried = true;
        self.mesh = load_head_mesh(&crate::paths::head_model()).ok();
    }

    fn step_gaze(&mut self, gaze: Option<(f64, f64)>, desktop: (f64, f64)) {
        let (target_x, target_y, target_open) = gaze_targets(gaze, desktop);
        self.look_x += (target_x - self.look_x) * LOOK_SMOOTH;
        self.look_y += (target_y - self.look_y) * LOOK_SMOOTH;
        self.eye_open += (target_open - self.eye_open) * LID_SMOOTH;
    }
}

fn size_changed(prev: Option<PaintKey>, next: PaintKey) -> bool {
    prev.map(|key| key.width != next.width || key.height != next.height)
        .unwrap_or(true)
}

fn paint_key(frame: PreviewFrame, pose: Pose, look_x: f64, look_y: f64, eye_open: f64) -> PaintKey {
    PaintKey {
        width: frame.width,
        height: frame.height,
        bg: pack_rgba(frame.bg),
        yaw: quant(axis_or_zero(pose.yaw, pose.yaw_valid)),
        pitch: quant(axis_or_zero(pose.pitch, pose.pitch_valid)),
        roll: quant(axis_or_zero(pose.roll, pose.roll_valid)),
        x: quant(axis_or_zero(pose.x, pose.position_valid)),
        y: quant(axis_or_zero(pose.y, pose.position_valid)),
        z: quant(axis_or_zero(pose.z, pose.position_valid)),
        origin_set: frame.origin_set,
        look_x: quant(look_x),
        look_y: quant(look_y),
        eye_open: quant(eye_open),
    }
}

fn pack_rgba(color: Rgba) -> u32 {
    u32::from(color.r) << 24
        | u32::from(color.g) << 16
        | u32::from(color.b) << 8
        | u32::from(color.a)
}

fn quant(value: f64) -> i32 {
    (value * 1000.0).round() as i32
}

fn axis_or_zero(value: f64, valid: bool) -> f64 {
    if valid {
        value
    } else {
        0.0
    }
}

/// Recenter-relative pose, matching `HeadPoseMapper::displayPose`.
pub fn display_pose(pose: Pose, origin: Pose, origin_set: bool) -> Pose {
    if !origin_set {
        return pose;
    }
    Pose {
        yaw: pose.yaw - origin.yaw,
        pitch: pose.pitch - origin.pitch,
        roll: pose.roll - origin.roll,
        x: pose.x - origin.x,
        y: pose.y - origin.y,
        z: pose.z - origin.z,
        yaw_valid: pose.yaw_valid,
        pitch_valid: pose.pitch_valid,
        roll_valid: pose.roll_valid,
        position_valid: pose.position_valid,
    }
}

/// Mesh Z. Origin-relative poses skip the 55 cm rest subtract.
pub fn head_mesh_tz(z_cm: f64, origin_relative: bool) -> f64 {
    (if origin_relative {
        z_cm
    } else {
        z_cm - HEAD_REST_Z_CM
    }) * HEAD_POS_Z_SCALE
}

/// Translation and Euler angles used by `livePoseMatrix`. Invalid axes are 0.
pub fn live_pose_axes(pose: Pose, origin_relative: bool) -> (f64, f64, f64, f64, f64, f64) {
    let yaw = axis_or_zero(pose.yaw, pose.yaw_valid);
    let pitch = axis_or_zero(pose.pitch, pose.pitch_valid);
    let roll = axis_or_zero(pose.roll, pose.roll_valid);
    let tx = if pose.position_valid {
        pose.x * 0.04
    } else {
        0.0
    };
    let ty = if pose.position_valid {
        pose.y * 0.04
    } else {
        0.0
    };
    let tz = if pose.position_valid {
        head_mesh_tz(pose.z, origin_relative)
    } else {
        0.0
    };
    (yaw, pitch, roll, tx, ty, tz)
}

fn apply_live_pose(v: Vec3, yaw: f64, pitch: f64, roll: f64, tx: f64, ty: f64, tz: f64) -> Vec3 {
    let y = yaw.to_radians();
    let p = (-pitch).to_radians();
    let r = roll.to_radians();
    let (cy, sy) = (y.cos(), y.sin());
    let (cp, sp) = (p.cos(), p.sin());
    let (cr, sr) = (r.cos(), r.sin());
    let a = Vec3::new(v.x, v.y * cp - v.z * sp, v.y * sp + v.z * cp);
    let b = Vec3::new(a.x * cy + a.z * sy, a.y, -a.x * sy + a.z * cy);
    let mut c = Vec3::new(b.x * cr - b.y * sr, b.x * sr + b.y * cr, b.z);
    c.x += -tx;
    c.y += ty;
    c.z += tz;
    c
}

fn rotate_live(n: Vec3, yaw: f64, pitch: f64, roll: f64) -> Vec3 {
    apply_live_pose(n, yaw, pitch, roll, 0.0, 0.0, 0.0)
}

fn inverse_live_rot(v: Vec3, yaw: f64, pitch: f64, roll: f64) -> Vec3 {
    let y = yaw.to_radians();
    let p = (-pitch).to_radians();
    let r = roll.to_radians();
    let (cy, sy) = (y.cos(), y.sin());
    let (cp, sp) = (p.cos(), p.sin());
    let (cr, sr) = (r.cos(), r.sin());
    let b = Vec3::new(v.x * cr + v.y * sr, -v.x * sr + v.y * cr, v.z);
    let a = Vec3::new(b.x * cy - b.z * sy, b.y, b.x * sy + b.z * cy);
    Vec3::new(a.x, a.y * cp + a.z * sp, -a.y * sp + a.z * cp)
}

fn gaze_targets(gaze: Option<(f64, f64)>, desktop: (f64, f64)) -> (f64, f64, f64) {
    let Some((gx, gy)) = gaze else {
        return (0.0, 0.0, 0.12);
    };
    let width = desktop.0.max(1.0);
    let height = desktop.1.max(1.0);
    let nx = (gx - width * 0.5) / (width * 0.5).max(1.0);
    let ny = (gy - height * 0.5) / (height * 0.5).max(1.0);
    (nx.clamp(-1.15, 1.15), (-ny).clamp(-1.15, 1.15), 1.0)
}

/// Load, normalize, flip, symmetrize, and seat the eyes.
pub fn load_head_mesh(path: &Path) -> Result<HeadMesh, String> {
    let text = std::fs::read_to_string(path).map_err(|err| format!("Cannot open OBJ: {err}"))?;
    let mut tris = parse_obj(&text)?;
    normalize_mesh(&mut tris);
    for tri in &mut tris {
        let a = flip_y(tri.a);
        let b = flip_y(tri.b);
        let c = flip_y(tri.c);
        tri.a = a;
        tri.b = c;
        tri.c = b;
    }
    symmetrize_left_from_right(&mut tris);
    let (eye_left, eye_right, eye_radius) = estimate_eye_sockets(&tris);
    Ok(HeadMesh {
        tris,
        eye_left,
        eye_right,
        eye_radius,
    })
}

fn flip_y(v: [f32; 3]) -> [f32; 3] {
    [v[0], -v[1], v[2]]
}

fn parse_obj(text: &str) -> Result<Vec<Tri>, String> {
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut tris = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("v ") {
            let mut parts = rest.split_whitespace();
            let (Some(x), Some(y), Some(z)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let (Ok(x), Ok(y), Ok(z)) = (x.parse(), y.parse(), z.parse()) else {
                continue;
            };
            verts.push([x, y, z]);
            continue;
        }
        let Some(rest) = line.strip_prefix("f ") else {
            continue;
        };
        let mut indices = Vec::new();
        for token in rest.split_whitespace() {
            indices.push(parse_face_index(token, verts.len())?);
        }
        if indices.len() < 3 {
            continue;
        }
        for i in 1..indices.len() - 1 {
            tris.push(Tri {
                a: verts[indices[0]],
                b: verts[indices[i]],
                c: verts[indices[i + 1]],
            });
        }
    }
    if tris.is_empty() {
        return Err(if verts.is_empty() {
            "No vertices in OBJ".to_string()
        } else {
            "No faces in OBJ".to_string()
        });
    }
    Ok(tris)
}

fn parse_face_index(token: &str, vert_count: usize) -> Result<usize, String> {
    let first = token.split('/').next().unwrap_or("");
    if first.is_empty() {
        return Err("Empty face index".to_string());
    }
    let mut idx: i32 = first
        .parse()
        .map_err(|_| format!("Bad face index: {token}"))?;
    if idx < 0 {
        idx = vert_count as i32 + idx + 1;
    }
    if idx < 1 || idx as usize > vert_count {
        return Err(format!("Face index out of range: {token}"));
    }
    Ok((idx - 1) as usize)
}

fn mesh_bounds(tris: &[Tri]) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::MAX; 3];
    let mut max = [f32::MIN; 3];
    for tri in tris {
        for p in [tri.a, tri.b, tri.c] {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
    }
    (min, max)
}

fn normalize_mesh(tris: &mut [Tri]) {
    if tris.is_empty() {
        return;
    }
    let (min, max) = mesh_bounds(tris);
    let center = [
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    ];
    let ext = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
    let max_ext = ext[0].max(ext[1]).max(ext[2]);
    let scale = if max_ext > 1e-6 { 2.0 / max_ext } else { 1.0 };
    for tri in tris {
        tri.a = scale_about(tri.a, center, scale);
        tri.b = scale_about(tri.b, center, scale);
        tri.c = scale_about(tri.c, center, scale);
    }
}

fn scale_about(p: [f32; 3], center: [f32; 3], scale: f32) -> [f32; 3] {
    [
        (p[0] - center[0]) * scale,
        (p[1] - center[1]) * scale,
        (p[2] - center[2]) * scale,
    ]
}

fn clip_keep_positive_x(tris: &mut Vec<Tri>) {
    if tris.is_empty() {
        return;
    }
    const EPS: f32 = 1e-4;
    let snap = |mut v: [f32; 3]| {
        if v[0].abs() < EPS {
            v[0] = 0.0;
        }
        v
    };
    let side_of = |v: [f32; 3]| {
        if v[0] > EPS {
            1
        } else if v[0] < -EPS {
            -1
        } else {
            0
        }
    };
    let intersect = |a: [f32; 3], b: [f32; 3]| {
        let dx = b[0] - a[0];
        if dx.abs() < 1e-12 {
            return snap(a);
        }
        let t = (0.0 - a[0]) / dx;
        snap([
            a[0] + t * (b[0] - a[0]),
            a[1] + t * (b[1] - a[1]),
            a[2] + t * (b[2] - a[2]),
        ])
    };
    let mut out = Vec::with_capacity(tris.len() * 2);
    for src in tris.iter() {
        let v = [snap(src.a), snap(src.b), snap(src.c)];
        let s = [side_of(v[0]), side_of(v[1]), side_of(v[2])];
        let n_pos = s.iter().filter(|side| **side > 0).count();
        let n_neg = s.iter().filter(|side| **side < 0).count();
        if n_neg == 0 {
            emit_clip_tri(&mut out, v[0], v[1], v[2]);
            continue;
        }
        if n_pos == 0 {
            continue;
        }
        let mut poly = [[0.0f32; 3]; 8];
        let mut n_poly = 0usize;
        for i in 0..3 {
            let j = (i + 1) % 3;
            let a_keep = s[i] >= 0;
            let b_keep = s[j] >= 0;
            if a_keep && b_keep {
                poly[n_poly] = v[j];
                n_poly += 1;
            } else if a_keep && !b_keep {
                poly[n_poly] = intersect(v[i], v[j]);
                n_poly += 1;
            } else if !a_keep && b_keep {
                poly[n_poly] = intersect(v[i], v[j]);
                n_poly += 1;
                poly[n_poly] = v[j];
                n_poly += 1;
            }
        }
        if n_poly < 3 {
            continue;
        }
        for i in 1..n_poly - 1 {
            emit_clip_tri(&mut out, poly[0], poly[i], poly[i + 1]);
        }
    }
    *tris = out;
}

fn emit_clip_tri(out: &mut Vec<Tri>, a: [f32; 3], b: [f32; 3], c: [f32; 3]) {
    let n = cross_f32(sub_f32(b, a), sub_f32(c, a));
    if n[0] * n[0] + n[1] * n[1] + n[2] * n[2] < 1e-14 {
        return;
    }
    out.push(Tri { a, b, c });
}

fn sub_f32(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross_f32(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn symmetrize_left_from_right(tris: &mut Vec<Tri>) {
    if tris.is_empty() {
        return;
    }
    clip_keep_positive_x(tris);
    let mut out = Vec::with_capacity(tris.len() * 2);
    for tri in tris.iter() {
        out.push(*tri);
        let cx = (tri.a[0] + tri.b[0] + tri.c[0]) / 3.0;
        if cx > 1e-4 {
            out.push(Tri {
                a: [-tri.a[0], tri.a[1], tri.a[2]],
                b: [-tri.c[0], tri.c[1], tri.c[2]],
                c: [-tri.b[0], tri.b[1], tri.b[2]],
            });
        }
    }
    *tris = out;
}

fn mean_z_in_disk(tris: &[Tri], ex: f32, ey: f32, er: f32) -> f32 {
    let mut sum = 0.0f64;
    let mut n = 0i32;
    let er2 = er * er;
    for tri in tris {
        let c = tri.centroid();
        let dx = c[0] - ex;
        let dy = c[1] - ey;
        if dx * dx + dy * dy <= er2 && c[2] > -0.15 {
            sum += f64::from(c[2]);
            n += 1;
        }
    }
    if n > 8 {
        (sum / f64::from(n)) as f32
    } else {
        999.0
    }
}

fn estimate_eye_sockets(tris: &[Tri]) -> ([f32; 3], [f32; 3], f32) {
    if tris.is_empty() {
        return ([-0.22, 0.26, -0.02], [0.22, 0.26, -0.02], 0.17);
    }
    let mut best_off_l = 0.22f32;
    let mut best_ly = 0.24f32;
    let mut best_lz = 999.0f32;
    let mut best_off_r = 0.22f32;
    let mut best_ry = 0.24f32;
    let mut best_rz = 999.0f32;
    let mut off = 0.12f32;
    while off <= 0.40 {
        let mut y = 0.06f32;
        while y <= 0.40 {
            let zl = mean_z_in_disk(tris, -off, y, 0.09);
            let zr = mean_z_in_disk(tris, off, y, 0.09);
            if zl < best_lz {
                best_lz = zl;
                best_off_l = off;
                best_ly = y;
            }
            if zr < best_rz {
                best_rz = zr;
                best_off_r = off;
                best_ry = y;
            }
            y += 0.02;
        }
        off += 0.02;
    }
    if best_lz >= 50.0 || best_rz >= 50.0 {
        return ([-0.22, 0.26, -0.02], [0.22, 0.26, -0.02], 0.17);
    }
    let half_sep = 0.5 * (best_off_l + best_off_r);
    let y = 0.5 * (best_ly + best_ry) + EYE_Y_NUDGE;
    let z_l = mean_z_in_disk(tris, -half_sep, y, 0.09);
    let z_r = mean_z_in_disk(tris, half_sep, y, 0.09);
    let z = 0.5
        * ((if z_l < 50.0 { z_l } else { best_lz }) + (if z_r < 50.0 { z_r } else { best_rz }))
        - EYE_Z_RECESS;
    let radius = (half_sep * EYE_RADIUS_SCALE).clamp(EYE_RADIUS_MIN, EYE_RADIUS_MAX);
    ([-half_sep, y, z], [half_sep, y, z], radius)
}

struct ShadeTri {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    n: Vec3,
    color: [f32; 3],
    lit: bool,
    alpha: f32,
}

fn emit_tri(
    out: &mut Vec<ShadeTri>,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    color: [f32; 3],
    lit: bool,
    alpha: f32,
) {
    let n = b.sub(a).cross(c.sub(a)).normalized();
    out.push(ShadeTri {
        a,
        b,
        c,
        n,
        color,
        lit,
        alpha,
    });
}

fn append_shadow(out: &mut Vec<ShadeTri>) {
    const SEGS: i32 = 32;
    let center = Vec3::new(0.0, -0.95, 0.0);
    let rx = 0.48;
    let ry = 0.11;
    let mut prev = Vec3::new(rx, -0.95, 0.0);
    for i in 1..=SEGS {
        let a = (2.0 * PI * f64::from(i)) / f64::from(SEGS);
        let rim = Vec3::new(rx * a.cos(), -0.95 - ry * a.sin(), 0.0);
        emit_tri(out, center, prev, rim, [0.0, 0.0, 0.0], false, 75.0 / 255.0);
        prev = rim;
    }
}

#[allow(clippy::too_many_arguments)]
fn append_eyes(
    out: &mut Vec<ShadeTri>,
    mesh: &HeadMesh,
    look_x: f64,
    look_y: f64,
    eye_open: f64,
    yaw: f64,
    pitch: f64,
    roll: f64,
) {
    let open = eye_open.clamp(0.0, 1.0);
    let look_x = look_x.clamp(-1.0, 1.0);
    let look_y = look_y.clamp(-1.0, 1.0);
    let radius = f64::from(mesh.eye_radius);
    let world_look = Vec3::new(look_x * GAZE_GAIN, look_y * GAZE_GAIN, 1.0).normalized();
    let mut look_dir = inverse_live_rot(world_look, yaw, pitch, roll).normalized();
    if look_dir.dot(look_dir) < 1e-8 {
        look_dir = Vec3::new(0.0, 0.0, 1.0);
    }
    append_eye(out, Vec3::from_f32(mesh.eye_left), radius, look_dir, open);
    append_eye(out, Vec3::from_f32(mesh.eye_right), radius, look_dir, open);
}

fn append_eye(out: &mut Vec<ShadeTri>, center: Vec3, radius: f64, look: Vec3, open: f64) {
    const STACKS: i32 = 14;
    const SLICES: i32 = 28;
    const DISC_SEGS: i32 = 32;
    const SCLERA: [f32; 3] = [236.0 / 255.0, 238.0 / 255.0, 242.0 / 255.0];
    const IRIS: [f32; 3] = [40.0 / 255.0, 95.0 / 255.0, 150.0 / 255.0];
    const PUPIL: [f32; 3] = [8.0 / 255.0, 8.0 / 255.0, 12.0 / 255.0];

    let mut r_axis = Vec3::new(0.0, 1.0, 0.0).cross(look);
    if r_axis.dot(r_axis) < 1e-8 {
        r_axis = Vec3::new(1.0, 0.0, 0.0).cross(look);
    }
    r_axis = r_axis.normalized();
    let u_axis = look.cross(r_axis).normalized();
    let iris_rad = radius * IRIS_RADIUS_OF_EYE;
    let d_cut = (radius * radius - iris_rad * iris_rad).max(0.0).sqrt();
    let theta_cut = (d_cut / radius).clamp(-1.0, 1.0).acos();
    let sph = |theta: f64, phi: f64| {
        let st = theta.sin();
        let ct = theta.cos();
        center.add(
            r_axis
                .mul(radius * st * phi.cos())
                .add(u_axis.mul(radius * st * phi.sin()))
                .add(look.mul(radius * ct)),
        )
    };
    let push_sclera = |out: &mut Vec<ShadeTri>, a: Vec3, b: Vec3, c: Vec3| {
        emit_tri(out, a, b, c, SCLERA, true, 1.0);
    };

    if open < LID_CLOSED {
        let north = center.add(look.mul(radius));
        let south = center.sub(look.mul(radius));
        for i in 0..STACKS {
            let t0 = PI * (f64::from(i) / f64::from(STACKS));
            let t1 = PI * (f64::from(i + 1) / f64::from(STACKS));
            for j in 0..SLICES {
                let p0 = (2.0 * PI) * (f64::from(j) / f64::from(SLICES));
                let p1 = (2.0 * PI) * (f64::from(j + 1) / f64::from(SLICES));
                if i == 0 {
                    push_sclera(out, north, sph(t1, p0), sph(t1, p1));
                    continue;
                }
                if i + 1 == STACKS {
                    push_sclera(out, south, sph(t0, p1), sph(t0, p0));
                    continue;
                }
                push_sclera(out, sph(t0, p0), sph(t1, p0), sph(t1, p1));
                push_sclera(out, sph(t0, p0), sph(t1, p1), sph(t0, p1));
            }
        }
        return;
    }

    const RIM_BACK: f64 = 0.012;
    let theta_start = (PI - 1e-3).min(theta_cut + RIM_BACK);
    let south = center.sub(look.mul(radius));
    for i in 0..STACKS {
        let t0 = theta_start + (PI - theta_start) * (f64::from(i) / f64::from(STACKS));
        let t1 = theta_start + (PI - theta_start) * (f64::from(i + 1) / f64::from(STACKS));
        for j in 0..SLICES {
            let p0 = (2.0 * PI) * (f64::from(j) / f64::from(SLICES));
            let p1 = (2.0 * PI) * (f64::from(j + 1) / f64::from(SLICES));
            if i + 1 == STACKS {
                push_sclera(out, south, sph(t0, p1), sph(t0, p0));
                continue;
            }
            push_sclera(out, sph(t0, p0), sph(t1, p0), sph(t1, p1));
            push_sclera(out, sph(t0, p0), sph(t1, p1), sph(t0, p1));
        }
    }

    let plane_o = center.add(look.mul(d_cut));
    let pupil_rad = iris_rad * PUPIL_OF_IRIS;
    let disc_point = |rad: f64, angle: f64| {
        plane_o
            .add(r_axis.mul(rad * angle.cos()))
            .add(u_axis.mul(rad * open * angle.sin()))
    };
    let mut prev = disc_point(pupil_rad, 0.0);
    for s in 1..=DISC_SEGS {
        let a = (2.0 * PI * f64::from(s)) / f64::from(DISC_SEGS);
        let rim = disc_point(pupil_rad, a);
        emit_tri(out, plane_o, prev, rim, PUPIL, true, 1.0);
        emit_tri(out, plane_o, rim, prev, PUPIL, true, 1.0);
        prev = rim;
    }
    for s in 0..DISC_SEGS {
        let a0 = (2.0 * PI * f64::from(s)) / f64::from(DISC_SEGS);
        let a1 = (2.0 * PI * f64::from(s + 1)) / f64::from(DISC_SEGS);
        let o0 = disc_point(iris_rad, a0);
        let o1 = disc_point(iris_rad, a1);
        let i0 = disc_point(pupil_rad, a0);
        let i1 = disc_point(pupil_rad, a1);
        emit_tri(out, i0, o0, o1, IRIS, true, 1.0);
        emit_tri(out, i0, o1, i1, IRIS, true, 1.0);
        emit_tri(out, i0, o1, o0, IRIS, true, 1.0);
        emit_tri(out, i0, i1, o1, IRIS, true, 1.0);
    }
}

/// Rasterize one preview frame into an opaque `ColorImage`.
#[allow(clippy::too_many_arguments)]
pub fn rasterize(
    mesh: &HeadMesh,
    pose: Pose,
    origin_relative: bool,
    look_x: f64,
    look_y: f64,
    eye_open: f64,
    bg: Rgba,
    width: u32,
    height: u32,
) -> ColorImage {
    let w = width.max(8) as usize;
    let h = height.max(8) as usize;
    let bg_px = Color32::from_rgb(bg.r, bg.g, bg.b);
    let mut pixels = vec![bg_px; w * h];
    let mut depth = vec![f32::INFINITY; w * h];

    let (yaw, pitch, roll, tx, ty, tz) = live_pose_axes(pose, origin_relative);
    let scale = (w.min(h) as f32) * 0.30;
    let origin_x = w as f32 * 0.5;
    let origin_y = h as f32 * 0.5 + h as f32 * 0.04;
    let light = Vec3::new(-0.35, 0.5, 0.85).normalized();
    let fill = Vec3::new(0.55, 0.15, 0.25).normalized();

    let mut shadow = Vec::new();
    append_shadow(&mut shadow);
    for tri in &shadow {
        draw_tri(
            &mut pixels,
            &mut depth,
            w,
            h,
            tri,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            origin_x,
            origin_y,
            scale,
            light,
            fill,
            false,
        );
    }

    let mut head = Vec::with_capacity(mesh.tris.len());
    for tri in &mesh.tris {
        emit_tri(
            &mut head,
            Vec3::from_f32(tri.a),
            Vec3::from_f32(tri.b),
            Vec3::from_f32(tri.c),
            [HEAD_R, HEAD_G, HEAD_B],
            true,
            1.0,
        );
    }
    append_eyes(&mut head, mesh, look_x, look_y, eye_open, yaw, pitch, roll);
    for tri in &head {
        draw_tri(
            &mut pixels,
            &mut depth,
            w,
            h,
            tri,
            yaw,
            pitch,
            roll,
            tx,
            ty,
            tz,
            origin_x,
            origin_y,
            scale,
            light,
            fill,
            true,
        );
    }

    ColorImage::new([w, h], pixels)
}

#[allow(clippy::too_many_arguments)]
fn draw_tri(
    pixels: &mut [Color32],
    depth: &mut [f32],
    w: usize,
    h: usize,
    tri: &ShadeTri,
    yaw: f64,
    pitch: f64,
    roll: f64,
    tx: f64,
    ty: f64,
    tz: f64,
    origin_x: f32,
    origin_y: f32,
    scale: f32,
    light: Vec3,
    fill: Vec3,
    depth_test: bool,
) {
    let a = apply_live_pose(tri.a, yaw, pitch, roll, tx, ty, tz);
    let b = apply_live_pose(tri.b, yaw, pitch, roll, tx, ty, tz);
    let c = apply_live_pose(tri.c, yaw, pitch, roll, tx, ty, tz);
    let n = rotate_live(tri.n, yaw, pitch, roll).normalized();
    if tri.lit && n.z < -0.02 {
        return;
    }
    let pa = project(a, origin_x, origin_y, scale);
    let pb = project(b, origin_x, origin_y, scale);
    let pc = project(c, origin_x, origin_y, scale);
    let color = if tri.lit {
        shade(tri.color, n, light, fill)
    } else {
        tri.color
    };
    let area = edge(pa.0, pa.1, pb.0, pb.1, pc.0, pc.1);
    if area.abs() < 1e-6 {
        return;
    }
    let min_x = pa.0.min(pb.0).min(pc.0).floor().max(0.0) as i32;
    let max_x = pa.0.max(pb.0).max(pc.0).ceil().min(w as f32 - 1.0) as i32;
    let min_y = pa.1.min(pb.1).min(pc.1).floor().max(0.0) as i32;
    let max_y = pa.1.max(pb.1).max(pc.1).ceil().min(h as f32 - 1.0) as i32;
    if min_x > max_x || min_y > max_y {
        return;
    }
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let w0 = edge(pb.0, pb.1, pc.0, pc.1, px, py);
            let w1 = edge(pc.0, pc.1, pa.0, pa.1, px, py);
            let w2 = edge(pa.0, pa.1, pb.0, pb.1, px, py);
            let inside = if area > 0.0 {
                w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0
            } else {
                w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0
            };
            if !inside {
                continue;
            }
            let bw0 = w0 / area;
            let bw1 = w1 / area;
            let bw2 = w2 / area;
            let z = pa.2 * bw0 + pb.2 * bw1 + pc.2 * bw2;
            let idx = y as usize * w + x as usize;
            if depth_test && z >= depth[idx] {
                continue;
            }
            if depth_test {
                depth[idx] = z;
            }
            pixels[idx] = blend(pixels[idx], color, tri.alpha);
        }
    }
}

fn project(v: Vec3, origin_x: f32, origin_y: f32, scale: f32) -> (f32, f32, f32) {
    let d = (FOCAL - v.z as f32) / FOCAL;
    let d = d.max(0.4);
    let sx = origin_x + v.x as f32 * scale / d;
    let sy = origin_y - v.y as f32 * scale / d;
    let z = (0.35 - v.z as f32 * 0.25).clamp(-0.95, 0.95);
    (sx, sy, z)
}

fn shade(base: [f32; 3], n: Vec3, light: Vec3, fill: Vec3) -> [f32; 3] {
    let key = n.dot(light).max(0.0) as f32;
    let fill_amt = n.dot(fill).max(0.0) as f32 * 0.32;
    let ndl = 0.20 + 0.68 * key + fill_amt;
    [
        (base[0] * ndl + 18.0 / 255.0 * key).clamp(0.0, 1.0),
        (base[1] * ndl + 18.0 / 255.0 * key).clamp(0.0, 1.0),
        (base[2] * ndl + 22.0 / 255.0 * key).clamp(0.0, 1.0),
    ]
}

fn blend(dst: Color32, src: [f32; 3], alpha: f32) -> Color32 {
    if alpha >= 0.999 {
        return Color32::from_rgb(to_u8(src[0]), to_u8(src[1]), to_u8(src[2]));
    }
    let ia = 1.0 - alpha;
    Color32::from_rgb(
        to_u8(src[0] * alpha + f32::from(dst.r()) / 255.0 * ia),
        to_u8(src[1] * alpha + f32::from(dst.g()) / 255.0 * ia),
        to_u8(src[2] * alpha + f32::from(dst.b()) / 255.0 * ia),
    )
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn edge(ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    (cx - ax) * (by - ay) - (cy - ay) * (bx - ax)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Rgba;

    fn shipped_mesh() -> HeadMesh {
        load_head_mesh(&crate::paths::head_model()).expect("resources/models/head.obj")
    }

    #[test]
    fn loads_and_prepares_head_obj() {
        let mesh = shipped_mesh();
        assert!(mesh.tri_count() > 1000, "tris {}", mesh.tri_count());
        let (min, max) = mesh.bounds();
        let longest = (max[0] - min[0]).max(max[1] - min[1]).max(max[2] - min[2]);
        assert!(
            (longest - 2.0).abs() < 0.08,
            "normalized longest edge {longest}"
        );
        let left = mesh.eye_left;
        let right = mesh.eye_right;
        assert!(left[0] < 0.0 && right[0] > 0.0);
        assert!((left[0] + right[0]).abs() < 1e-4);
        assert!((left[1] - right[1]).abs() < 1e-4);
        assert!(mesh.eye_radius >= EYE_RADIUS_MIN && mesh.eye_radius <= EYE_RADIUS_MAX);
        assert!(left[2] < 0.4 && left[2] > -0.8);
    }

    #[test]
    fn origin_relative_pose_returns_to_center() {
        let origin = Pose {
            yaw: 12.0,
            pitch: -4.0,
            roll: 3.0,
            x: 1.5,
            y: -2.0,
            z: 58.0,
            yaw_valid: true,
            pitch_valid: true,
            roll_valid: true,
            position_valid: true,
        };
        let relative = display_pose(origin, origin, true);
        assert!(relative.yaw.abs() < 1e-12);
        assert!(relative.pitch.abs() < 1e-12);
        assert!(relative.roll.abs() < 1e-12);
        assert!(relative.x.abs() < 1e-12);
        assert!(relative.y.abs() < 1e-12);
        assert!(relative.z.abs() < 1e-12);
        let (yaw, pitch, roll, tx, ty, tz) = live_pose_axes(relative, true);
        assert_eq!(
            (yaw, pitch, roll, tx, ty, tz),
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        );

        let invalid = Pose {
            yaw: 20.0,
            pitch: 9.0,
            roll: 5.0,
            x: 3.0,
            y: 1.0,
            z: 40.0,
            ..Pose::default()
        };
        assert_eq!(
            live_pose_axes(invalid, false),
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        );
        assert!((head_mesh_tz(55.0, false)).abs() < 1e-12);
        assert!((head_mesh_tz(4.0, true) - 0.1).abs() < 1e-12);
        let turned = apply_live_pose(Vec3::new(0.2, 0.0, 0.0), 90.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        assert!(turned.z.abs() > 0.15);
    }

    #[test]
    fn renders_shaded_head_with_background_and_shadow() {
        let mesh = shipped_mesh();
        let bg = Rgba::rgb(10, 10, 11);
        let image = rasterize(
            &mesh,
            Pose {
                yaw_valid: true,
                pitch_valid: true,
                roll_valid: true,
                position_valid: true,
                z: 55.0,
                ..Pose::default()
            },
            false,
            0.0,
            0.0,
            1.0,
            bg,
            160,
            160,
        );
        assert_eq!(image.resolution(), [160, 160]);
        let pixels = image.pixels();
        let corner = pixels[0];
        assert_eq!([corner.r(), corner.g(), corner.b()], [bg.r, bg.g, bg.b]);
        let mut head = 0usize;
        let mut shadow = 0usize;
        let mut other = 0usize;
        for (i, px) in pixels.iter().enumerate() {
            let rgb = [px.r(), px.g(), px.b()];
            if rgb == [bg.r, bg.g, bg.b] {
                continue;
            }
            other += 1;
            let y = i / 160;
            if rgb[0] < 40 && rgb[1] < 40 && rgb[2] < 40 && y > 100 {
                shadow += 1;
            } else if rgb[0] > 40 {
                head += 1;
            }
        }
        assert!(other > 800, "preview should not be empty, painted {other}");
        assert!(head > 400, "shaded head pixels {head}");
        assert!(shadow > 20, "shadow pixels {shadow}");
    }
}
