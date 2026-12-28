//! Test-only external reference. JPL DE440 testpo.440 uses DE numbering,
//! TDB Julian days and components in au and au/day. Never use a kernel
//! evaluator to construct expected values or to select rows by availability.
//! Source and tolerances: mission foundations P1b, JPL SSD DE440 testpo.440.
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

/// Query Earth with respect to the solar system barycenter, ET in TDB
/// seconds past J2000. Return observed maxima in km and km/TDB second.
pub fn check_earth_ssb(mut query: impl FnMut(f64) -> [f64; 6]) -> Result<[f64; 2], Box<dyn std::error::Error>> {
    let path = std::env::var_os("STKCRAFT_DE440_TESTPO")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif/testpo.440"));
    let file = File::open(path).map_err(|_| "provide JPL testpo.440 via STKCRAFT_DE440_TESTPO")?;
    let mut bytes = Vec::new();
    file.take(858_239).read_to_end(&mut bytes)?;
    assert_eq!(bytes.len(), 858_238);
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "45084a7f406b8e41032e7d99dd8042d4df97a9f752a68c06d1a27af16693429f");
    let mut counts = [0_usize; 2];
    let mut worst = [0_f64; 2];
    for line in std::str::from_utf8(&bytes)?.lines().filter(|line| line.starts_with("440 ")) {
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        assert_eq!(fields.len(), 7);
        if fields[3] != "3" || fields[4] != "12" {
            continue;
        }
        let et = (fields[2].parse::<f64>()? - 2_451_545.0) * 86_400.0;
        if !(-4_734_072_000.0..=4_735_368_000.0).contains(&et) {
            continue;
        }
        let component = fields[5].parse::<usize>()? - 1;
        let group = usize::from(component >= 3);
        let reference = fields[6].parse::<f64>()? * 149_597_870.7 / if group == 0 { 1.0 } else { 86_400.0 };
        let state = query(et);
        assert!(state.iter().all(|v| v.is_finite()));
        let delta = (state[component] - reference).abs();
        assert!(delta.is_finite());
        counts[group] += 1;
        worst[group] = worst[group].max(delta);
    }
    assert_eq!(counts, [11, 15]);
    eprintln!("DE440 Earth/SSB count={counts:?} max_km={:e} max_km_per_TDB_second={:e}", worst[0], worst[1]);
    assert!(worst[0] <= 1e-5 && worst[1] <= 1e-10, "unexpected deviation {worst:?}");
    Ok(worst)
}
