// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The few texts of the splash, German and English.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    De,
    En,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Boot,
    Poweroff,
    Reboot,
    Halt,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        Some(match s {
            "boot" => Mode::Boot,
            "poweroff" => Mode::Poweroff,
            "reboot" | "kexec" => Mode::Reboot,
            "halt" => Mode::Halt,
            _ => return None,
        })
    }
}

/// Status line under the title. Only real, known states: at shutdown
/// systemd tells which target runs; at boot there is no status text.
pub fn status(lang: Lang, mode: Mode) -> Option<&'static str> {
    Some(match (lang, mode) {
        (_, Mode::Boot) => return None,
        (Lang::De, Mode::Poweroff) => "Wird ausgeschaltet …",
        (Lang::En, Mode::Poweroff) => "Shutting down …",
        (Lang::De, Mode::Reboot) => "Wird neu gestartet …",
        (Lang::En, Mode::Reboot) => "Restarting …",
        (Lang::De, Mode::Halt) => "Wird angehalten …",
        (Lang::En, Mode::Halt) => "Halting …",
    })
}

pub fn hint(lang: Lang, mode: Mode) -> &'static str {
    match (lang, mode) {
        (Lang::De, Mode::Boot) => "Esc  Startmeldungen anzeigen",
        (Lang::En, Mode::Boot) => "Esc  Show boot messages",
        (Lang::De, _) => "Esc  Meldungen anzeigen",
        (Lang::En, _) => "Esc  Show messages",
    }
}

/// `de`, `de_DE.UTF-8`, `de:en` ... → German; anything else English.
pub fn from_locale(v: &str) -> Option<Lang> {
    let v = v.trim().trim_matches('"').trim_matches('\'');
    if v.is_empty() {
        return None;
    }
    let first = v
        .split([':', '_', '-', '.', '@'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    Some(if first == "de" { Lang::De } else { Lang::En })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::Font;

    #[test]
    fn locales() {
        assert_eq!(from_locale("de_DE.UTF-8"), Some(Lang::De));
        assert_eq!(from_locale("\"de_AT.UTF-8\""), Some(Lang::De));
        assert_eq!(from_locale("en_US.UTF-8"), Some(Lang::En));
        assert_eq!(from_locale("C.UTF-8"), Some(Lang::En));
        assert_eq!(from_locale(""), None);
    }

    #[test]
    fn every_text_has_glyphs() {
        let fonts = crate::scene::Fonts::embedded();
        let check = |f: &Font, s: &str| {
            for c in s.chars().filter(|c| !c.is_whitespace()) {
                assert_ne!(f.glyph(c), 0, "missing glyph {c:?} in {s:?}");
            }
        };
        for lang in [Lang::De, Lang::En] {
            for mode in [Mode::Boot, Mode::Poweroff, Mode::Reboot, Mode::Halt] {
                if let Some(s) = status(lang, mode) {
                    check(&fonts.status, s);
                }
                check(&fonts.hint, hint(lang, mode));
            }
        }
        check(&fonts.title, "PinkStarOS");
    }
}
