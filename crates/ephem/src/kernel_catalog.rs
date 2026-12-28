//! External NAIF manifest, separate from render assets and GUI clients.
//! File selection describes an input set, never time or body coverage.
use crate::BodyCatalog;
use stkcraft_trace::{function_result, json};

const MAX_BYTES: usize = 64 * 1024;
const MAX_ROWS: usize = 128;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct CatalogError(pub &'static str);

#[derive(Clone, Debug)]
pub struct Entry {
    pub group: &'static str,
    pub file: String,
    pub sha256: String,
}

#[derive(Debug)]
pub struct Catalog(Vec<Entry>);

impl Catalog {
    /// Parse the host-supplied UTF-8 manifest. A managed set requires both
    /// a time model and a planetary base, including for satellite focuses.
    pub fn parse(input: &str) -> Result<Self, CatalogError> {
        let result = (|| {
            if input.len() > MAX_BYTES {
                return Err(CatalogError("catalog_too_large"));
            }
            let mut entries = Vec::new();
            let mut names = std::collections::BTreeSet::new();
            let mut time = false;
            for row in input.lines() {
                if row.trim().is_empty() || row.trim_start().starts_with('#') {
                    continue;
                }
                let mut fields = row.split('\t');
                let (Some(group), Some(file), Some(sha256), None) = (fields.next(), fields.next(), fields.next(), fields.next()) else {
                    return Err(CatalogError("invalid_catalog_row"));
                };
                let group = if group == "time" {
                    if time {
                        return Err(CatalogError("duplicate_time_model"));
                    }
                    time = true;
                    "time"
                } else {
                    BodyCatalog::get(group).ok_or(CatalogError("unknown_catalog_group"))?.id
                };
                if entries.len() >= MAX_ROWS
                    || file.len() > 128
                    || file.starts_with('.')
                    || !file.ends_with(if group == "time" { ".tls" } else { ".bsp" })
                    || !file.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
                    || sha256.len() != 64
                    || !sha256.bytes().all(|b| b.is_ascii_hexdigit())
                    || !names.insert(file.to_ascii_lowercase())
                {
                    return Err(CatalogError("invalid_or_duplicate_entry"));
                }
                entries.push(Entry { group, file: file.to_owned(), sha256: sha256.to_ascii_lowercase() });
            }
            if !time || !entries.iter().any(|e| e.group == "sun") {
                return Err(CatalogError("missing_time_or_base"));
            }
            Ok(Self(entries))
        })();
        function_result("ephem::kernel_catalog::Catalog::parse", || {
            json!({
                "input":{"bytes":input.len()},"output":{"entries":result.as_ref().ok().map(|v|v.0.len())},
                "error":result.as_ref().err().map(|e|e.0)
            })
        });
        result
    }

    pub fn for_focus(&self, focus: &str) -> Result<Vec<&Entry>, CatalogError> {
        let body = BodyCatalog::get(focus);
        let result = (|| {
            let b = body.ok_or(CatalogError("unknown_kernel_focus"))?;
            let group = if b.parent == Some("sun") { b.id } else { b.parent.unwrap_or(b.id) };
            let files: Vec<_> = self.0.iter().filter(|e| matches!(e.group, "time" | "sun") || e.group == group).collect();
            if !matches!(group, "sun" | "earth") && BodyCatalog::children(group).next().is_some() && !files.iter().any(|e| e.group == group) {
                return Err(CatalogError("missing_satellite_group"));
            }
            Ok(files)
        })();
        function_result("ephem::kernel_catalog::Catalog::for_focus", || {
            json!({
                "input":{"body":body.map(|b|b.id),"entries":self.0.len()},
                "output":{"files":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err().map(|e|e.0)
            })
        });
        result
    }
}

/// Respect the explicit assets override, then the installed and workspace
/// layouts. Never fall through to a different manifest after a read error.
#[cfg(not(target_arch = "wasm32"))]
pub fn read_native() -> Result<String, CatalogError> {
    use std::io::Read;
    let explicit = std::env::var_os("STKCRAFT_ASSETS_DIR");
    let result = (|| {
        let mut roots = Vec::new();
        if let Some(root) = &explicit {
            roots.push(std::path::PathBuf::from(root));
        } else {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    roots.push(dir.join("assets"));
                    roots.push(dir.join("../Resources/assets"));
                }
                for dir in exe.ancestors().skip(1).take(8) {
                    if dir.join("Cargo.toml").is_file() {
                        roots.push(dir.join("assets"));
                    }
                }
            }
            if let Ok(cwd) = std::env::current_dir() {
                roots.push(cwd.join("assets"));
            }
        }
        for root in roots {
            let path = root.join("naif/kernels.tsv");
            let meta = match path.metadata() {
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                other => other.map_err(|_| CatalogError("catalog_unavailable"))?,
            };
            if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
                return Err(CatalogError("invalid_catalog_size"));
            }
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
                .map_err(|_| CatalogError("catalog_read_failed"))?;
            if bytes.len() > MAX_BYTES {
                return Err(CatalogError("catalog_too_large"));
            }
            return String::from_utf8(bytes).map_err(|_| CatalogError("invalid_catalog_text"));
        }
        Err(CatalogError("catalog_not_found"))
    })();
    function_result("ephem::kernel_catalog::read_native", || {
        json!({
            "input":{"explicit_assets":explicit.is_some()},"output":{"bytes":result.as_ref().ok().map(String::len)},"error":result.as_ref().err().map(|e|e.0)
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    const PINNED: &str = include_str!("../../../assets/naif/kernels.tsv");
    #[test]
    fn select_managed_base_and_satellites() {
        let catalog = Catalog::parse(PINNED).unwrap();
        let names = |name| catalog.for_focus(name).unwrap().into_iter().map(|e| e.file.as_str()).collect::<Vec<_>>();
        assert_eq!(names("titan"), ["naif0012.tls", "de440s.bsp", "sat441.bsp"]);
        assert_eq!(names("moon"), ["naif0012.tls", "de440s.bsp"]);
        assert_eq!(names("sun"), names("earth"));
        assert!(catalog.for_focus("unknown").is_err());
        assert!(catalog.for_focus("uranus").is_err());
        #[cfg(not(target_arch = "wasm32"))]
        assert!(Catalog::parse(&read_native().unwrap()).is_ok());
    }

    #[test]
    fn reject_ambiguous_or_unbounded_manifests() {
        for (field, invalid) in [
            ("de440s.bsp", "../de440s.bsp"),
            ("jup365.bsp", "DE440S.bsp"),
            ("naif0012.tls", "time.bsp"),
            ("sun\t", "moon\t"),
            ("time\t", "earth\t"),
            ("saturn\t", "xxx\t"),
            ("de440s.bsp\t", "de440s.bsp\tbad"),
            ("jup365.bsp", "jup365.bsp\t"),
        ] {
            assert!(Catalog::parse(&PINNED.replace(field, invalid)).is_err(), "{field}");
        }
        let time = PINNED.lines().find(|l| l.starts_with("time\t")).unwrap();
        assert!(Catalog::parse(&format!("{PINNED}\n{time}")).is_err());
        assert!(Catalog::parse(&"\t".repeat(MAX_BYTES + 1)).is_err());
        assert!(Catalog::parse(&PINNED.lines().filter(|l| !l.starts_with("time\t")).collect::<Vec<_>>().join("\n")).is_err());
    }
}
