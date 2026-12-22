// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Thin wrappers around the few C library calls std does not offer
//! (ioctl, mmap, poll, fork, signals). Everything else uses std.

use std::ffi::{c_int, c_long, c_ulong, c_void};
use std::io;
use std::os::fd::RawFd;
use std::sync::atomic::{AtomicI32, Ordering};

extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        off: i64,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn poll(fds: *mut PollFd, n: c_ulong, timeout: c_int) -> c_int;
    fn fork() -> c_int;
    fn setsid() -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn signal(sig: c_int, handler: usize) -> usize;
    fn clock_gettime(clock: c_int, ts: *mut Timespec) -> c_int;
    fn _exit(code: c_int) -> !;
}

#[repr(C)]
struct Timespec {
    sec: c_long,
    nsec: c_long,
}

#[repr(C)]
pub struct PollFd {
    pub fd: c_int,
    pub events: i16,
    pub revents: i16,
}

pub const POLLIN: i16 = 1;
pub const SIGHUP: c_int = 1;
pub const SIGINT: c_int = 2;
pub const SIGKILL: c_int = 9;
pub const SIGPIPE: c_int = 13;
pub const SIGTERM: c_int = 15;
pub const SIGUSR1: c_int = 10;
const SIG_IGN: usize = 1;

const IOC_WRITE: c_ulong = 1;
const IOC_READ: c_ulong = 2;

pub const fn iowr(ty: u8, nr: u8, size: usize) -> c_ulong {
    ((IOC_READ | IOC_WRITE) << 30)
        | ((size as c_ulong) << 16)
        | ((ty as c_ulong) << 8)
        | nr as c_ulong
}

pub const fn io(ty: u8, nr: u8) -> c_ulong {
    ((ty as c_ulong) << 8) | nr as c_ulong
}

/// ioctl with a pointer argument. `T` must be the exact kernel struct.
pub fn ioctl_ptr<T>(fd: RawFd, req: c_ulong, arg: &mut T) -> io::Result<()> {
    loop {
        // SAFETY: `arg` is a valid, exclusively borrowed struct of the size
        // the request encodes; the kernel reads/writes only within it.
        let r = unsafe { ioctl(fd, req, arg as *mut T as *mut c_void) };
        if r >= 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

/// ioctl with an integer argument (VT and KD requests).
pub fn ioctl_int(fd: RawFd, req: c_ulong, arg: c_ulong) -> io::Result<()> {
    loop {
        // SAFETY: integer-argument request; no memory is passed.
        let r = unsafe { ioctl(fd, req, arg) };
        if r >= 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

/// A shared, writable mapping of a device buffer.
pub struct Mapping {
    ptr: *mut u8,
    len: usize,
}

impl Mapping {
    pub fn new(fd: RawFd, len: usize, offset: u64) -> io::Result<Mapping> {
        // SAFETY: fresh mapping chosen by the kernel; checked for MAP_FAILED.
        let p = unsafe { mmap(std::ptr::null_mut(), len, 1 | 2, 1, fd, offset as i64) };
        if p as isize == -1 || p.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Mapping {
            ptr: p as *mut u8,
            len,
        })
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: the mapping is `len` bytes long and lives as long as self.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: unmapping exactly what mmap returned.
        unsafe { munmap(self.ptr as *mut c_void, self.len) };
    }
}

/// Wait until `fd` is readable or `timeout_ms` passed. Returns true when
/// readable. Signals end the wait early (false).
pub fn wait_readable(fd: Option<RawFd>, timeout_ms: i32) -> bool {
    let mut p = PollFd {
        fd: fd.unwrap_or(-1),
        events: POLLIN,
        revents: 0,
    };
    // SAFETY: one valid pollfd; negative fds are ignored by poll.
    let r = unsafe { poll(&mut p, 1, timeout_ms.max(0)) };
    r > 0 && p.revents & POLLIN != 0
}

/// Seconds on the monotonic clock.
pub fn now() -> f64 {
    let mut ts = Timespec { sec: 0, nsec: 0 };
    // SAFETY: CLOCK_MONOTONIC (1) with a valid out-pointer.
    unsafe { clock_gettime(1, &mut ts) };
    ts.sec as f64 + ts.nsec as f64 * 1e-9
}

static STOP: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_signal(sig: c_int) {
    STOP.store(sig, Ordering::SeqCst);
}

/// SIGTERM, SIGINT and SIGHUP end the splash cleanly, SIGUSR1 hands the
/// screen over to the next instance; SIGPIPE is ignored.
pub fn install_signal_handlers() {
    // SAFETY: the handler only stores into an atomic (async-signal-safe).
    unsafe {
        for s in [SIGTERM, SIGINT, SIGHUP, SIGUSR1] {
            signal(s, on_signal as *const () as usize);
        }
        signal(SIGPIPE, SIG_IGN);
    }
}

pub fn stop_requested() -> Option<i32> {
    match STOP.load(Ordering::SeqCst) {
        0 => None,
        s => Some(s),
    }
}

/// Detach into the background: returns true in the child.
pub fn daemonize() -> io::Result<bool> {
    // SAFETY: called before any thread exists; the parent only exits.
    let pid = unsafe { fork() };
    if pid < 0 {
        return Err(io::Error::last_os_error());
    }
    if pid > 0 {
        return Ok(false);
    }
    // SAFETY: plain syscall in the child.
    unsafe { setsid() };
    Ok(true)
}

pub fn send_signal(pid: i32, sig: c_int) -> bool {
    // SAFETY: plain syscall; pid comes from our own pid file and is > 1.
    pid > 1 && unsafe { kill(pid, sig) } == 0
}

pub fn process_alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks existence.
    pid > 1 && unsafe { kill(pid, 0) } == 0
}

pub const SIGBUS: c_int = 7;
pub const SIGSEGV: c_int = 11;
const KDSETMODE: c_ulong = 0x4B3A;
const VT_ACTIVATE: c_ulong = 0x5606;

static CRASH_TTY: AtomicI32 = AtomicI32::new(-1);
static CRASH_VT: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_crash(_sig: c_int) {
    // Only syscalls here: give the console back, then leave.
    let fd = CRASH_TTY.load(Ordering::SeqCst);
    let vt = CRASH_VT.load(Ordering::SeqCst);
    // SAFETY: async-signal-safe syscalls on a descriptor we own.
    unsafe {
        if fd >= 0 {
            ioctl(fd, KDSETMODE, 0 as c_ulong);
            if vt > 0 {
                ioctl(fd, VT_ACTIVATE, vt as c_ulong);
            }
        }
        _exit(70);
    }
}

/// If the process faults (e.g. the display device vanished under a
/// mapping), switch the VT back to text mode before dying.
pub fn install_crash_handler(tty: RawFd, back_to: u16) {
    CRASH_TTY.store(tty, Ordering::SeqCst);
    CRASH_VT.store(back_to as i32, Ordering::SeqCst);
    // SAFETY: the handler is async-signal-safe (see above).
    unsafe {
        signal(SIGBUS, on_crash as *const () as usize);
        signal(SIGSEGV, on_crash as *const () as usize);
    }
}

pub fn clear_crash_handler() {
    CRASH_TTY.store(-1, Ordering::SeqCst);
}
