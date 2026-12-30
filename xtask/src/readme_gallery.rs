//! Keep the two GitHub galleries usable from a clean checkout.
use std::fs;

#[test]
fn readme_views_ship_in_both_languages_with_credits() {
    let root = super::repo_root();
    let credits = fs::read_to_string(root.join("ATTRIBUTION.md")).unwrap();
    for (locale, readme, prefix) in [("zh", "README.md", "docs/screenshots"), ("en", "docs/en/README.md", "../screenshots")] {
        let markdown = fs::read_to_string(root.join(readme)).unwrap();
        for view in ["earth", "timeline", "constellation", "chain", "web-chain", "ground-track", "access", "orbit-report", "saturn"] {
            let name = if view == "web-chain" { format!("{view}.png") } else { format!("{locale}-{view}.png") };
            let link = format!("{prefix}/{name}");
            assert!(
                markdown.lines().any(|line| { line.contains(&format!("]({link})")) && line.contains("![") && !line.contains("![]") }),
                "missing inline screenshot or description in {readme}: {link}"
            );
            let file = root.join(readme).parent().unwrap().join(&link);
            assert!(file.is_file() && fs::metadata(&file).unwrap().len() <= 4 * 1024 * 1024, "{link}");
            let png = fs::read(file).unwrap();
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") && png.ends_with(b"IEND\xae\x42\x60\x82"), "{link}");
            let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
            let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
            assert!(width >= 1024 && height >= 640, "undersized {link}");
            assert!(credits.contains(&format!("docs/screenshots/{name}")), "missing provenance for {link}");
        }
    }
}
