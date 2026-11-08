//! Optional craft-fonts embedding. Reads CRAFT_FONTS_DIR (absolute path to a craft-fonts
//! checkout) and writes OUT_DIR/craft_fonts.rs with one CraftFont entry per manifest line.
//! Without the environment variable the table is empty, so the app builds and runs unchanged.
//! Font files are never copied into this repository.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo::rerun-if-env-changed=CRAFT_FONTS_DIR");
    println!("cargo::rerun-if-env-changed=CRAFT_FONTS_REQUIRED");
    let out_dir = std::env::var_os("OUT_DIR").map(PathBuf::from);
    let mut source = String::from("pub static CRAFT_FONTS: &[CraftFont] = &[\n");
    let required = std::env::var_os("CRAFT_FONTS_REQUIRED").is_some();
    let wasm = std::env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|arch| arch == "wasm32");
    match std::env::var_os("CRAFT_FONTS_DIR").map(PathBuf::from) {
        Some(dir) => match craft_fonts(&dir, wasm) {
            Ok(entries) if required && entries.trim().is_empty() => {
                println!("cargo::error=CRAFT_FONTS_DIR={}: no embeddable faces", dir.display());
            }
            Ok(entries) => source.push_str(&entries),
            Err(error) if required => {
                println!("cargo::error=CRAFT_FONTS_DIR={}: {error}", dir.display());
            }
            Err(error) => {
                println!("cargo::warning=building without craft-fonts: CRAFT_FONTS_DIR={}: {error}", dir.display());
            }
        },
        None => {
            if required {
                println!("cargo::error=CRAFT_FONTS_REQUIRED is set but CRAFT_FONTS_DIR is missing");
            } else {
                println!("cargo::warning=building without craft-fonts (CRAFT_FONTS_DIR is not set)");
            }
        }
    }
    source.push_str("];\n");
    let Some(out_dir) = out_dir else {
        println!("cargo::warning=OUT_DIR is not set; craft-fonts table is unavailable");
        return;
    };
    let out = out_dir.join("craft_fonts.rs");
    if let Err(error) = std::fs::write(&out, source) {
        println!("cargo::error=writing {}: {error}", out.display());
    }
}

/// One CraftFont initialiser per selected manifest line. The default manifest is always read;
/// the optional Latin catalog contributes Inter Regular/Bold for presentation typography.
fn craft_fonts(dir: &Path, wasm: bool) -> Result<String, String> {
    let mut out = String::new();
    let default_manifest = dir.join("fonts/manifest.txt");
    let latin_manifest = dir.join("fonts/latin-manifest.txt");
    out.push_str(&manifest_fonts(dir, &default_manifest, wasm, None)?);
    if latin_manifest.is_file() {
        // Only the Inter faces are embedded from the large Latin catalog.
        out.push_str(&manifest_fonts(dir, &latin_manifest, wasm, Some(&[("Inter", "Regular"), ("Inter", "Bold")]))?);
    }
    Ok(out)
}

fn manifest_fonts(dir: &Path, manifest: &Path, wasm: bool, allow: Option<&[(&str, &str)]>) -> Result<String, String> {
    if !manifest.is_file() {
        if allow.is_some() {
            return Ok(String::new());
        }
        return Err(format!("{} is missing", manifest.display()));
    }
    println!("cargo::rerun-if-changed={}", manifest.display());
    let text = std::fs::read_to_string(manifest).map_err(|error| format!("{}: {error}", manifest.display()))?;
    let mut out = String::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('|').map(str::trim).collect();
        if fields.len() < 4 {
            return Err(format!("malformed manifest line: {line}"));
        }
        let family = fields[0];
        let style = fields[1];
        let file = fields[2];
        let scripts_field = fields[3];
        if let Some(allow) = allow {
            if !allow.iter().any(|(allowed_family, allowed_style)| *allowed_family == family && *allowed_style == style) {
                continue;
            }
        }
        if wasm && !matches!(family, "Inter" | "Noto Sans Symbols" | "Noto Sans Symbols 2") {
            continue;
        }
        let path = dir.join(file).canonicalize().map_err(|error| format!("{file}: {error}"))?;
        println!("cargo::rerun-if-changed={}", path.display());
        let scripts: Vec<String> = scripts_field.split(',').map(|script| format!("{:?}", script.trim())).collect();
        let _ = writeln!(
            out,
            "    CraftFont {{ family: {family:?}, style: {style:?}, scripts: &[{}], bytes: include_bytes!({:?}) }},",
            scripts.join(", "),
            path.display().to_string()
        );
    }
    Ok(out)
}
