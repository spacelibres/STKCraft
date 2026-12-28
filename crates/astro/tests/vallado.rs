//! CelesTrak public test data only. The two hashes and the replay procedure
//! are recorded in the P2de audit. Keep the original bytes outside the repo.
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path};
use stkcraft_astro::{AstroError, Propagator, Sgp4, Tle, propagate};

fn verified(root: &Path, name: &str, expected: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut raw = Vec::new();
    File::open(root.join(name))?.take(256 * 1024).read_to_end(&mut raw)?;
    assert_eq!(format!("{:x}", Sha256::digest(&raw)), expected, "{name}");
    Ok(String::from_utf8(raw)?)
}

#[test]
#[ignore = "set STKCRAFT_VALLADO_DIR to the two pinned, unmodified verification files"]
fn vallado_wgs72_teme_states() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::var_os("STKCRAFT_VALLADO_DIR").unwrap();
    let inputs = verified(Path::new(&dir), "SGP4-VER.TLE", "034f655fb7afffac65edc8c4a8b1a50b28cfa3e0b588d23f8e5989e8994d4bcc")?;
    let reference = verified(Path::new(&dir), "tforverf.out", "2bd92ec78e9465cb7d407108d34b5d737383ffcb73955122cc94a7602df367fc")?;
    let mut models = BTreeMap::new();
    let mut input = inputs.lines().filter(|line| line.starts_with("1 ") || line.starts_with("2 "));
    let mut xp = 0;
    while let Some(one) = input.next() {
        let two = input.next().unwrap();
        assert_eq!(&one[2..7], &two[2..7]);
        // The final pair tests SGP4-XP exclusion. The ordinary 20413 TLE
        // is used for both sets of times in this WGS-72 reference.
        if one.as_bytes()[62] == b'4' {
            let t = Tle::parse("xp", &one[..69], &two[..69]).unwrap();
            assert!(matches!(Sgp4::from_tle(&t), Err(AstroError::Propagation("TLE ephemeris type 4 requires SGP4-XP"))));
            assert!(propagate(&t, &Propagator::Sgp4, 0.).is_err());
            xp += 1;
            continue;
        }
        let id = one[2..7].parse::<u32>().unwrap();
        // The verification set contains deliberately invalid checksums.
        // Both file digests are checked before this lenient parse.
        let t = Tle::parse("case", &one[..69], &two[..69]).unwrap();
        let model = Sgp4::from_tle(&t).unwrap();
        if let Some((old, _)) = models.insert(id, (t.clone(), model)) {
            assert_eq!(id, 20413);
            assert_eq!(old, t);
        }
    }
    assert_eq!((models.len(), xp), (32, 1));
    let mut id = 0;
    let mut cases = 0;
    let mut previous = None;
    let mut errors = 0;
    let mut counts = [0usize; 4];
    let mut worst = [0_f64; 2];
    for line in reference.lines().filter(|line| !line.trim().is_empty()) {
        let mut fields = line.split_whitespace();
        let first = fields.next().unwrap();
        let second = fields.next().unwrap();
        if second == "xx" {
            id = first.parse().unwrap();
            cases += 1;
            continue;
        }
        let minutes = first.parse::<f64>().unwrap();
        let expected = std::iter::once(second).chain(fields).take(6).map(|v| v.parse::<f64>().unwrap()).collect::<Vec<_>>();
        assert_eq!(expected.len(), 6);
        let (t, model) = &models[&id];
        let sample = model.state_km(minutes);
        if id == 33334 {
            // This intentionally invalid orbit repeats the previous test's
            // six printed components. Never count that row as a state.
            assert_eq!(previous.as_ref(), Some(&(33333, 20., expected)));
            assert!(matches!(sample, Err(AstroError::Propagation("invalid deep-space periodic elements"))));
            assert!(propagate(t, &Propagator::Sgp4, minutes).is_err());
            errors += 1;
            continue;
        }
        let state = sample.unwrap();
        assert_eq!(state, propagate(t, &Propagator::Sgp4, minutes).unwrap());
        let info = model.info();
        let branch = match (info.deep_space, info.resonance_hours) {
            (false, None) => 0,
            (true, None) => 1,
            (true, Some(24)) => 2,
            (true, Some(12)) => 3,
            _ => panic!("invalid branch"),
        };
        counts[branch] += 1;
        let (r, v) = (state.position_km, state.velocity_km_s);
        if !info.deep_space {
            assert_eq!(r, t.sgp4_position_eci(minutes).unwrap());
        }
        for (i, (actual, reference)) in [r.x, r.y, r.z, v.x, v.y, v.z].into_iter().zip(&expected).enumerate() {
            let delta = (actual - reference).abs();
            let limit = if i < 3 { 1e-4 } else { 1e-7 };
            assert!(delta <= limit, "{id} at {minutes} min component {i}: {delta}");
            worst[i / 3] = worst[i / 3].max(delta);
        }
        previous = Some((id, minutes, expected));
    }
    assert_eq!((cases, counts.iter().sum::<usize>(), errors), (33, 666, 1));
    assert!(counts.iter().all(|n| *n > 0));
    eprintln!("near/deep/24h/12h {counts:?}, worst component [km,km/s] {worst:?}");
    Ok(())
}
