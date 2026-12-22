// SPDX-License-Identifier: LicenseRef-MOL-1.0
// Colours come from tokens/colors.toml (Orbit), the version from VERSION:
// one source for the GRUB theme and the splash.
use std::{env, fs, path::Path};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let tokens = root.join("tokens/colors.toml");
    let version = root.join("VERSION");
    println!("cargo:rerun-if-changed={}", tokens.display());
    println!("cargo:rerun-if-changed={}", version.display());
    let text = fs::read_to_string(&tokens).expect("tokens/colors.toml");
    let mut out = String::from("// Generated from tokens/colors.toml by build.rs.\n");
    let mut section = String::new();
    let mut n = 0;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            section = line.trim_matches(|c| c == '[' || c == ']').to_string();
            continue;
        }
        if section != "colors" || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once('=').expect("key = value");
        let key = key.trim();
        let value = value.trim().trim_matches('"');
        let hex = value.strip_prefix('#').expect("#RRGGBB");
        assert!(
            hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()),
            "bad colour {key}"
        );
        assert!(
            key.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
            "bad key {key}"
        );
        out += &format!(
            "pub const {}: u32 = 0x{};\n",
            key.to_ascii_uppercase(),
            hex.to_ascii_uppercase()
        );
        n += 1;
    }
    assert!(n >= 10, "too few colours in tokens/colors.toml");
    let dest = Path::new(&env::var("OUT_DIR").unwrap()).join("colors.rs");
    fs::write(dest, out).unwrap();
    let v = fs::read_to_string(&version).expect("VERSION");
    let v = v.trim();
    assert_eq!(
        v,
        env!("CARGO_PKG_VERSION"),
        "VERSION and splash/Cargo.toml differ"
    );
    println!("cargo:rustc-env=SPUTNIK_VERSION={v}");
}
