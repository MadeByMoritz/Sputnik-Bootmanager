// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The splash picture: background and text are drawn once per screen; each
//! frame only the area around the star is rendered again. The star is a
//! faceted, bevelled 3D five-pointed star (software rasterized with 2x2
//! supersampling and a depth buffer), outlined like Orbit's Painter::star
//! (white rim, wine contour). Sputnik is the glossy sphere from the logo,
//! flying along the tilted orbit, in front of the star or behind it.

use crate::display::Rect;
use crate::font::{self, Font};

#[allow(dead_code)]
pub mod colors {
    include!(concat!(env!("OUT_DIR"), "/colors.rs"));
}

pub type Rgb = [f32; 3];

pub fn rgb(c: u32) -> Rgb {
    [
        ((c >> 16) & 255) as f32 / 255.0,
        ((c >> 8) & 255) as f32 / 255.0,
        (c & 255) as f32 / 255.0,
    ]
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn ramp(stops: &[(f32, Rgb)], t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        if t <= t1 {
            return mix(c0, c1, if t1 > t0 { (t - t0) / (t1 - t0) } else { 0.0 });
        }
    }
    stops[stops.len() - 1].1
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Default,
    Contrast,
}

/// Colours of one style.
struct Look {
    bg_top: Rgb,
    bg_mid: Rgb,
    bg_bottom: Rgb,
    glow: Rgb,
    glow_strength: f32,
    lit: [(f32, Rgb); 5],
    side_scale: f32,
    rim: Rgb,
    contour: Rgb,
    ring: Rgb,
    ring_alpha: (f32, f32),
    sphere: [(f32, Rgb); 3],
    sphere_contour: Rgb,
    title: Rgb,
    hint: Rgb,
}

fn look(style: Style) -> Look {
    use colors::*;
    match style {
        Style::Default => Look {
            bg_top: rgb(INK),
            bg_mid: mix(rgb(INK), rgb(FIELD), 0.85),
            bg_bottom: rgb(GRAPHITE_MID),
            glow: rgb(GRAPHITE_FACE),
            glow_strength: 0.55,
            lit: [
                (0.0, rgb(WINE)),
                (0.36, rgb(PINK_DARK)),
                (0.72, rgb(PINK)),
                (0.93, rgb(PINK_HOT)),
                (1.0, rgb(PINK_LIGHT)),
            ],
            side_scale: 0.72,
            rim: rgb(WHITE),
            contour: rgb(WINE),
            ring: rgb(GLASS_MID),
            ring_alpha: (0.42, 0.57),
            sphere: [
                (0.0, rgb(PINK_LIGHT)),
                (0.45, rgb(PINK)),
                (1.0, rgb(PINK_DARK)),
            ],
            sphere_contour: rgb(WINE),
            title: rgb(WHITE),
            hint: rgb(TEXT_DIM),
        },
        Style::Contrast => Look {
            bg_top: [0.0; 3],
            bg_mid: [0.0; 3],
            bg_bottom: [0.0; 3],
            glow: [0.0; 3],
            glow_strength: 0.0,
            lit: [
                (0.0, [0.55; 3]),
                (0.33, [0.7; 3]),
                (0.62, [0.85; 3]),
                (0.84, [0.95; 3]),
                (1.0, [1.0; 3]),
            ],
            side_scale: 0.6,
            rim: [0.0; 3],
            contour: [1.0; 3],
            ring: [1.0; 3],
            ring_alpha: (0.75, 0.9),
            sphere: [(0.0, [1.0; 3]), (0.5, [1.0; 3]), (1.0, [0.85; 3])],
            sphere_contour: [0.0; 3],
            title: [1.0; 3],
            hint: [1.0; 3],
        },
    }
}

/// Texts of the splash, already translated.
pub struct Texts {
    pub title: String,
    pub status: Option<String>,
    pub hint: Option<String>,
}

pub struct Fonts {
    pub title: Font,
    pub status: Font,
    pub hint: Font,
}

static PULSE: &[u8] = include_bytes!("../../fonts/MoritzPulse-Bold.ttf");
static BEAT: &[u8] = include_bytes!("../../fonts/MoritzBeat-Regular.ttf");
static CODE: &[u8] = include_bytes!("../../fonts/MoritzCode-Regular.ttf");

impl Fonts {
    pub fn embedded() -> Fonts {
        Fonts {
            title: Font::parse(PULSE).expect("embedded Moritz Pulse"),
            status: Font::parse(BEAT).expect("embedded Moritz Beat"),
            hint: Font::parse(CODE).expect("embedded Moritz Code"),
        }
    }
}

/// Timing of the animation, in seconds per turn.
pub const STAR_PERIOD: f64 = 12.0;
pub const ORBIT_PERIOD: f64 = 7.0;

pub struct Scene {
    pub width: usize,
    look: Look,
    background: Vec<u32>,
    pub frame: Vec<u32>,
    pub anim: Rect,
    region: Vec<Rgb>,
    star: Star,
    cx: f32,
    cy: f32,
    r: f32,
}

impl Scene {
    pub fn new(width: usize, height: usize, style: Style, texts: &Texts, fonts: &Fonts) -> Scene {
        let look = look(style);
        let s = (width as f32 / 1920.0).min(height as f32 / 1080.0).max(0.3);
        let r = (100.0 * s).max(36.0);
        let cx = width as f32 / 2.0;
        let cy = height as f32 / 2.0 - 56.0 * s;
        let mut background = vec![0u32; width * height];
        let mut bg = vec![[0f32; 3]; width * height];
        paint_background(&mut bg, width, height, &look, cx, cy, s);

        // Title under the star, status under the title, hint at the bottom.
        let title_top = cy + 1.32 * r + 30.0 * s;
        let title = font::render(&fonts.title, &texts.title, 50.0 * s, 0.01);
        let title_y = title_top as isize;
        blit_text(
            &mut bg,
            width,
            height,
            &title,
            Place {
                cx,
                top: title_y,
                color: look.title,
                opacity: 1.0,
            },
        );
        let mut next = title_y + title.height as isize + (6.0 * s) as isize;
        if let Some(st) = &texts.status {
            let m = font::render(&fonts.status, st, 24.0 * s, 0.0);
            blit_text(
                &mut bg,
                width,
                height,
                &m,
                Place {
                    cx,
                    top: next,
                    color: look.title,
                    opacity: 0.92,
                },
            );
            next += m.height as isize;
        }
        let _ = next;
        if let Some(h) = &texts.hint {
            let m = font::render(&fonts.hint, h, 17.0 * s, 0.02);
            let y = height as isize - (60.0 * s) as isize - m.height as isize / 2;
            blit_text(
                &mut bg,
                width,
                height,
                &m,
                Place {
                    cx,
                    top: y,
                    color: look.hint,
                    opacity: 1.0,
                },
            );
        }
        for (i, c) in bg.iter().enumerate() {
            background[i] = pack(*c, i % width, i / width);
        }

        // Area that changes per frame: star with contour, orbit, Sputnik.
        let o = Orbit::new(cx, cy, r);
        let half_w = (o.a + o.sphere_r * 1.3 + o.ring_w + 4.0).max(1.25 * r);
        let top = cy - 1.25 * r - 4.0;
        let bottom = (cy + 1.25 * r + 4.0).max(o.cy + o.half_h() + o.sphere_r * 1.3 + 4.0);
        let anim = Rect {
            x0: (cx - half_w).floor().max(0.0) as usize,
            y0: top.floor().max(0.0) as usize,
            x1: ((cx + half_w).ceil() as usize).min(width),
            y1: (bottom.ceil() as usize).min(height),
        };
        let region = vec![[0f32; 3]; (anim.x1 - anim.x0) * (anim.y1 - anim.y0)];
        let star = Star::new(r);
        let frame = background.clone();
        Scene {
            width,
            look,
            background,
            frame,
            anim,
            region,
            star,
            cx,
            cy,
            r,
        }
    }

    /// Render the animated area at time `t` (seconds) into `frame`.
    pub fn render(&mut self, t: f64) -> Rect {
        let a = self.anim;
        let rw = a.x1 - a.x0;
        // Start from the background (unpacked again, exact for 8-bit values).
        for y in a.y0..a.y1 {
            for x in a.x0..a.x1 {
                let p = self.background[y * self.width + x];
                self.region[(y - a.y0) * rw + (x - a.x0)] = rgb(p);
            }
        }
        let orbit = Orbit::new(self.cx, self.cy, self.r);
        let psi = (t / ORBIT_PERIOD * std::f64::consts::TAU) as f32 + 0.9;
        let phi = (t / STAR_PERIOD * std::f64::consts::TAU) as f32;
        let ox = a.x0 as f32;
        let oy = a.y0 as f32;
        // Back half of the orbit, Sputnik behind the star.
        orbit.ring(&mut self.region, rw, ox, oy, &self.look, false);
        if psi.sin() < 0.0 {
            orbit.sputnik(&mut self.region, rw, ox, oy, &self.look, psi);
        }
        self.star.render(phi, &self.look);
        self.star.composite(
            &mut self.region,
            rw,
            a.y1 - a.y0,
            self.cx - ox,
            self.cy - oy,
        );
        orbit.ring(&mut self.region, rw, ox, oy, &self.look, true);
        if psi.sin() >= 0.0 {
            orbit.sputnik(&mut self.region, rw, ox, oy, &self.look, psi);
        }
        for y in a.y0..a.y1 {
            for x in a.x0..a.x1 {
                self.frame[y * self.width + x] =
                    pack(self.region[(y - a.y0) * rw + (x - a.x0)], x, y);
            }
        }
        a
    }
}

const BAYER: [f32; 16] = [
    0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0,
];

/// Float RGB to 0x00RRGGBB with ordered dithering (no banding in the
/// dark gradients).
fn pack(c: Rgb, x: usize, y: usize) -> u32 {
    let d = (BAYER[(y & 3) * 4 + (x & 3)] + 0.5) / 16.0;
    let q = |v: f32| ((v.clamp(0.0, 1.0) * 255.0 + d).floor() as u32).min(255);
    (q(c[0]) << 16) | (q(c[1]) << 8) | q(c[2])
}

fn paint_background(bg: &mut [Rgb], w: usize, h: usize, look: &Look, cx: f32, cy: f32, s: f32) {
    let stops = [
        (0.0, look.bg_top),
        (0.55, look.bg_mid),
        (1.0, look.bg_bottom),
    ];
    let (rx, ry) = (620.0 * s, 360.0 * s);
    for y in 0..h {
        let base = ramp(&stops, (y as f32 + 0.5) / h as f32);
        let dy = (y as f32 + 0.5 - cy) / ry;
        for x in 0..w {
            let mut c = base;
            if look.glow_strength > 0.0 {
                let dx = (x as f32 + 0.5 - cx) / rx;
                let d2 = dx * dx + dy * dy;
                if d2 < 1.0 {
                    c = mix(c, look.glow, (1.0 - d2) * (1.0 - d2) * look.glow_strength);
                }
            }
            bg[y * w + x] = c;
        }
    }
}

/// Text centred on `cx`, its mask top at `top`.
struct Place {
    cx: f32,
    top: isize,
    color: Rgb,
    opacity: f32,
}

fn blit_text(bg: &mut [Rgb], w: usize, h: usize, m: &font::Mask, at: Place) {
    let Place {
        cx,
        top,
        color,
        opacity,
    } = at;
    // Centre on the inked width, not the padded mask.
    let (mut lo, mut hi) = (m.width, 0);
    for y in 0..m.height {
        for x in 0..m.width {
            if m.alpha[y * m.width + x] > 0.0 {
                lo = lo.min(x);
                hi = hi.max(x + 1);
            }
        }
    }
    if hi <= lo {
        return;
    }
    let left = (cx - (lo + hi) as f32 / 2.0).round() as isize;
    for y in 0..m.height {
        let ty = top + y as isize;
        if ty < 0 || ty >= h as isize {
            continue;
        }
        for x in 0..m.width {
            let a = m.alpha[y * m.width + x] * opacity;
            let tx = left + x as isize;
            if a <= 0.0 || tx < 0 || tx >= w as isize {
                continue;
            }
            let p = &mut bg[ty as usize * w + tx as usize];
            *p = mix(*p, color, a);
        }
    }
}

// --- Orbit and Sputnik ----------------------------------------------------

struct Orbit {
    cx: f32,
    cy: f32,
    a: f32,
    b: f32,
    cos: f32,
    sin: f32,
    ring_w: f32,
    sphere_r: f32,
    r: f32,
}

impl Orbit {
    fn new(cx: f32, cy: f32, r: f32) -> Orbit {
        // Same proportions as the logo: a = 1.84 R, b = 0.4 R, -13 degrees,
        // centre 0.16 R below the star.
        let ang = (-13f32).to_radians();
        Orbit {
            cx,
            cy: cy + 0.16 * r,
            a: 1.84 * r,
            b: 0.40 * r,
            cos: ang.cos(),
            sin: ang.sin(),
            ring_w: (0.04 * r).max(1.2),
            sphere_r: (0.125 * r).max(3.0),
            r,
        }
    }

    fn half_h(&self) -> f32 {
        ((self.a * self.sin).powi(2) + (self.b * self.cos).powi(2)).sqrt()
    }

    /// Local orbit coordinates (u along the major axis, v along the minor).
    fn local(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.cx, y - self.cy);
        (
            dx * self.cos + dy * self.sin,
            -dx * self.sin + dy * self.cos,
        )
    }

    fn ring(&self, region: &mut [Rgb], rw: usize, ox: f32, oy: f32, look: &Look, front: bool) {
        let rh = region.len() / rw;
        let alpha = if front {
            look.ring_alpha.1
        } else {
            look.ring_alpha.0
        };
        let hw = self.a + self.ring_w + 2.0;
        let hh = self.half_h() + self.ring_w + 2.0;
        let x0 = ((self.cx - hw - ox).floor().max(0.0)) as usize;
        let x1 = ((self.cx + hw - ox).ceil().max(0.0) as usize).min(rw);
        let y0 = ((self.cy - hh - oy).floor().max(0.0)) as usize;
        let y1 = ((self.cy + hh - oy).ceil().max(0.0) as usize).min(rh);
        for y in y0..y1 {
            for x in x0..x1 {
                let (u, v) = self.local(x as f32 + ox + 0.5, y as f32 + oy + 0.5);
                if (v >= 0.0) != front {
                    continue;
                }
                // Distance to the ellipse, first order: f / |grad f|.
                let f = (u / self.a).powi(2) + (v / self.b).powi(2) - 1.0;
                let g = ((2.0 * u / (self.a * self.a)).powi(2)
                    + (2.0 * v / (self.b * self.b)).powi(2))
                .sqrt();
                if g <= 0.0 {
                    continue;
                }
                let d = (f / g).abs();
                let cov = (self.ring_w * 0.5 + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let p = &mut region[y * rw + x];
                    *p = mix(*p, look.ring, cov * alpha);
                }
            }
        }
    }

    fn sputnik(&self, region: &mut [Rgb], rw: usize, ox: f32, oy: f32, look: &Look, psi: f32) {
        let rh = region.len() / rw;
        let (u, v) = (self.a * psi.cos(), self.b * psi.sin());
        let sx = self.cx + u * self.cos - v * self.sin;
        let sy = self.cy + u * self.sin + v * self.cos;
        // Slightly larger in front, smaller behind.
        let sr = self.sphere_r * (1.0 + 0.16 * psi.sin());
        let cw = (0.028 * self.r).max(1.0);
        let outer = sr + cw;
        let x0 = ((sx - outer - 2.0 - ox).floor().max(0.0)) as usize;
        let x1 = ((sx + outer + 2.0 - ox).ceil().max(0.0) as usize).min(rw);
        let y0 = ((sy - outer - 2.0 - oy).floor().max(0.0)) as usize;
        let y1 = ((sy + outer + 2.0 - oy).ceil().max(0.0) as usize).min(rh);
        let (hx, hy, hr) = (sx - sr * 0.3, sy - sr * 0.35, sr * 0.38);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + ox + 0.5, y as f32 + oy + 0.5);
                let d = ((px - sx).powi(2) + (py - sy).powi(2)).sqrt();
                let c_out = (outer + 0.5 - d).clamp(0.0, 1.0);
                if c_out <= 0.0 {
                    continue;
                }
                let p = &mut region[y * rw + x];
                *p = mix(*p, look.sphere_contour, c_out);
                let c_in = (sr + 0.5 - d).clamp(0.0, 1.0);
                if c_in > 0.0 {
                    let body = ramp(&look.sphere, (py - (sy - sr)) / (2.0 * sr));
                    *p = mix(*p, body, c_in);
                    let dh = ((px - hx).powi(2) + (py - hy).powi(2)).sqrt();
                    let c_h = (hr + 0.5 - dh).clamp(0.0, 1.0) * c_in;
                    if c_h > 0.0 {
                        *p = mix(*p, [1.0; 3], c_h * 0.75);
                    }
                }
            }
        }
    }
}

// --- The 3D star --------------------------------------------------------

const SS: usize = 2;
const INNER: f32 = 0.41; // Painter::star inner radius ratio
const RIM_Z: f32 = 0.11; // half thickness at the edge
const TIP_Z: f32 = 0.34; // height of the centre facets' apex
const CAMERA: f32 = 6.0; // distance, in star radii
const TILT: f32 = 0.16; // radians, seen slightly from above
const VERTS: usize = 22;

#[derive(Clone, Copy)]
struct Face {
    v: [usize; 3],
    normal: [f32; 3],
    side: bool,
}

struct Star {
    r: f32,
    size: usize,
    verts: Vec<[f32; 3]>,
    faces: Vec<Face>,
    depth: Vec<f32>,
    color: Vec<Rgb>,
    hit: Vec<bool>,
    premul: Vec<Rgb>,
    alpha: Vec<f32>,
    dist: Vec<f32>,
    contour: Rgb,
    rim: Rgb,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt().max(1e-9);
    [a[0] / l, a[1] / l, a[2] / l]
}

impl Star {
    fn new(r: f32) -> Star {
        // Vertices: 0 front apex, 1 back apex, 2..12 front rim, 12..22 back rim.
        let mut verts = vec![[0.0, 0.0, TIP_Z], [0.0, 0.0, -TIP_Z]];
        let rim: Vec<[f32; 2]> = (0..10)
            .map(|k| {
                let ang = std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
                let rad = if k % 2 == 0 { 1.0 } else { INNER };
                [rad * ang.cos(), rad * ang.sin()]
            })
            .collect();
        for p in &rim {
            verts.push([p[0], p[1], RIM_Z]);
        }
        for p in &rim {
            verts.push([p[0], p[1], -RIM_Z]);
        }
        let mut faces = Vec::new();
        let mut add = |v: [usize; 3], side: bool, outward: [f32; 3], verts: &Vec<[f32; 3]>| {
            let n = norm(cross(
                sub(verts[v[1]], verts[v[0]]),
                sub(verts[v[2]], verts[v[0]]),
            ));
            let (v, n) = if dot(n, outward) < 0.0 {
                ([v[0], v[2], v[1]], [-n[0], -n[1], -n[2]])
            } else {
                (v, n)
            };
            faces.push(Face { v, normal: n, side });
        };
        for k in 0..10 {
            let (a, b) = (k, (k + 1) % 10);
            add([0, 2 + a, 2 + b], false, [0.0, 0.0, 1.0], &verts);
            add([1, 12 + b, 12 + a], false, [0.0, 0.0, -1.0], &verts);
            let mid = [
                (rim[a][0] + rim[b][0]) * 0.5,
                (rim[a][1] + rim[b][1]) * 0.5,
                0.0,
            ];
            add([2 + a, 12 + a, 12 + b], true, mid, &verts);
            add([2 + a, 12 + b, 2 + b], true, mid, &verts);
        }
        // Room for perspective growth (CAMERA/(CAMERA-TIP_Z)) and contour.
        let size = (2.0 * (1.2 * r + 4.0)).ceil() as usize;
        let n = size * size;
        Star {
            r,
            size,
            verts,
            faces,
            depth: vec![0.0; n * SS * SS],
            color: vec![[0.0; 3]; n * SS * SS],
            hit: vec![false; n * SS * SS],
            premul: vec![[0.0; 3]; n],
            alpha: vec![0.0; n],
            dist: vec![0.0; n],
            contour: [0.0; 3],
            rim: [0.0; 3],
        }
    }

    fn render(&mut self, phi: f32, look: &Look) {
        self.contour = look.contour;
        self.rim = look.rim;
        let (sp, cp) = phi.sin_cos();
        let (st, ct) = TILT.sin_cos();
        let rot = |p: [f32; 3]| {
            let x = p[0] * cp + p[2] * sp;
            let z = -p[0] * sp + p[2] * cp;
            let y = p[1] * ct - z * st;
            let z2 = p[1] * st + z * ct;
            [x, y, z2]
        };
        let n = self.size * SS;
        let half = self.size as f32 / 2.0;
        let scale = self.r * SS as f32;
        let mut proj = [[0f32; 3]; VERTS];
        for (o, &v) in proj.iter_mut().zip(self.verts.iter()) {
            let p = rot(v);
            let k = CAMERA / (CAMERA - p[2]);
            *o = [
                half * SS as f32 + p[0] * k * scale,
                half * SS as f32 - p[1] * k * scale,
                p[2],
            ];
        }
        self.depth.fill(f32::NEG_INFINITY);
        self.hit.fill(false);
        let light = norm([-0.45, 0.62, 0.64]);
        let halfway = norm([light[0], light[1], light[2] + 1.0]);
        for f in &self.faces {
            let nrm = rot(f.normal);
            if nrm[2] <= 0.0 {
                continue; // facing away
            }
            let diff = dot(nrm, light).max(0.0);
            let spec = dot(nrm, halfway).max(0.0).powf(40.0);
            // Most lit facets land on pink / hot pink; the gloss is white.
            let i = 0.12 + 0.82 * diff;
            let base = ramp(&look.lit, if f.side { i * look.side_scale } else { i });
            let k = 0.8 * spec;
            let c = [
                base[0] + (1.0 - base[0]) * k,
                base[1] + (1.0 - base[1]) * k,
                base[2] + (1.0 - base[2]) * k,
            ];
            raster(
                &proj,
                f.v,
                c,
                n,
                &mut self.depth,
                &mut self.color,
                &mut self.hit,
            );
        }
        // Resolve the samples.
        let inv = 1.0 / (SS * SS) as f32;
        for y in 0..self.size {
            for x in 0..self.size {
                let mut acc = [0f32; 3];
                let mut cnt = 0;
                for sy in 0..SS {
                    for sx in 0..SS {
                        let i = (y * SS + sy) * n + x * SS + sx;
                        if self.hit[i] {
                            let c = self.color[i];
                            acc = [acc[0] + c[0], acc[1] + c[1], acc[2] + c[2]];
                            cnt += 1;
                        }
                    }
                }
                let o = y * self.size + x;
                self.premul[o] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
                self.alpha[o] = cnt as f32 * inv;
            }
        }
        chamfer(&self.alpha, &mut self.dist, self.size);
    }

    /// Draw onto `region` with the star centre at (cx, cy) in region pixels.
    fn composite(&self, region: &mut [Rgb], rw: usize, rh: usize, cx: f32, cy: f32) {
        let ox = (cx - self.size as f32 / 2.0).round() as isize;
        let oy = (cy - self.size as f32 / 2.0).round() as isize;
        let rim_w = (0.03 * self.r).max(1.0);
        let out_w = (0.08 * self.r).max(2.0);
        for y in 0..self.size {
            let ty = oy + y as isize;
            if ty < 0 || ty >= rh as isize {
                continue;
            }
            for x in 0..self.size {
                let tx = ox + x as isize;
                if tx < 0 || tx >= rw as isize {
                    continue;
                }
                let o = y * self.size + x;
                let d = self.dist[o];
                let a_out = (out_w + 0.5 - d).clamp(0.0, 1.0);
                let a = self.alpha[o];
                if a_out <= 0.0 && a <= 0.0 {
                    continue;
                }
                let p = &mut region[ty as usize * rw + tx as usize];
                if a_out > 0.0 {
                    let edge = mix(self.contour, self.rim, (rim_w + 0.5 - d).clamp(0.0, 1.0));
                    *p = mix(*p, edge, a_out);
                }
                let c = self.premul[o];
                *p = [
                    c[0] + p[0] * (1.0 - a),
                    c[1] + p[1] * (1.0 - a),
                    c[2] + p[2] * (1.0 - a),
                ];
            }
        }
    }
}

/// Fill one triangle into the supersampled buffers (depth test: larger z
/// is closer to the viewer).
fn raster(
    p: &[[f32; 3]],
    v: [usize; 3],
    c: Rgb,
    n: usize,
    depth: &mut [f32],
    color: &mut [Rgb],
    hit: &mut [bool],
) {
    let (a, b, cc) = (p[v[0]], p[v[1]], p[v[2]]);
    let area = (b[0] - a[0]) * (cc[1] - a[1]) - (b[1] - a[1]) * (cc[0] - a[0]);
    if area.abs() < 1e-6 {
        return;
    }
    let x0 = a[0].min(b[0]).min(cc[0]).floor().max(0.0) as usize;
    let x1 = (a[0].max(b[0]).max(cc[0]).ceil().max(0.0) as usize).min(n);
    let y0 = a[1].min(b[1]).min(cc[1]).floor().max(0.0) as usize;
    let y1 = (a[1].max(b[1]).max(cc[1]).ceil().max(0.0) as usize).min(n);
    let inv = 1.0 / area;
    for y in y0..y1 {
        let py = y as f32 + 0.5;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let w0 = ((b[0] - px) * (cc[1] - py) - (b[1] - py) * (cc[0] - px)) * inv;
            let w1 = ((cc[0] - px) * (a[1] - py) - (cc[1] - py) * (a[0] - px)) * inv;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let z = w0 * a[2] + w1 * b[2] + w2 * cc[2];
            let i = y * n + x;
            if z > depth[i] {
                depth[i] = z;
                color[i] = c;
                hit[i] = true;
            }
        }
    }
}

/// Approximate Euclidean distance (pixels) to the nearest pixel that is at
/// least half covered; 0 inside. Two-pass chamfer transform.
fn chamfer(alpha: &[f32], dist: &mut [f32], n: usize) {
    const D1: f32 = 1.0;
    const D2: f32 = std::f32::consts::SQRT_2;
    for (d, a) in dist.iter_mut().zip(alpha) {
        *d = if *a >= 0.5 { 0.0 } else { 1e6 };
    }
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let mut d = dist[i];
            if x > 0 {
                d = d.min(dist[i - 1] + D1);
            }
            if y > 0 {
                d = d.min(dist[i - n] + D1);
                if x > 0 {
                    d = d.min(dist[i - n - 1] + D2);
                }
                if x + 1 < n {
                    d = d.min(dist[i - n + 1] + D2);
                }
            }
            dist[i] = d;
        }
    }
    for y in (0..n).rev() {
        for x in (0..n).rev() {
            let i = y * n + x;
            let mut d = dist[i];
            if x + 1 < n {
                d = d.min(dist[i + 1] + D1);
            }
            if y + 1 < n {
                d = d.min(dist[i + n] + D1);
                if x + 1 < n {
                    d = d.min(dist[i + n + 1] + D2);
                }
                if x > 0 {
                    d = d.min(dist[i + n - 1] + D2);
                }
            }
            dist[i] = d;
        }
    }
    // Pixels at half coverage sit on the edge; others are about half a
    // pixel further out than their centre distance suggests.
    for (d, a) in dist.iter_mut().zip(alpha) {
        if *a < 0.5 {
            *d = (*d - 0.5 + *a).max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> Texts {
        Texts {
            title: "PinkStarOS".into(),
            status: None,
            hint: Some("Esc".into()),
        }
    }

    #[test]
    fn star_is_pink_and_turns() {
        let fonts = Fonts::embedded();
        let mut s = Scene::new(640, 360, Style::Default, &texts(), &fonts);
        let r = s.render(0.0);
        let a: Vec<u32> = s.frame.clone();
        let pink = a.iter().filter(|&&p| {
            let c = rgb(p);
            c[0] > 0.7 && c[1] < 0.6 && c[2] > 0.3
        });
        assert!(pink.count() > 500, "pink star visible");
        s.render(STAR_PERIOD / 4.0);
        let changed = (r.y0..r.y1)
            .flat_map(|y| (r.x0..r.x1).map(move |x| y * 640 + x))
            .filter(|&i| a[i] != s.frame[i])
            .count();
        assert!(changed > 500, "animation changes pixels ({changed})");
        // Nothing outside the animated area changes.
        for y in 0..360 {
            for x in 0..640 {
                if !(r.x0..r.x1).contains(&x) || !(r.y0..r.y1).contains(&y) {
                    assert_eq!(a[y * 640 + x], s.frame[y * 640 + x]);
                }
            }
        }
    }

    #[test]
    fn contrast_has_no_colour() {
        let fonts = Fonts::embedded();
        let mut s = Scene::new(640, 360, Style::Contrast, &texts(), &fonts);
        s.render(1.0);
        for &p in &s.frame {
            let c = [(p >> 16) & 255, (p >> 8) & 255, p & 255];
            let spread = c.iter().max().unwrap() - c.iter().min().unwrap();
            assert!(spread <= 1, "grey only");
        }
    }

    #[test]
    fn animated_area_inside_screen_for_all_sizes() {
        let fonts = Fonts::embedded();
        for (w, h) in [
            (640, 480),
            (800, 600),
            (1024, 768),
            (1280, 720),
            (1920, 1080),
            (2560, 1600),
            (3840, 2160),
        ] {
            let s = Scene::new(w, h, Style::Default, &texts(), &fonts);
            assert!(s.anim.x1 <= w && s.anim.y1 <= h && !s.anim.is_empty());
        }
    }
}
