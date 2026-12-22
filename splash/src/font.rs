// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Minimal TrueType renderer for the embedded Moritz fonts: cmap (formats 4
//! and 12), hmtx, glyf with composite glyphs, quadratic outlines and an
//! exact-area coverage rasterizer. No hinting, no kerning: the splash only
//! sets a title and one hint line.

pub struct Font {
    data: &'static [u8],
    glyf: usize,
    loca: usize,
    loca_long: bool,
    hmtx: usize,
    num_hmetrics: u16,
    num_glyphs: u16,
    pub units_per_em: f32,
    pub ascender: f32,
    pub descender: f32,
    cmap4: Option<usize>,
    cmap12: Option<usize>,
}

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(o)?, *d.get(o + 1)?]))
}
fn i16_at(d: &[u8], o: usize) -> Option<i16> {
    u16_at(d, o).map(|v| v as i16)
}
fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *d.get(o)?,
        *d.get(o + 1)?,
        *d.get(o + 2)?,
        *d.get(o + 3)?,
    ]))
}

impl Font {
    pub fn parse(data: &'static [u8]) -> Option<Font> {
        let n = u16_at(data, 4)? as usize;
        let mut tables = std::collections::HashMap::new();
        for i in 0..n {
            let r = 12 + 16 * i;
            let tag = data.get(r..r + 4)?;
            let off = u32_at(data, r + 8)? as usize;
            let len = u32_at(data, r + 12)? as usize;
            if off.checked_add(len)? > data.len() {
                return None;
            }
            tables.insert([tag[0], tag[1], tag[2], tag[3]], off);
        }
        let t = |name: &[u8; 4]| tables.get(name).copied();
        let head = t(b"head")?;
        let hhea = t(b"hhea")?;
        let maxp = t(b"maxp")?;
        let cmap = t(b"cmap")?;
        let mut f = Font {
            data,
            glyf: t(b"glyf")?,
            loca: t(b"loca")?,
            loca_long: i16_at(data, head + 50)? == 1,
            hmtx: t(b"hmtx")?,
            num_hmetrics: u16_at(data, hhea + 34)?,
            num_glyphs: u16_at(data, maxp + 4)?,
            units_per_em: u16_at(data, head + 18)? as f32,
            ascender: i16_at(data, hhea + 4)? as f32,
            descender: i16_at(data, hhea + 6)? as f32,
            cmap4: None,
            cmap12: None,
        };
        for i in 0..u16_at(data, cmap + 2)? as usize {
            let rec = cmap + 4 + 8 * i;
            let (pid, eid) = (u16_at(data, rec)?, u16_at(data, rec + 2)?);
            let sub = cmap + u32_at(data, rec + 4)? as usize;
            let unicode = pid == 0 || (pid == 3 && (eid == 1 || eid == 10));
            match u16_at(data, sub)? {
                4 if unicode => f.cmap4 = Some(sub),
                12 if unicode => f.cmap12 = Some(sub),
                _ => {}
            }
        }
        if f.units_per_em <= 0.0 || (f.cmap4.is_none() && f.cmap12.is_none()) {
            return None;
        }
        Some(f)
    }

    pub fn glyph(&self, c: char) -> u16 {
        let cp = c as u32;
        let d = self.data;
        if let Some(sub) = self.cmap12 {
            let groups = u32_at(d, sub + 12).unwrap_or(0) as usize;
            for g in 0..groups.min(65536) {
                let o = sub + 16 + 12 * g;
                let (s, e, id) = (
                    u32_at(d, o).unwrap_or(1),
                    u32_at(d, o + 4).unwrap_or(0),
                    u32_at(d, o + 8).unwrap_or(0),
                );
                if cp >= s && cp <= e {
                    return (id + cp - s) as u16;
                }
            }
        }
        if let (Some(sub), true) = (self.cmap4, cp <= 0xFFFF) {
            let segs = u16_at(d, sub + 6).unwrap_or(0) as usize / 2;
            let ends = sub + 14;
            let starts = ends + 2 * segs + 2;
            let deltas = starts + 2 * segs;
            let ranges = deltas + 2 * segs;
            for i in 0..segs {
                let end = u16_at(d, ends + 2 * i).unwrap_or(0) as u32;
                if cp > end {
                    continue;
                }
                let start = u16_at(d, starts + 2 * i).unwrap_or(0xFFFF) as u32;
                if cp < start {
                    return 0;
                }
                let delta = u16_at(d, deltas + 2 * i).unwrap_or(0);
                let ro = u16_at(d, ranges + 2 * i).unwrap_or(0) as usize;
                if ro == 0 {
                    return (cp as u16).wrapping_add(delta);
                }
                let a = ranges + 2 * i + ro + 2 * (cp - start) as usize;
                let g = u16_at(d, a).unwrap_or(0);
                return if g == 0 { 0 } else { g.wrapping_add(delta) };
            }
        }
        0
    }

    pub fn advance(&self, gid: u16) -> f32 {
        let i = gid.min(self.num_hmetrics.saturating_sub(1)) as usize;
        u16_at(self.data, self.hmtx + 4 * i).unwrap_or(0) as f32
    }

    fn glyph_range(&self, gid: u16) -> Option<(usize, usize)> {
        if gid >= self.num_glyphs {
            return None;
        }
        let i = gid as usize;
        let (a, b) = if self.loca_long {
            (
                u32_at(self.data, self.loca + 4 * i)? as usize,
                u32_at(self.data, self.loca + 4 * i + 4)? as usize,
            )
        } else {
            (
                u16_at(self.data, self.loca + 2 * i)? as usize * 2,
                u16_at(self.data, self.loca + 2 * i + 2)? as usize * 2,
            )
        };
        if b <= a {
            return None; // empty glyph (space)
        }
        Some((self.glyf + a, self.glyf + b))
    }

    /// Append the outline of `gid` as line segments in font units, mapped
    /// through `m` = [a b c d e f] (x' = a x + c y + e, y' = b x + d y + f).
    pub fn outline(&self, gid: u16, m: [f32; 6], out: &mut Vec<[f32; 4]>, depth: u32) {
        if depth > 8 {
            return;
        }
        let Some((start, end)) = self.glyph_range(gid) else {
            return;
        };
        let d = &self.data[..end];
        let Some(nc) = i16_at(d, start) else { return };
        if nc >= 0 {
            let _ = self.simple(d, start, nc as usize, m, out);
        } else {
            let _ = self.composite(d, start + 10, m, out, depth);
        }
    }

    fn simple(
        &self,
        d: &[u8],
        start: usize,
        nc: usize,
        m: [f32; 6],
        out: &mut Vec<[f32; 4]>,
    ) -> Option<()> {
        let mut ends = Vec::with_capacity(nc);
        for i in 0..nc {
            ends.push(u16_at(d, start + 10 + 2 * i)? as usize);
        }
        let npts = ends.last().map_or(0, |e| e + 1);
        let ilen = u16_at(d, start + 10 + 2 * nc)? as usize;
        let mut p = start + 12 + 2 * nc + ilen;
        let mut flags = Vec::with_capacity(npts);
        while flags.len() < npts {
            let f = *d.get(p)?;
            p += 1;
            flags.push(f);
            if f & 8 != 0 {
                let r = *d.get(p)?;
                p += 1;
                for _ in 0..r {
                    flags.push(f);
                }
            }
        }
        flags.truncate(npts);
        let mut xs = Vec::with_capacity(npts);
        let mut v = 0i32;
        for &f in &flags {
            if f & 2 != 0 {
                let dx = *d.get(p)? as i32;
                p += 1;
                v += if f & 16 != 0 { dx } else { -dx };
            } else if f & 16 == 0 {
                v += i16_at(d, p)? as i32;
                p += 2;
            }
            xs.push(v);
        }
        let mut ys = Vec::with_capacity(npts);
        v = 0;
        for &f in &flags {
            if f & 4 != 0 {
                let dy = *d.get(p)? as i32;
                p += 1;
                v += if f & 32 != 0 { dy } else { -dy };
            } else if f & 32 == 0 {
                v += i16_at(d, p)? as i32;
                p += 2;
            }
            ys.push(v);
        }
        let tf = |x: f32, y: f32| [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
        let mut s = 0;
        for &e in &ends {
            if e < s || e >= npts {
                return None;
            }
            let pts: Vec<([f32; 2], bool)> = (s..=e)
                .map(|i| (tf(xs[i] as f32, ys[i] as f32), flags[i] & 1 != 0))
                .collect();
            s = e + 1;
            emit_contour(&pts, out);
        }
        Some(())
    }

    fn composite(
        &self,
        d: &[u8],
        mut p: usize,
        m: [f32; 6],
        out: &mut Vec<[f32; 4]>,
        depth: u32,
    ) -> Option<()> {
        loop {
            let flags = u16_at(d, p)?;
            let gid = u16_at(d, p + 2)?;
            p += 4;
            let (dx, dy) = if flags & 1 != 0 {
                let r = (i16_at(d, p)? as f32, i16_at(d, p + 2)? as f32);
                p += 4;
                r
            } else {
                let r = (*d.get(p)? as i8 as f32, *d.get(p + 1)? as i8 as f32);
                p += 2;
                r
            };
            let f2 = |o: usize| i16_at(d, o).map(|v| v as f32 / 16384.0);
            let (mut a, mut b, mut c, mut dd) = (1.0, 0.0, 0.0, 1.0);
            if flags & 8 != 0 {
                a = f2(p)?;
                dd = a;
                p += 2;
            } else if flags & 0x40 != 0 {
                a = f2(p)?;
                dd = f2(p + 2)?;
                p += 4;
            } else if flags & 0x80 != 0 {
                a = f2(p)?;
                b = f2(p + 2)?;
                c = f2(p + 4)?;
                dd = f2(p + 6)?;
                p += 8;
            }
            let (ex, ey) = if flags & 2 != 0 { (dx, dy) } else { (0.0, 0.0) };
            // Child transform followed by the parent's.
            let child = [
                m[0] * a + m[2] * b,
                m[1] * a + m[3] * b,
                m[0] * c + m[2] * dd,
                m[1] * c + m[3] * dd,
                m[0] * ex + m[2] * ey + m[4],
                m[1] * ex + m[3] * ey + m[5],
            ];
            self.outline(gid, child, out, depth + 1);
            if flags & 0x20 == 0 {
                return Some(());
            }
        }
    }
}

/// TrueType contour (quadratic, with implied on-curve midpoints) to lines.
fn emit_contour(pts: &[([f32; 2], bool)], out: &mut Vec<[f32; 4]>) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let mid = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    // Start on an on-curve point (or the midpoint of two off-curve ones).
    let first = (0..n).find(|&i| pts[i].1);
    let (start, rot) = match first {
        Some(i) => (pts[i].0, i),
        None => (mid(pts[0].0, pts[1].0), 0),
    };
    let mut cur = start;
    let mut ctrl: Option<[f32; 2]> = None;
    for k in 1..=n {
        let (p, on) = pts[(rot + k) % n];
        if on {
            match ctrl.take() {
                Some(c) => quad(cur, c, p, out),
                None => out.push([cur[0], cur[1], p[0], p[1]]),
            }
            cur = p;
        } else if let Some(c) = ctrl {
            let m = mid(c, p);
            quad(cur, c, m, out);
            cur = m;
            ctrl = Some(p);
        } else {
            ctrl = Some(p);
        }
    }
    match ctrl {
        Some(c) => quad(cur, c, start, out),
        None if cur != start => out.push([cur[0], cur[1], start[0], start[1]]),
        None => {}
    }
}

fn quad(a: [f32; 2], c: [f32; 2], b: [f32; 2], out: &mut Vec<[f32; 4]>) {
    let dd = ((a[0] - 2.0 * c[0] + b[0]).powi(2) + (a[1] - 2.0 * c[1] + b[1]).powi(2)).sqrt();
    let n = ((dd * 0.75).sqrt().ceil() as usize).clamp(1, 32);
    let mut prev = a;
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        let p = [
            u * u * a[0] + 2.0 * u * t * c[0] + t * t * b[0],
            u * u * a[1] + 2.0 * u * t * c[1] + t * t * b[1],
        ];
        out.push([prev[0], prev[1], p[0], p[1]]);
        prev = p;
    }
}

/// Coverage mask of a text line.
pub struct Mask {
    pub width: usize,
    pub height: usize,
    /// Distance from the top of the mask to the baseline.
    #[cfg_attr(not(test), allow(dead_code))]
    pub baseline: f32,
    pub alpha: Vec<f32>,
}

/// Render `text` at `px` pixels per em (with optional letter spacing in em).
pub fn render(font: &Font, text: &str, px: f32, tracking: f32) -> Mask {
    let scale = px / font.units_per_em;
    // Room for side bearings that reach past the advance.
    let pad = (px * 0.15).ceil() + 2.0;
    let mut x = pad;
    let mut lines = Vec::new();
    let base = (font.ascender * scale).ceil() + 2.0;
    for ch in text.chars() {
        let g = font.glyph(ch);
        font.outline(g, [scale, 0.0, 0.0, -scale, x, base], &mut lines, 0);
        x += font.advance(g) * scale + tracking * px;
    }
    let width = (x + pad).ceil() as usize + 2;
    let height = (base + (-font.descender * scale).ceil() + 2.0) as usize + 1;
    let mut acc = vec![0f32; (width + 2) * height];
    for l in &lines {
        line(&mut acc, width + 2, height, [l[0], l[1]], [l[2], l[3]]);
    }
    let mut alpha = vec![0f32; width * height];
    for y in 0..height {
        let mut s = 0.0;
        for x in 0..width {
            s += acc[y * (width + 2) + x];
            alpha[y * width + x] = s.abs().min(1.0);
        }
    }
    Mask {
        width,
        height,
        baseline: base,
        alpha,
    }
}

/// Signed-area accumulation of one edge (after the font-rs approach).
fn line(acc: &mut [f32], w: usize, h: usize, p0: [f32; 2], p1: [f32; 2]) {
    if (p0[1] - p1[1]).abs() < 1e-6 {
        return;
    }
    let (dir, p0, p1) = if p0[1] < p1[1] {
        (1.0, p0, p1)
    } else {
        (-1.0, p1, p0)
    };
    let dxdy = (p1[0] - p0[0]) / (p1[1] - p0[1]);
    let mut x = p0[0];
    let y0 = p0[1].max(0.0) as usize;
    if p0[1] < 0.0 {
        x -= p0[1] * dxdy;
    }
    let y1 = (p1[1].ceil().max(0.0) as usize).min(h);
    for y in y0..y1 {
        let ls = y * w;
        let dy = ((y + 1) as f32).min(p1[1]) - (y as f32).max(p0[1]);
        let xnext = x + dxdy * dy;
        let d = dy * dir;
        let (xa, xb) = if x < xnext { (x, xnext) } else { (xnext, x) };
        let xa = xa.max(0.0);
        let xb = xb.max(0.0).min((w - 3) as f32);
        let xa = xa.min(xb);
        let xaf = xa.floor();
        let xai = xaf as usize;
        let xbc = xb.ceil();
        let xbi = xbc as usize;
        if xbi <= xai + 1 {
            let xmf = (0.5 * (xa + xb) - xaf).clamp(0.0, 1.0);
            acc[ls + xai] += d - d * xmf;
            acc[ls + xai + 1] += d * xmf;
        } else {
            let s = (xb - xa).recip();
            let xaff = xa - xaf;
            let a0 = 0.5 * s * (1.0 - xaff) * (1.0 - xaff);
            let xbf = xb - xbc + 1.0;
            let am = 0.5 * s * xbf * xbf;
            acc[ls + xai] += d * a0;
            if xbi == xai + 2 {
                acc[ls + xai + 1] += d * (1.0 - a0 - am);
            } else {
                let a1 = s * (1.5 - xaff);
                acc[ls + xai + 1] += d * (a1 - a0);
                for xi in xai + 2..xbi - 1 {
                    acc[ls + xi] += d * s;
                }
                let a2 = a1 + (xbi - xai - 3) as f32 * s;
                acc[ls + xbi - 1] += d * (1.0 - a2 - am);
            }
            acc[ls + xbi] += d * am;
        }
        x = xnext;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static PULSE: &[u8] = include_bytes!("../../fonts/MoritzPulse-Bold.ttf");

    #[test]
    fn umlauts_have_glyphs_and_ink() {
        let f = Font::parse(PULSE).expect("font");
        for c in "PinkStarOSäöüßÄÖÜ".chars() {
            assert_ne!(f.glyph(c), 0, "{c}");
        }
        let m = render(&f, "Ä", 64.0, 0.0);
        let ink: f32 = m.alpha.iter().sum();
        assert!(ink > 200.0, "Ä renders ({ink})");
        // The dots of Ä (composite) sit above the cap height.
        let top: f32 = m.alpha[..m.width * (m.baseline as usize - 40)].iter().sum();
        assert!(top > 5.0);
    }

    #[test]
    fn coverage_is_bounded() {
        let f = Font::parse(PULSE).expect("font");
        let m = render(&f, "PinkStarOS", 48.0, 0.0);
        assert!(m.alpha.iter().all(|a| (0.0..=1.0).contains(a)));
        // Inside of "O" is solid, the counter empty: some full pixels exist.
        assert!(m.alpha.iter().filter(|a| **a > 0.99).count() > 300);
    }
}
