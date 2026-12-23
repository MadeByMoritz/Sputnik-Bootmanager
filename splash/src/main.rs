// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! sputnik-splash: the PinkStarOS boot and shutdown splash.
//!
//! Runs only when the kernel command line has `splash` (and neither
//! `nosplash` nor `sputnik.splash=0`), never next to Plymouth, never in
//! rescue/emergency/single-user boots. Ends on SIGTERM (`--quit`), on Esc,
//! when another program switches the VT, when a password prompt appears,
//! when a Sanctuary restore is pending, and after a timeout. Text mode
//! always comes back.

mod display;
mod font;
mod i18n;
mod png;
mod scene;
mod sys;
mod vt;

use display::{Rect, Screen};
use i18n::{Lang, Mode};
use scene::{Fonts, Scene, Style, Texts};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VERSION: &str = env!("SPUTNIK_VERSION");
const FPS: f64 = 30.0;
/// The splash never stays longer than this; then the console shows.
const BOOT_TIMEOUT: f64 = 120.0;
const SHUTDOWN_TIMEOUT: f64 = 300.0;

const HELP: &str = "\
Usage: sputnik-splash --boot [--daemon] [--initramfs]
       sputnik-splash --shutdown poweroff|reboot|halt|kexec [--daemon]
       sputnik-splash --quit
       sputnik-splash --handoff
       sputnik-splash --preview SECONDS [--mode ...] [--lang ...] [--style ...]
       sputnik-splash --status
       sputnik-splash --print-config
       sputnik-splash --render FILE.png [--size WxH] [--time SECONDS]
                      [--mode boot|poweroff|reboot|halt] [--lang de|en]
                      [--style default|contrast]
       sputnik-splash --version | --help

The PinkStarOS splash: a slowly turning 3D star with Sputnik on its orbit.
It starts only with `splash` on the kernel command line and never together
with Plymouth. Esc shows the boot messages. `--quit` ends it and gives the
console back; `--handoff` (initramfs) ends it and leaves the screen to the
splash of the running system. Exit status: 0 ok (also when the splash chose not to run),
2 usage error, 1 other error.
";

/// Paths, overridable for tests (`SPUTNIK_ROOT` prefixes /proc, /etc, /run,
/// /dev, /usr, /bin, /sbin only in `--status` and `--print-config`).
struct Paths {
    root: PathBuf,
}

impl Paths {
    fn from_env(allow_override: bool) -> Paths {
        let root = match std::env::var_os("SPUTNIK_ROOT") {
            Some(r) if allow_override => PathBuf::from(r),
            _ => PathBuf::from("/"),
        };
        Paths { root }
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.root.join(rel.trim_start_matches('/'))
    }
    fn run(&self) -> PathBuf {
        self.p("/run/sputnik")
    }
    fn dev(&self) -> PathBuf {
        self.p("/dev")
    }
}

fn read_small(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 64 * 1024 {
        return None;
    }
    fs::read_to_string(path).ok()
}

struct Cmdline(Vec<String>);

impl Cmdline {
    fn read(paths: &Paths) -> Cmdline {
        let s = read_small(&paths.p("/proc/cmdline")).unwrap_or_default();
        Cmdline(s.split_whitespace().map(str::to_owned).collect())
    }
    fn has(&self, w: &str) -> bool {
        self.0.iter().any(|a| a == w)
    }
    fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .rev()
            .find_map(|a| a.strip_prefix(key)?.strip_prefix('='))
    }
}

/// Why the splash will not run, if it will not.
fn refusal(paths: &Paths, cmd: &Cmdline) -> Option<&'static str> {
    if !cmd.has("splash") {
        return Some("the kernel command line has no 'splash'");
    }
    if cmd.has("nosplash") || matches!(cmd.get("sputnik.splash"), Some("0" | "off" | "no")) {
        return Some("disabled on the kernel command line");
    }
    if cmd.has("single")
        || cmd.has("emergency")
        || cmd.has("rescue")
        || cmd.has("S")
        || cmd.has("1")
    {
        return Some("single-user, rescue or emergency boot");
    }
    if let Some(u) = cmd.get("systemd.unit") {
        if u.starts_with("rescue") || u.starts_with("emergency") {
            return Some("single-user, rescue or emergency boot");
        }
    }
    for p in [
        "/usr/sbin/plymouthd",
        "/sbin/plymouthd",
        "/bin/plymouth",
        "/usr/bin/plymouth",
    ] {
        if paths.p(p).exists() {
            return Some("Plymouth is installed; it owns 'splash'");
        }
    }
    if paths.run().join("disabled").exists() {
        return Some("turned off for this boot (Esc, timeout or password prompt)");
    }
    None
}

#[derive(Clone, Copy)]
struct Config {
    lang: Lang,
    style: Style,
}

fn parse_style(s: &str) -> Option<Style> {
    match s {
        "default" => Some(Style::Default),
        "contrast" => Some(Style::Contrast),
        _ => None,
    }
}

fn key_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().rev().find_map(|l| {
        let l = l.trim();
        let v = l.strip_prefix(key)?.trim_start();
        let v = v.strip_prefix('=').or_else(|| v.strip_prefix(':'))?;
        Some(v.trim().trim_matches('"'))
    })
}

/// The system language as Orbit sets it (Settings → Language and region
/// changes the system locale along with it): `LC_ALL`, then `LC_MESSAGES`,
/// then `LANG`, from /etc/default/locale, else /etc/locale.conf. None when
/// the system names none; the caller then takes English.
fn system_lang(paths: &Paths) -> Option<Lang> {
    for file in ["/etc/default/locale", "/etc/locale.conf"] {
        let Some(t) = read_small(&paths.p(file)) else {
            continue;
        };
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Some(l) = key_value(&t, key).and_then(i18n::from_locale) {
                return Some(l);
            }
        }
    }
    None
}

/// Only a fixed choice counts; `auto` follows the system.
fn fixed_lang(v: &str) -> Option<Lang> {
    match v {
        "de" => Some(Lang::De),
        "en" => Some(Lang::En),
        _ => None,
    }
}

/// Language and style: command line (update-grub puts the language there,
/// so it follows the system without a new initramfs), the initramfs copy,
/// the GRUB theme's settings (so boot menu and splash match), the system
/// locale, English.
fn config(paths: &Paths, cmd: &Cmdline) -> Config {
    let mut lang = None;
    let mut style = None;
    if let Some(l) = cmd.get("sputnik.lang") {
        lang = i18n::from_locale(l);
    }
    if let Some(s) = cmd.get("sputnik.style") {
        style = parse_style(s);
    }
    if let Some(t) = read_small(&paths.p("/etc/sputnik/splash.conf")) {
        lang = lang.or_else(|| key_value(&t, "lang").and_then(i18n::from_locale));
        style = style.or_else(|| key_value(&t, "style").and_then(parse_style));
    }
    if let Some(t) = read_small(&paths.p("/etc/default/grub.d/sputnik.cfg")) {
        lang = lang.or_else(|| key_value(&t, "# sputnik-lang").and_then(fixed_lang));
        style = style.or_else(|| key_value(&t, "# sputnik-style").and_then(parse_style));
    }
    lang = lang.or_else(|| system_lang(paths));
    Config {
        lang: lang.unwrap_or(Lang::En),
        style: style.unwrap_or(Style::Default),
    }
}

fn texts(lang: Lang, mode: Mode) -> Texts {
    Texts {
        title: "PinkStarOS".into(),
        status: i18n::status(lang, mode).map(str::to_owned),
        hint: Some(i18n::hint(lang, mode).to_owned()),
    }
}

// --- state for --quit ---------------------------------------------------

#[derive(Clone, Copy)]
struct State {
    pid: i32,
    vt: u16,
    orig: u16,
    /// CLOCK_MONOTONIC second the animation started. The splash of the
    /// running system continues from here instead of turning the star back
    /// to its start position.
    start: Option<f64>,
}

fn write_state(paths: &Paths, st: &State) {
    let dir = paths.run();
    let _ = fs::create_dir_all(&dir);
    let tmp = dir.join("splash.state.tmp");
    if let Ok(mut f) = fs::File::create(&tmp) {
        let _ = writeln!(f, "pid={}\nvt={}\norig={}", st.pid, st.vt, st.orig);
        if let Some(start) = st.start {
            let _ = writeln!(f, "start={start:.6}");
        }
        let _ = fs::rename(&tmp, dir.join("splash.state"));
    }
}

fn read_state(paths: &Paths) -> Option<State> {
    let t = read_small(&paths.run().join("splash.state"))?;
    let num = |k: &str| key_value(&t, k).and_then(|v| v.parse::<i64>().ok());
    Some(State {
        pid: num("pid")?.clamp(0, i32::MAX as i64) as i32,
        vt: num("vt").unwrap_or(0).clamp(0, 63) as u16,
        orig: num("orig").unwrap_or(0).clamp(0, 63) as u16,
        start: key_value(&t, "start")
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0),
    })
}

fn mark_disabled(paths: &Paths) {
    let _ = fs::create_dir_all(paths.run());
    let _ = fs::write(paths.run().join("disabled"), b"");
}

/// End a running splash and make sure the console is back in text mode.
fn quit(paths: &Paths) -> u8 {
    let Some(st) = read_state(paths) else {
        return 0;
    };
    if st.pid > 1 && st.pid != std::process::id() as i32 && sys::process_alive(st.pid) {
        sys::send_signal(st.pid, sys::SIGTERM);
        let start = sys::now();
        while sys::process_alive(st.pid) && sys::now() - start < 3.0 {
            sys::wait_readable(None, 20);
        }
        if sys::process_alive(st.pid) {
            sys::send_signal(st.pid, sys::SIGKILL);
            sys::wait_readable(None, 50);
        }
    }
    // Whatever happened to the process: text mode back, splash VT left.
    if st.vt != 0 {
        vt::restore(&paths.dev(), st.vt, st.orig);
    }
    let _ = fs::remove_file(paths.run().join("splash.state"));
    0
}

/// End the initramfs splash without giving the console back: the splash
/// of the running system continues on the same VT. Falls back to `quit`.
fn handoff(paths: &Paths) -> u8 {
    let Some(st) = read_state(paths) else {
        return 0;
    };
    if sys::process_alive(st.pid) && sys::send_signal(st.pid, sys::SIGUSR1) {
        let start = sys::now();
        while sys::process_alive(st.pid) && sys::now() - start < 2.0 {
            sys::wait_readable(None, 20);
        }
        if !sys::process_alive(st.pid) {
            return 0;
        }
    }
    quit(paths)
}

// --- the running splash ---------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum End {
    Signal,
    Handoff,
    Escape,
    VtLeft,
    Prompt,
    Restore,
    Timeout,
    NoDisplay,
}

impl End {
    /// Why the splash left on its own; None when it was asked to.
    fn reason(self) -> Option<&'static str> {
        match self {
            End::Signal | End::Handoff => None,
            End::Escape => Some("Esc pressed"),
            End::VtLeft => Some("another console was switched to"),
            End::Prompt => Some("a password prompt is waiting"),
            End::Restore => Some("a Sanctuary restore is pending"),
            End::Timeout => Some("time limit reached"),
            End::NoDisplay => Some("the display went away"),
        }
    }
}

fn password_prompt_waiting(run_dir: &Path) -> bool {
    fs::read_dir(run_dir.join("systemd/ask-password"))
        .map(|d| {
            d.flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("ask."))
        })
        .unwrap_or(false)
}

fn open_screen(dev: &Path, wait: f64) -> Option<Screen> {
    let start = sys::now();
    loop {
        if let Ok(s) = Screen::open(dev) {
            return Some(s);
        }
        if sys::now() - start >= wait || sys::stop_requested().is_some() {
            return None;
        }
        sys::wait_readable(None, 100);
    }
}

/// When the animation began: a splash handed over from the initramfs keeps
/// turning from where it was; anything else starts now.
fn anim_start(prev: Option<&State>, now: f64) -> f64 {
    prev.and_then(|s| s.start)
        .filter(|&s| s <= now && now - s < BOOT_TIMEOUT)
        .unwrap_or(now)
}

fn run(paths: &Paths, mode: Mode, daemon: bool, initramfs: bool) -> u8 {
    let cmd = Cmdline::read(paths);
    // A splash handed over from the initramfs leaves its VT and the VT to
    // return to in the state file.
    let prev = read_state(paths).filter(|s| !sys::process_alive(s.pid));
    if let Some(why) = refusal(paths, &cmd) {
        eprintln!("sputnik-splash: not starting: {why}");
        if prev.is_some() {
            quit(paths);
        }
        return 0;
    }
    let cfg = config(paths, &cmd);
    if daemon {
        match sys::daemonize() {
            Ok(true) => {}
            Ok(false) => return 0,
            Err(e) => {
                eprintln!("sputnik-splash: {e}");
                return 1;
            }
        }
    }
    sys::install_signal_handlers();
    let pid = std::process::id() as i32;
    let start = anim_start(prev.as_ref(), sys::now());
    write_state(
        paths,
        &State {
            pid,
            vt: 0,
            orig: 0,
            start: Some(start),
        },
    );
    let dev = paths.dev();
    let back_to = prev
        .map(|s| s.orig)
        .filter(|&o| o != 0 && o != vt::SPLASH_VT);
    let timeout = if mode == Mode::Boot {
        BOOT_TIMEOUT
    } else {
        SHUTDOWN_TIMEOUT
    };
    let end = show(
        paths, &dev, mode, cfg, initramfs, pid, back_to, start, timeout,
    );
    if let Some(why) = end.reason() {
        // Goes to the journal: the one trace of why the splash left early.
        eprintln!("sputnik-splash: ended: {why}");
    }
    match end {
        End::Escape | End::Timeout | End::Prompt | End::Restore => mark_disabled(paths),
        End::Handoff => return 0, // the state stays for the next instance
        End::NoDisplay => {
            // Nothing drawn here; a handed-over VT must not stay dark.
            if let Some(p) = prev {
                vt::restore(&dev, p.vt, p.orig);
            }
        }
        _ => {}
    }
    // Only remove the state if it is still ours (a new instance may run).
    if read_state(paths).is_some_and(|s| s.pid == pid) {
        let _ = fs::remove_file(paths.run().join("splash.state"));
    }
    0
}

#[allow(clippy::too_many_arguments)]
fn show(
    paths: &Paths,
    dev: &Path,
    mode: Mode,
    cfg: Config,
    initramfs: bool,
    pid: i32,
    back_to: Option<u16>,
    start: f64,
    timeout: f64,
) -> End {
    // The GPU driver may still be loading: wait a little for a device.
    let Some(first) = open_screen(dev, 5.0) else {
        return End::NoDisplay;
    };
    if std::env::var_os("SPUTNIK_DEBUG").is_some() {
        eprintln!("{}", first.describe());
    }
    let mut screen = Some(first);
    let mut vt = match vt::Vt::take(dev, vt::SPLASH_VT) {
        Ok(mut v) => {
            if v.orig == v.num {
                v.orig = back_to.unwrap_or(1);
            }
            Some(v)
        }
        Err(e) => {
            // Without a VT we would draw over a live console: do not.
            eprintln!("sputnik-splash: no VT: {e}");
            return End::NoDisplay;
        }
    };
    if let Some(v) = &vt {
        write_state(
            paths,
            &State {
                pid,
                vt: v.num,
                orig: v.orig,
                start: Some(start),
            },
        );
    }
    let fonts = Fonts::embedded();
    let texts = texts(cfg.lang, mode);
    let mut scenes: Vec<Scene> = Vec::new();
    // New screens (first open, firmware framebuffer handed to the GPU
    // driver) start with the current frame, never with the first one.
    let build = |screen: &mut Screen, scenes: &mut Vec<Scene>| {
        scenes.clear();
        let t = (sys::now() - start).max(0.0);
        for (i, (w, h)) in screen.sizes().into_iter().enumerate() {
            let mut s = Scene::new(w, h, cfg.style, &texts, &fonts);
            s.render(t);
            let _ = screen.present(i, &s.frame, w, Rect::full(w, h));
            scenes.push(s);
        }
    };
    build(screen.as_mut().unwrap(), &mut scenes);

    let restore_flag = Path::new("/root/var/lib/sanctuary-points/pending/order");
    let run_root = paths.p("/run");
    let mut last_check = f64::NEG_INFINITY;
    let mut next_drm_try = 0.0;
    let end = loop {
        let frame_start = sys::now();
        let t = (frame_start - start).max(0.0);
        match sys::stop_requested() {
            Some(sys::SIGUSR1) => break End::Handoff,
            Some(_) => break End::Signal,
            None => {}
        }
        if t > timeout {
            break End::Timeout;
        }
        if t - last_check >= 0.25 {
            last_check = t;
            if let Some(v) = &vt {
                if !v.is_active() {
                    break End::VtLeft;
                }
            }
            if password_prompt_waiting(&run_root) {
                break End::Prompt;
            }
            if initramfs && restore_flag.exists() {
                break End::Restore;
            }
            if !screen.as_ref().is_some_and(Screen::alive) {
                // The firmware framebuffer handed over to the real GPU
                // driver (or the device went away): open whatever is there now.
                screen = None;
                match open_screen(dev, 3.0) {
                    Some(s) => {
                        let s = screen.insert(s);
                        build(s, &mut scenes);
                    }
                    None => break End::NoDisplay,
                }
            } else if std::env::var_os("SPUTNIK_DISPLAY").is_none()
                && screen.as_ref().is_some_and(Screen::is_fbdev)
                && t >= next_drm_try
                && Screen::drm_present(dev)
            {
                // A KMS driver came up next to the framebuffer: prefer it.
                next_drm_try = t + 2.0;
                if let Ok(s) = Screen::open(dev) {
                    if !s.is_fbdev() {
                        screen = Some(s);
                        build(screen.as_mut().unwrap(), &mut scenes);
                    }
                }
            }
        }
        for (i, s) in scenes.iter_mut().enumerate() {
            let r = s.render(t);
            let ok = screen
                .as_mut()
                .is_some_and(|sc| sc.present(i, &s.frame, s.width, r).is_ok());
            if !ok {
                last_check = f64::NEG_INFINITY; // re-check the device next round
            }
        }
        let spent = sys::now() - frame_start;
        let wait = (1.0 / FPS - spent).max(0.004);
        let fd = vt.as_ref().map(|v| v.fd());
        if sys::wait_readable(fd, (wait * 1000.0) as i32) {
            if let Some(v) = vt.as_mut() {
                if v.escape_pressed() {
                    break End::Escape;
                }
            }
        }
    };
    drop(scenes);
    drop(screen);
    if let Some(mut v) = vt.take() {
        match end {
            End::VtLeft => v.release(false),
            End::Handoff => v.hand_over(),
            End::Prompt => {
                // The prompt is written to the console in front (ours):
                // show it here, and go back once it was answered.
                v.text_mode();
                while password_prompt_waiting(&run_root) && sys::stop_requested().is_none() {
                    sys::wait_readable(None, 200);
                }
                v.release(true);
            }
            _ => v.release(true),
        }
    }
    end
}

fn render_file(out: &Path, w: usize, h: usize, t: f64, mode: Mode, lang: Lang, style: Style) -> u8 {
    let fonts = Fonts::embedded();
    let mut s = Scene::new(w, h, style, &texts(lang, mode), &fonts);
    s.render(t);
    match png::write(out, w, h, &s.frame) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("sputnik-splash: {}: {e}", out.display());
            1
        }
    }
}

fn usage(msg: &str) -> ExitCode {
    eprintln!("sputnik-splash: {msg}\nTry 'sputnik-splash --help'.");
    ExitCode::from(2)
}

/// Show the splash now for a few seconds, whatever the kernel command line
/// says: to try a style or language, and for bug reports.
fn preview(paths: &Paths, mode: Mode, cfg: Config, secs: f64) -> u8 {
    if read_state(paths).is_some_and(|s| sys::process_alive(s.pid)) {
        eprintln!("sputnik-splash: a splash is already running");
        return 1;
    }
    sys::install_signal_handlers();
    let pid = std::process::id() as i32;
    let dev = paths.dev();
    let end = show(paths, &dev, mode, cfg, false, pid, None, sys::now(), secs);
    if read_state(paths).is_some_and(|s| s.pid == pid) {
        let _ = fs::remove_file(paths.run().join("splash.state"));
    }
    match end {
        End::NoDisplay => {
            eprintln!("sputnik-splash: no display or no VT");
            1
        }
        _ => 0,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = arguments().skip(1).collect();
    let mut action: Option<&str> = None;
    let mut mode = Mode::Boot;
    let (mut daemon, mut initramfs) = (false, false);
    let mut out: Option<PathBuf> = None;
    let (mut w, mut h) = (1920usize, 1080usize);
    let mut t = 1.0f64;
    let mut lang: Option<Lang> = None;
    let mut style: Option<Style> = None;
    let mut secs = 0.0f64;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match a.as_str() {
            "--help" | "-h" => {
                print!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "--version" => {
                println!("sputnik-splash {VERSION}");
                return ExitCode::SUCCESS;
            }
            "--boot" | "--quit" | "--handoff" | "--status" | "--print-config"
                if action.is_none() =>
            {
                action = Some(a.as_str())
            }
            "--shutdown" if action.is_none() => {
                action = Some("--shutdown");
                let v = match value("--shutdown") {
                    Ok(v) => v,
                    Err(e) => return usage(&e),
                };
                mode = match Mode::parse(&v) {
                    Some(m) if m != Mode::Boot => m,
                    _ => return usage("--shutdown takes poweroff, reboot, halt or kexec"),
                };
            }
            "--render" if action.is_none() => {
                action = Some("--render");
                match value("--render") {
                    Ok(v) => out = Some(PathBuf::from(v)),
                    Err(e) => return usage(&e),
                }
            }
            "--preview" if action.is_none() => {
                action = Some("--preview");
                match value("--preview").map(|v| v.parse::<f64>()) {
                    Ok(Ok(v)) if (1.0..=600.0).contains(&v) => secs = v,
                    _ => return usage("--preview takes seconds (1 to 600)"),
                }
            }
            "--daemon" => daemon = true,
            "--initramfs" => initramfs = true,
            "--size" => {
                let v = match value("--size") {
                    Ok(v) => v,
                    Err(e) => return usage(&e),
                };
                let parsed = v
                    .split_once('x')
                    .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
                match parsed {
                    Some((a, b)) if (320..=8192).contains(&a) && (200..=8192).contains(&b) => {
                        (w, h) = (a, b)
                    }
                    _ => return usage("--size takes WIDTHxHEIGHT (320x200 to 8192x8192)"),
                }
            }
            "--time" => match value("--time").map(|v| v.parse::<f64>()) {
                Ok(Ok(v)) if v.is_finite() && v >= 0.0 => t = v,
                _ => return usage("--time takes seconds"),
            },
            "--mode" => match value("--mode").map(|v| Mode::parse(&v)) {
                Ok(Some(m)) => mode = m,
                _ => return usage("--mode takes boot, poweroff, reboot or halt"),
            },
            "--lang" => match value("--lang").as_deref() {
                Ok("de") => lang = Some(Lang::De),
                Ok("en") => lang = Some(Lang::En),
                _ => return usage("--lang takes de or en"),
            },
            "--style" => match value("--style").map(|v| parse_style(&v)) {
                Ok(Some(s)) => style = Some(s),
                _ => return usage("--style takes default or contrast"),
            },
            other => return usage(&format!("unknown argument '{other}'")),
        }
    }
    let code = match action {
        Some("--boot") | Some("--shutdown") => {
            run(&Paths::from_env(false), mode, daemon, initramfs)
        }
        Some("--quit") => quit(&Paths::from_env(false)),
        Some("--preview") => {
            let paths = Paths::from_env(false);
            let mut cfg = config(&paths, &Cmdline::read(&paths));
            cfg.lang = lang.unwrap_or(cfg.lang);
            cfg.style = style.unwrap_or(cfg.style);
            preview(&paths, mode, cfg, secs)
        }
        Some("--handoff") => handoff(&Paths::from_env(false)),
        Some("--status") => {
            let paths = Paths::from_env(true);
            let cmd = Cmdline::read(&paths);
            let cfg = config(&paths, &cmd);
            match refusal(&paths, &cmd) {
                None => println!("splash: on"),
                Some(why) => println!("splash: off ({why})"),
            }
            println!("lang: {}", if cfg.lang == Lang::De { "de" } else { "en" });
            println!(
                "style: {}",
                if cfg.style == Style::Contrast {
                    "contrast"
                } else {
                    "default"
                }
            );
            let running = read_state(&paths).is_some_and(|s| sys::process_alive(s.pid));
            println!("running: {}", if running { "yes" } else { "no" });
            0
        }
        Some("--print-config") => {
            let paths = Paths::from_env(true);
            let cfg = config(&paths, &Cmdline(Vec::new()));
            println!("lang={}", if cfg.lang == Lang::De { "de" } else { "en" });
            println!(
                "style={}",
                if cfg.style == Style::Contrast {
                    "contrast"
                } else {
                    "default"
                }
            );
            0
        }
        Some("--render") => {
            let paths = Paths::from_env(true);
            let cfg = config(&paths, &Cmdline(Vec::new()));
            render_file(
                out.as_deref().unwrap(),
                w,
                h,
                t,
                mode,
                lang.unwrap_or(cfg.lang),
                style.unwrap_or(cfg.style),
            )
        }
        _ => return usage(
            "choose --boot, --shutdown, --preview, --quit, --handoff, --status, --print-config or --render",
        ),
    };
    ExitCode::from(code)
}

/// The command line like `std::env::args`. That one ends the program with a
/// panic when an argument is not UTF-8; here such an argument arrives in a
/// readable form and is answered like any other unknown argument.
fn arguments() -> impl ExactSizeIterator<Item = String> {
    std::env::args_os().map(|argument| argument.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(cmdline: &str) -> (tempdir::Dir, Paths) {
        let d = tempdir::Dir::new();
        fs::create_dir_all(d.0.join("proc")).unwrap();
        fs::write(d.0.join("proc/cmdline"), cmdline).unwrap();
        let p = Paths { root: d.0.clone() };
        (d, p)
    }

    mod tempdir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Dir {
                use std::sync::atomic::{AtomicU32, Ordering};
                static N: AtomicU32 = AtomicU32::new(0);
                let p = std::env::temp_dir().join(format!(
                    "sputnik-splash-test-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::SeqCst)
                ));
                std::fs::create_dir_all(&p).unwrap();
                Dir(p)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn needs_splash_and_respects_opt_outs() {
        let (_d, p) = tree("BOOT_IMAGE=/vmlinuz root=UUID=x ro quiet");
        assert!(refusal(&p, &Cmdline::read(&p)).is_some());
        let (_d, p) = tree("root=UUID=x ro quiet splash");
        assert!(refusal(&p, &Cmdline::read(&p)).is_none());
        for bad in [
            "quiet splash nosplash",
            "splash sputnik.splash=0",
            "splash single",
            "splash systemd.unit=rescue.target",
            "splash emergency",
        ] {
            let (_d, p) = tree(bad);
            assert!(refusal(&p, &Cmdline::read(&p)).is_some(), "{bad}");
        }
    }

    #[test]
    fn never_next_to_plymouth_or_after_esc() {
        let (d, p) = tree("quiet splash");
        fs::create_dir_all(d.0.join("usr/sbin")).unwrap();
        fs::write(d.0.join("usr/sbin/plymouthd"), "").unwrap();
        assert!(refusal(&p, &Cmdline::read(&p))
            .unwrap()
            .contains("Plymouth"));
        let (_d, p) = tree("quiet splash");
        mark_disabled(&p);
        assert!(refusal(&p, &Cmdline::read(&p)).is_some());
    }

    #[test]
    fn config_follows_grub_theme_then_locale() {
        let (d, p) = tree("splash");
        fs::create_dir_all(d.0.join("etc/default/grub.d")).unwrap();
        fs::write(d.0.join("etc/default/locale"), "LANG=de_DE.UTF-8\n").unwrap();
        let c = config(&p, &Cmdline::read(&p));
        assert_eq!((c.lang, c.style), (Lang::De, Style::Default));
        fs::write(
            d.0.join("etc/default/grub.d/sputnik.cfg"),
            "# sputnik-lang: en\n# sputnik-style: contrast\n",
        )
        .unwrap();
        let c = config(&p, &Cmdline::read(&p));
        assert_eq!((c.lang, c.style), (Lang::En, Style::Contrast));
        let (_d2, p2) = tree("splash sputnik.lang=de sputnik.style=default");
        fs::create_dir_all(p2.p("/etc/default/grub.d")).unwrap();
        fs::write(
            p2.p("/etc/default/grub.d/sputnik.cfg"),
            "# sputnik-lang: en\n# sputnik-style: contrast\n",
        )
        .unwrap();
        let c = config(&p2, &Cmdline::read(&p2));
        assert_eq!((c.lang, c.style), (Lang::De, Style::Default));
    }

    #[test]
    fn language_follows_the_system_and_defaults_to_english() {
        // Nothing set anywhere: English.
        let (_d, p) = tree("splash");
        assert_eq!(config(&p, &Cmdline::read(&p)).lang, Lang::En);
        // "auto" in the GRUB settings follows the system locale.
        let (d, p) = tree("splash");
        fs::create_dir_all(d.0.join("etc/default/grub.d")).unwrap();
        fs::write(
            d.0.join("etc/default/grub.d/sputnik.cfg"),
            "# sputnik-lang: auto\n",
        )
        .unwrap();
        fs::write(d.0.join("etc/default/locale"), "LANG=de_DE.UTF-8\n").unwrap();
        assert_eq!(config(&p, &Cmdline::read(&p)).lang, Lang::De);
        fs::write(d.0.join("etc/default/locale"), "LANG=\"en_GB.UTF-8\"\n").unwrap();
        assert_eq!(config(&p, &Cmdline::read(&p)).lang, Lang::En);
        // LC_MESSAGES decides the language of messages, before LANG.
        fs::write(
            d.0.join("etc/default/locale"),
            "LANG=de_DE.UTF-8\nLC_MESSAGES=en_US.UTF-8\n",
        )
        .unwrap();
        assert_eq!(config(&p, &Cmdline::read(&p)).lang, Lang::En);
        // C/POSIX locales are English; /etc/locale.conf is the fallback.
        fs::remove_file(d.0.join("etc/default/locale")).unwrap();
        fs::write(d.0.join("etc/locale.conf"), "LANG=C.UTF-8\n").unwrap();
        assert_eq!(config(&p, &Cmdline::read(&p)).lang, Lang::En);
        fs::write(d.0.join("etc/locale.conf"), "LANG=de_CH.UTF-8\n").unwrap();
        assert_eq!(config(&p, &Cmdline::read(&p)).lang, Lang::De);
        // update-grub's sputnik.lang on the command line wins.
        let (d, p) = tree("quiet splash sputnik.lang=en");
        fs::create_dir_all(d.0.join("etc/default")).unwrap();
        fs::write(d.0.join("etc/default/locale"), "LANG=de_DE.UTF-8\n").unwrap();
        assert_eq!(config(&p, &Cmdline::read(&p)).lang, Lang::En);
    }

    #[test]
    fn animation_continues_after_the_handoff() {
        let st = |start| State {
            pid: 0,
            vt: 63,
            orig: 1,
            start,
        };
        // Handed over from the initramfs 3 s ago: keep that clock.
        assert_eq!(anim_start(Some(&st(Some(97.0))), 100.0), 97.0);
        // Nothing handed over, an old state or one from the future: now.
        assert_eq!(anim_start(None, 100.0), 100.0);
        assert_eq!(anim_start(Some(&st(None)), 100.0), 100.0);
        assert_eq!(
            anim_start(Some(&st(Some(100.0 - BOOT_TIMEOUT - 1.0))), 100.0),
            100.0
        );
        assert_eq!(anim_start(Some(&st(Some(150.0))), 100.0), 100.0);
    }

    #[test]
    fn state_roundtrip_and_quit_without_process() {
        let (_d, p) = tree("splash");
        write_state(
            &p,
            &State {
                pid: i32::MAX - 7,
                vt: 63,
                orig: 1,
                start: Some(12.5),
            },
        );
        let s = read_state(&p).unwrap();
        assert_eq!((s.vt, s.orig, s.start), (63, 1, Some(12.5)));
        // No such process and no VT device under the test root: quit only
        // cleans up.
        assert_eq!(quit(&p), 0);
        assert!(read_state(&p).is_none());
    }

    #[test]
    fn prompt_detection() {
        let (d, p) = tree("splash");
        let dir = d.0.join("run/systemd/ask-password");
        fs::create_dir_all(&dir).unwrap();
        assert!(!password_prompt_waiting(&p.p("/run")));
        fs::write(dir.join("ask.abc"), "").unwrap();
        assert!(password_prompt_waiting(&p.p("/run")));
    }
}
