// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Virtual terminal: the splash draws on its own VT in graphics mode, so
//! kernel and boot messages keep their text console. Whoever switches the
//! VT away (initramfs panic does `chvt 1`, the greeter activates VT 7)
//! ends the splash; text mode always comes back on exit.

use crate::sys;
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

const VT_GETSTATE: u64 = 0x5603;
const VT_ACTIVATE: u64 = 0x5606;
const KDSETMODE: u64 = 0x4B3A;
const KD_TEXT: u64 = 0;
const KD_GRAPHICS: u64 = 1;
const TCGETS: u64 = 0x5401;
const TCSETS: u64 = 0x5402;
const ICANON: u32 = 0o2;
const ECHO: u32 = 0o10;
const VTIME: usize = 5;
const VMIN: usize = 6;
const O_NONBLOCK: i32 = 0o4000;
const O_NOCTTY: i32 = 0o400;
const O_CLOEXEC: i32 = 0o2000000;

/// The splash VT: high, so it never meets getty (1-6) or the greeter (7).
pub const SPLASH_VT: u16 = 63;

#[repr(C)]
#[derive(Default)]
struct VtStat {
    active: u16,
    signal: u16,
    state: u16,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Termios {
    iflag: u32,
    oflag: u32,
    cflag: u32,
    lflag: u32,
    line: u8,
    cc: [u8; 19],
}

pub fn open_tty(dev: &Path, n: u16) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_NONBLOCK | O_NOCTTY | O_CLOEXEC)
        .open(dev.join(format!("tty{n}")))
}

pub fn active_vt(dev: &Path) -> io::Result<u16> {
    let tty0 = open_tty(dev, 0)?;
    let mut st = VtStat::default();
    sys::ioctl_ptr(tty0.as_raw_fd(), VT_GETSTATE as _, &mut st)?;
    Ok(st.active)
}

pub struct Vt {
    tty: File,
    pub num: u16,
    pub orig: u16,
    termios: Option<Termios>,
    released: bool,
}

impl Vt {
    pub fn take(dev: &Path, num: u16) -> io::Result<Vt> {
        let orig = active_vt(dev)?;
        let tty = open_tty(dev, num)?;
        let fd = tty.as_raw_fd();
        let mut t = Termios::default();
        let termios = sys::ioctl_ptr(fd, TCGETS as _, &mut t).ok().map(|_| t);
        if let Some(mut raw) = termios {
            raw.lflag &= !(ICANON | ECHO);
            raw.cc[VMIN] = 0;
            raw.cc[VTIME] = 0;
            let _ = sys::ioctl_ptr(fd, TCSETS as _, &mut raw);
        }
        let mut vt = Vt {
            tty,
            num,
            orig,
            termios,
            released: false,
        };
        sys::ioctl_int(fd, VT_ACTIVATE as _, num as _)?;
        // Wait (briefly) until the switch happened.
        let start = sys::now();
        while !vt.is_active() {
            if sys::now() - start > 1.5 {
                vt.release(false);
                return Err(io::Error::new(io::ErrorKind::TimedOut, "VT switch"));
            }
            sys::wait_readable(None, 20);
        }
        sys::ioctl_int(fd, KDSETMODE as _, KD_GRAPHICS as _)?;
        sys::install_crash_handler(fd, orig);
        Ok(vt)
    }

    pub fn fd(&self) -> RawFd {
        self.tty.as_raw_fd()
    }

    pub fn is_active(&self) -> bool {
        let mut st = VtStat::default();
        sys::ioctl_ptr(self.fd(), VT_GETSTATE as _, &mut st).is_ok() && st.active == self.num
    }

    /// True when Esc was pressed (alone, not as part of an arrow key).
    pub fn escape_pressed(&mut self) -> bool {
        let mut buf = [0u8; 64];
        let mut esc = false;
        while let Ok(n) = self.tty.read(&mut buf) {
            if n == 0 {
                break;
            }
            let b = &buf[..n];
            for (i, &c) in b.iter().enumerate() {
                if c == 0x1b && b.get(i + 1).is_none_or(|&nx| nx != b'[' && nx != b'O') {
                    esc = true;
                }
            }
        }
        esc
    }

    /// Text mode only, staying on this VT (for a password prompt that is
    /// being written here).
    pub fn text_mode(&mut self) {
        let _ = sys::ioctl_int(self.fd(), KDSETMODE as _, KD_TEXT as _);
    }

    /// Text mode and terminal settings back; switch to the original VT
    /// unless someone else already moved away.
    pub fn release(&mut self, switch_back: bool) {
        if self.released {
            return;
        }
        self.released = true;
        let fd = self.fd();
        let _ = sys::ioctl_int(fd, KDSETMODE as _, KD_TEXT as _);
        if let Some(mut t) = self.termios {
            let _ = sys::ioctl_ptr(fd, TCSETS as _, &mut t);
        }
        if switch_back && self.orig != 0 && self.orig != self.num && self.is_active() {
            let _ = sys::ioctl_int(fd, VT_ACTIVATE as _, self.orig as _);
        }
        sys::clear_crash_handler();
    }
}

impl Vt {
    /// Leave the VT as it is (graphics, in front) for the splash of the
    /// running system; only the terminal settings go back. `--quit`
    /// restores text mode should nobody take over.
    pub fn hand_over(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        if let Some(mut t) = self.termios {
            let _ = sys::ioctl_ptr(self.fd(), TCSETS as _, &mut t);
        }
        sys::clear_crash_handler();
    }
}

impl Drop for Vt {
    fn drop(&mut self) {
        self.release(true);
    }
}

/// Recovery path for `--quit` when the splash process is gone: put the
/// splash VT back into text mode and leave it if it is still in front.
pub fn restore(dev: &Path, num: u16, orig: u16) {
    if let Ok(tty) = open_tty(dev, num) {
        let fd = tty.as_raw_fd();
        let _ = sys::ioctl_int(fd, KDSETMODE as _, KD_TEXT as _);
        if orig != 0 && orig != num && active_vt(dev).ok() == Some(num) {
            let _ = sys::ioctl_int(fd, VT_ACTIVATE as _, orig as _);
        }
    }
}
