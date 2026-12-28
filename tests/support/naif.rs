//! Opt-in NAIF tests share the same file identities across crates and working directories.
//! The expected digest must not be computed from the file the test is about to open.

use std::path::{Path, PathBuf};

pub fn required(name: &str) -> (PathBuf, &'static str) {
    let digest = match name {
        // External files outside the managed catalog. See the P1b verification
        // record for the 2026-11-09 source inventory and byte counts.
        "moon_pa_de440_200625.bpc" => "60cd55aa401ea2ea97360636f567554bfe4e37bb829f901b4460a455dfaf783f",
        "gm_de440.tpc" => "924ddf4fb9ead9fe8a1aa55780bcabde40b09d00065d58226e24b68d8092f140",
        "pck00011.tpc" => "3dff7b1dbeceaa01f25467767d3fa25816051c85d162d1edf04acb310ee28bb1",
        _ => include_str!("../../assets/naif/kernels.tsv")
            .lines()
            .find_map(|line| {
                let mut row = line.split('\t');
                let (_, file, hash) = (row.next()?, row.next()?, row.next()?);
                (file == name).then_some(hash)
            })
            .expect("missing checksum in the managed NAIF catalog"),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif");
    let path = root.join(name);
    assert!(path.is_file(), "external test requires kernels/naif/{name}");
    (path.canonicalize().expect("external test kernel must resolve"), digest)
}
