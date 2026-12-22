// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Screens: DRM/KMS dumb buffers on every connected output, with the
//! framebuffer device (/dev/fb0) as fallback. Pixels are handed over as
//! 0x00RRGGBB words; each output gets its own scene at native resolution.

use crate::sys::{self, io as ioc, iowr, Mapping};
use std::fs::{File, OpenOptions};
use std::io;
use std::mem::size_of;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const O_CLOEXEC: i32 = 0o2000000;
const O_NOCTTY: i32 = 0o400;

#[repr(C)]
#[derive(Default)]
struct CardRes {
    fb_id_ptr: u64,
    crtc_id_ptr: u64,
    connector_id_ptr: u64,
    encoder_id_ptr: u64,
    count_fbs: u32,
    count_crtcs: u32,
    count_connectors: u32,
    count_encoders: u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ModeInfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    typ: u32,
    name: [u8; 32],
}

impl Default for ModeInfo {
    fn default() -> Self {
        // SAFETY: plain integer struct; all-zero is a valid value.
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ModeCrtc {
    set_connectors_ptr: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: ModeInfo,
}

#[repr(C)]
#[derive(Default)]
struct GetEncoder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

#[repr(C)]
#[derive(Default)]
struct GetConnector {
    encoders_ptr: u64,
    modes_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: u32,
    mm_width: u32,
    mm_height: u32,
    subpixel: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Default)]
struct FbCmd {
    fb_id: u32,
    width: u32,
    height: u32,
    pitch: u32,
    bpp: u32,
    depth: u32,
    handle: u32,
}

#[repr(C)]
#[derive(Default)]
struct CreateDumb {
    height: u32,
    width: u32,
    bpp: u32,
    flags: u32,
    handle: u32,
    pitch: u32,
    size: u64,
}

#[repr(C)]
#[derive(Default)]
struct MapDumb {
    handle: u32,
    pad: u32,
    offset: u64,
}

#[repr(C)]
#[derive(Default)]
struct DestroyDumb {
    handle: u32,
}

#[repr(C)]
#[derive(Default)]
struct FbDirty {
    fb_id: u32,
    flags: u32,
    color: u32,
    num_clips: u32,
    clips_ptr: u64,
}

#[repr(C)]
#[derive(Default)]
struct ClipRect {
    x1: u16,
    y1: u16,
    x2: u16,
    y2: u16,
}

#[repr(C)]
#[derive(Default)]
struct GetCap {
    capability: u64,
    value: u64,
}

const D: u8 = b'd';
const SET_MASTER: u64 = ioc(D, 0x1e) as u64;
const DROP_MASTER: u64 = ioc(D, 0x1f) as u64;
const GET_CAP: u64 = iowr(D, 0x0c, size_of::<GetCap>()) as u64;
const GET_RESOURCES: u64 = iowr(D, 0xA0, size_of::<CardRes>()) as u64;
const GET_CRTC: u64 = iowr(D, 0xA1, size_of::<ModeCrtc>()) as u64;
const SET_CRTC: u64 = iowr(D, 0xA2, size_of::<ModeCrtc>()) as u64;
const GET_ENCODER: u64 = iowr(D, 0xA6, size_of::<GetEncoder>()) as u64;
const GET_CONNECTOR: u64 = iowr(D, 0xA7, size_of::<GetConnector>()) as u64;
const ADD_FB: u64 = iowr(D, 0xAE, size_of::<FbCmd>()) as u64;
const RM_FB: u64 = iowr(D, 0xAF, size_of::<u32>()) as u64;
const DIRTY_FB: u64 = iowr(D, 0xB1, size_of::<FbDirty>()) as u64;
const CREATE_DUMB: u64 = iowr(D, 0xB2, size_of::<CreateDumb>()) as u64;
const MAP_DUMB: u64 = iowr(D, 0xB3, size_of::<MapDumb>()) as u64;
const DESTROY_DUMB: u64 = iowr(D, 0xB4, size_of::<DestroyDumb>()) as u64;

const _: () = assert!(size_of::<ModeInfo>() == 68);
const _: () = assert!(size_of::<ModeCrtc>() == 104);
const _: () = assert!(size_of::<GetConnector>() == 80);
const _: () = assert!(size_of::<CardRes>() == 64);

const CONNECTED: u32 = 1;
const MODE_TYPE_PREFERRED: u32 = 1 << 3;
// eDP, LVDS, DSI: the built-in panel comes first.
const INTERNAL: [u32; 3] = [14, 7, 16];

fn ptr<T>(v: &mut [T]) -> u64 {
    v.as_mut_ptr() as u64
}

/// A rectangle in pixels, right/bottom exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Rect {
    pub fn full(w: usize, h: usize) -> Rect {
        Rect {
            x0: 0,
            y0: 0,
            x1: w,
            y1: h,
        }
    }
    pub fn clamp(self, w: usize, h: usize) -> Rect {
        Rect {
            x0: self.x0.min(w),
            y0: self.y0.min(h),
            x1: self.x1.min(w),
            y1: self.y1.min(h),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
}

struct DrmOutput {
    width: usize,
    height: usize,
    crtc_id: u32,
    fb_id: u32,
    handle: u32,
    pitch: usize,
    map: Option<Mapping>,
    saved: ModeCrtc,
    connector: u32,
}

pub struct Drm {
    file: File,
    outputs: Vec<DrmOutput>,
}

impl Drm {
    pub fn open(path: &Path) -> io::Result<Drm> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(O_CLOEXEC | O_NOCTTY)
            .open(path)?;
        let fd = file.as_raw_fd();
        // The first opener is master already; a second request is harmless.
        let _ = sys::ioctl_int(fd, SET_MASTER as _, 0);
        let mut cap = GetCap {
            capability: 1,
            value: 0,
        };
        sys::ioctl_ptr(fd, GET_CAP as _, &mut cap)?;
        if cap.value == 0 {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "no dumb buffers",
            ));
        }
        let mut res = CardRes::default();
        sys::ioctl_ptr(fd, GET_RESOURCES as _, &mut res)?;
        let mut crtcs = vec![0u32; res.count_crtcs as usize];
        let mut conns = vec![0u32; res.count_connectors as usize];
        let mut res2 = CardRes {
            crtc_id_ptr: ptr(&mut crtcs),
            connector_id_ptr: ptr(&mut conns),
            count_crtcs: crtcs.len() as u32,
            count_connectors: conns.len() as u32,
            ..Default::default()
        };
        sys::ioctl_ptr(fd, GET_RESOURCES as _, &mut res2)?;
        crtcs.truncate(res2.count_crtcs as usize);
        conns.truncate(res2.count_connectors as usize);

        // Connected connectors, built-in panel first.
        let mut found = Vec::new();
        for &id in &conns {
            if let Ok(c) = connector(fd, id) {
                if c.0.connection == CONNECTED && !c.1.is_empty() {
                    found.push(c);
                }
            }
        }
        found.sort_by_key(|(c, _, _)| {
            if INTERNAL.contains(&c.connector_type) {
                0
            } else {
                1
            }
        });

        let mut drm = Drm {
            file,
            outputs: Vec::new(),
        };
        let mut used: Vec<u32> = Vec::new();
        for (c, modes, encoders) in found {
            let Some(crtc_id) = pick_crtc(fd, &c, &encoders, &crtcs, &used) else {
                continue;
            };
            let mode = modes
                .iter()
                .find(|m| m.typ & MODE_TYPE_PREFERRED != 0)
                .unwrap_or(&modes[0]);
            match drm.add_output(c.connector_id, crtc_id, *mode) {
                Ok(()) => used.push(crtc_id),
                Err(_) => continue,
            }
        }
        if drm.outputs.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no connected output",
            ));
        }
        Ok(drm)
    }

    fn add_output(&mut self, connector: u32, crtc_id: u32, mode: ModeInfo) -> io::Result<()> {
        let fd = self.file.as_raw_fd();
        let (w, h) = (mode.hdisplay as u32, mode.vdisplay as u32);
        if w < 320 || h < 200 || w > 16384 || h > 16384 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "odd mode"));
        }
        let mut dumb = CreateDumb {
            width: w,
            height: h,
            bpp: 32,
            ..Default::default()
        };
        sys::ioctl_ptr(fd, CREATE_DUMB as _, &mut dumb)?;
        let mut out = DrmOutput {
            width: w as usize,
            height: h as usize,
            crtc_id,
            fb_id: 0,
            handle: dumb.handle,
            pitch: dumb.pitch as usize,
            map: None,
            saved: ModeCrtc {
                crtc_id,
                ..Default::default()
            },
            connector,
        };
        let mut fb = FbCmd {
            width: w,
            height: h,
            pitch: dumb.pitch,
            bpp: 32,
            depth: 24,
            handle: dumb.handle,
            ..Default::default()
        };
        let r = (|| {
            sys::ioctl_ptr(fd, ADD_FB as _, &mut fb)?;
            out.fb_id = fb.fb_id;
            let mut map = MapDumb {
                handle: dumb.handle,
                ..Default::default()
            };
            sys::ioctl_ptr(fd, MAP_DUMB as _, &mut map)?;
            let mut m = Mapping::new(fd, dumb.size as usize, map.offset)?;
            m.bytes().fill(0);
            out.map = Some(m);
            let _ = sys::ioctl_ptr(fd, GET_CRTC as _, &mut out.saved);
            let mut conn = connector;
            let mut set = ModeCrtc {
                set_connectors_ptr: &mut conn as *mut u32 as u64,
                count_connectors: 1,
                crtc_id,
                fb_id: fb.fb_id,
                mode_valid: 1,
                mode,
                ..Default::default()
            };
            sys::ioctl_ptr(fd, SET_CRTC as _, &mut set)
        })();
        match r {
            Ok(()) => {
                self.outputs.push(out);
                Ok(())
            }
            Err(e) => {
                release(fd, out);
                Err(e)
            }
        }
    }

    /// Cheap liveness check: fails once the device was unplugged (e.g.
    /// simpledrm replaced by the real GPU driver).
    pub fn alive(&self) -> bool {
        let fd = self.file.as_raw_fd();
        self.outputs.iter().all(|o| {
            let mut c = ModeCrtc {
                crtc_id: o.crtc_id,
                ..Default::default()
            };
            sys::ioctl_ptr(fd, GET_CRTC as _, &mut c).is_ok() && c.fb_id == o.fb_id
        })
    }
}

fn release(fd: i32, mut o: DrmOutput) {
    drop(o.map.take());
    if o.fb_id != 0 {
        let mut id = o.fb_id;
        let _ = sys::ioctl_ptr(fd, RM_FB as _, &mut id);
    }
    let mut d = DestroyDumb { handle: o.handle };
    let _ = sys::ioctl_ptr(fd, DESTROY_DUMB as _, &mut d);
}

impl Drop for Drm {
    fn drop(&mut self) {
        let fd = self.file.as_raw_fd();
        for o in self.outputs.drain(..) {
            // Give the CRTC back to what showed before (fbcon), if anything.
            if o.saved.mode_valid != 0 && o.saved.fb_id != 0 && o.saved.fb_id != o.fb_id {
                let mut conn = o.connector;
                let mut set = o.saved;
                set.set_connectors_ptr = &mut conn as *mut u32 as u64;
                set.count_connectors = 1;
                let _ = sys::ioctl_ptr(fd, SET_CRTC as _, &mut set);
            }
            release(fd, o);
        }
        let _ = sys::ioctl_int(fd, DROP_MASTER as _, 0);
    }
}

type ConnInfo = (GetConnector, Vec<ModeInfo>, Vec<u32>);

fn connector(fd: i32, id: u32) -> io::Result<ConnInfo> {
    let mut c = GetConnector {
        connector_id: id,
        ..Default::default()
    };
    sys::ioctl_ptr(fd, GET_CONNECTOR as _, &mut c)?;
    let mut modes = vec![ModeInfo::default(); c.count_modes as usize];
    let mut encs = vec![0u32; c.count_encoders as usize];
    let mut c2 = GetConnector {
        connector_id: id,
        modes_ptr: ptr(&mut modes),
        encoders_ptr: ptr(&mut encs),
        count_modes: modes.len() as u32,
        count_encoders: encs.len() as u32,
        ..Default::default()
    };
    sys::ioctl_ptr(fd, GET_CONNECTOR as _, &mut c2)?;
    modes.truncate((c2.count_modes as usize).min(modes.len()));
    encs.truncate((c2.count_encoders as usize).min(encs.len()));
    Ok((c2, modes, encs))
}

fn pick_crtc(
    fd: i32,
    c: &GetConnector,
    encoders: &[u32],
    crtcs: &[u32],
    used: &[u32],
) -> Option<u32> {
    if c.encoder_id != 0 {
        let mut e = GetEncoder {
            encoder_id: c.encoder_id,
            ..Default::default()
        };
        if sys::ioctl_ptr(fd, GET_ENCODER as _, &mut e).is_ok()
            && e.crtc_id != 0
            && !used.contains(&e.crtc_id)
        {
            return Some(e.crtc_id);
        }
    }
    for &enc in encoders {
        let mut e = GetEncoder {
            encoder_id: enc,
            ..Default::default()
        };
        if sys::ioctl_ptr(fd, GET_ENCODER as _, &mut e).is_err() {
            continue;
        }
        for (i, &crtc) in crtcs.iter().enumerate() {
            if i < 32 && e.possible_crtcs & (1 << i) != 0 && !used.contains(&crtc) {
                return Some(crtc);
            }
        }
    }
    None
}

// --- fbdev ---------------------------------------------------------------

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Bitfield {
    offset: u32,
    length: u32,
    msb_right: u32,
}

#[repr(C)]
#[derive(Default)]
struct VarInfo {
    xres: u32,
    yres: u32,
    xres_virtual: u32,
    yres_virtual: u32,
    xoffset: u32,
    yoffset: u32,
    bits_per_pixel: u32,
    grayscale: u32,
    red: Bitfield,
    green: Bitfield,
    blue: Bitfield,
    transp: Bitfield,
    rest: [u32; 20],
}

#[repr(C)]
#[derive(Default)]
struct FixInfo {
    id: [u8; 16],
    smem_start: u64,
    smem_len: u32,
    typ: u32,
    type_aux: u32,
    visual: u32,
    xpanstep: u16,
    ypanstep: u16,
    ywrapstep: u16,
    line_length: u32,
    mmio_start: u64,
    mmio_len: u32,
    accel: u32,
    capabilities: u16,
    reserved: [u16; 2],
}

const _: () = assert!(size_of::<VarInfo>() == 160);
const _: () = assert!(size_of::<FixInfo>() == 80);
const FBIOGET_VSCREENINFO: u64 = 0x4600;
const FBIOGET_FSCREENINFO: u64 = 0x4602;

pub struct Fb {
    file: File,
    map: Mapping,
    width: usize,
    height: usize,
    stride: usize,
    bpp: u32,
    shifts: [Bitfield; 3],
    yoffset: usize,
}

impl Fb {
    pub fn open(path: &Path) -> io::Result<Fb> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(O_CLOEXEC | O_NOCTTY)
            .open(path)?;
        let fd = file.as_raw_fd();
        let mut var = VarInfo::default();
        let mut fix = FixInfo::default();
        sys::ioctl_ptr(fd, FBIOGET_VSCREENINFO as _, &mut var)?;
        sys::ioctl_ptr(fd, FBIOGET_FSCREENINFO as _, &mut fix)?;
        if !(var.bits_per_pixel == 32 || var.bits_per_pixel == 16)
            || var.xres < 320
            || var.yres < 200
        {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "framebuffer format",
            ));
        }
        let need = (var.yoffset as usize + var.yres as usize) * fix.line_length as usize;
        if (fix.smem_len as usize) < need {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "framebuffer too small",
            ));
        }
        let map = Mapping::new(fd, fix.smem_len as usize, 0)?;
        Ok(Fb {
            file,
            map,
            width: var.xres as usize,
            height: var.yres as usize,
            stride: fix.line_length as usize,
            bpp: var.bits_per_pixel,
            shifts: [var.red, var.green, var.blue],
            yoffset: var.yoffset as usize,
        })
    }
}

impl Fb {
    /// False once the framebuffer was unregistered: the firmware framebuffer
    /// (efifb, simpledrm's fbdev) goes away when the GPU driver loads, and
    /// its memory then belongs to the new driver. Never write after that.
    pub fn alive(&self) -> bool {
        let mut var = VarInfo::default();
        sys::ioctl_ptr(self.file.as_raw_fd(), FBIOGET_VSCREENINFO as _, &mut var).is_ok()
            && var.xres as usize == self.width
            && var.yres as usize == self.height
            && var.bits_per_pixel == self.bpp
            && var.yoffset as usize == self.yoffset
    }
}

fn pack(shifts: &[Bitfield; 3], c: u32) -> u32 {
    let ch = [(c >> 16) & 255, (c >> 8) & 255, c & 255];
    let mut v = 0;
    for (i, f) in shifts.iter().enumerate() {
        let bits = f.length.clamp(1, 8);
        v |= (ch[i] >> (8 - bits)) << f.offset;
    }
    v
}

/// One physical screen, whatever drives it.
pub enum Screen {
    Drm(Drm),
    Fb(Fb),
}

impl Screen {
    /// Open the first usable device. DRM first, then fbdev.
    /// A DRM device exists (it may not be usable yet).
    pub fn drm_present(dev: &Path) -> bool {
        (0..8).any(|i| dev.join(format!("dri/card{i}")).exists())
    }

    pub fn open(dev: &Path) -> io::Result<Screen> {
        let mut last = io::Error::new(io::ErrorKind::NotFound, "no display device");
        // SPUTNIK_DISPLAY=fbdev skips KMS: for tests and odd drivers.
        let fbdev_only = std::env::var_os("SPUTNIK_DISPLAY").is_some_and(|v| v == "fbdev");
        for i in 0..if fbdev_only { 0 } else { 8 } {
            let p: PathBuf = dev.join(format!("dri/card{i}"));
            if !p.exists() {
                continue;
            }
            match Drm::open(&p) {
                Ok(d) => return Ok(Screen::Drm(d)),
                Err(e) => last = e,
            }
        }
        let p = dev.join("fb0");
        if p.exists() {
            return Fb::open(&p).map(Screen::Fb);
        }
        Err(last)
    }

    pub fn sizes(&self) -> Vec<(usize, usize)> {
        match self {
            Screen::Drm(d) => d.outputs.iter().map(|o| (o.width, o.height)).collect(),
            Screen::Fb(f) => vec![(f.width, f.height)],
        }
    }

    pub fn alive(&self) -> bool {
        match self {
            Screen::Drm(d) => d.alive(),
            Screen::Fb(f) => f.alive(),
        }
    }

    /// The framebuffer device is only a stand-in until a KMS driver is up.
    pub fn is_fbdev(&self) -> bool {
        matches!(self, Screen::Fb(_))
    }

    /// One line per output, for `--preview` and bug reports.
    pub fn describe(&self) -> String {
        match self {
            Screen::Drm(d) => d
                .outputs
                .iter()
                .map(|o| {
                    format!(
                        "drm: connector {} crtc {} {}x{} pitch {} fb {}",
                        o.connector, o.crtc_id, o.width, o.height, o.pitch, o.fb_id
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Screen::Fb(f) => format!(
                "fbdev: {}x{} stride {} bpp {} yoffset {} rgb offsets {}/{}/{}",
                f.width,
                f.height,
                f.stride,
                f.bpp,
                f.yoffset,
                f.shifts[0].offset,
                f.shifts[1].offset,
                f.shifts[2].offset
            ),
        }
    }

    /// Copy `rect` of `src` (width `src_w`, XRGB) to output `i`.
    pub fn present(&mut self, i: usize, src: &[u32], src_w: usize, rect: Rect) -> io::Result<()> {
        match self {
            Screen::Drm(d) => {
                let fd = d.file.as_raw_fd();
                let o = &mut d.outputs[i];
                let rect = rect.clamp(o.width.min(src_w), o.height);
                if rect.is_empty() {
                    return Ok(());
                }
                let pitch = o.pitch;
                let buf = o.map.as_mut().expect("mapped").bytes();
                for y in rect.y0..rect.y1 {
                    let row = &src[y * src_w + rect.x0..y * src_w + rect.x1];
                    let dst = &mut buf[y * pitch + rect.x0 * 4..y * pitch + rect.x1 * 4];
                    for (d4, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(row) {
                        d4.copy_from_slice(&s.to_le_bytes());
                    }
                }
                let mut clip = ClipRect {
                    x1: rect.x0 as u16,
                    y1: rect.y0 as u16,
                    x2: rect.x1 as u16,
                    y2: rect.y1 as u16,
                };
                let mut dirty = FbDirty {
                    fb_id: o.fb_id,
                    num_clips: 1,
                    clips_ptr: &mut clip as *mut ClipRect as u64,
                    ..Default::default()
                };
                match sys::ioctl_ptr(fd, DIRTY_FB as _, &mut dirty) {
                    Err(e) if e.raw_os_error() == Some(19) => Err(e), // ENODEV
                    _ => Ok(()),
                }
            }
            Screen::Fb(f) => {
                if !f.alive() {
                    return Err(io::Error::from_raw_os_error(19)); // ENODEV
                }
                let rect = rect.clamp(f.width.min(src_w), f.height);
                let (stride, bpp, yoff) = (f.stride, f.bpp, f.yoffset);
                let shifts = f.shifts;
                let buf = f.map.bytes();
                for y in rect.y0..rect.y1 {
                    for x in rect.x0..rect.x1 {
                        let v = pack(&shifts, src[y * src_w + x]);
                        let o = (y + yoff) * stride + x * (bpp as usize / 8);
                        if bpp == 32 {
                            buf[o..o + 4].copy_from_slice(&v.to_le_bytes());
                        } else {
                            buf[o..o + 2].copy_from_slice(&(v as u16).to_le_bytes());
                        }
                    }
                }
                Ok(())
            }
        }
    }
}
