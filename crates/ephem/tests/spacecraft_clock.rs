//! Synthetic type-1 checks and opt-in external reference replay. The archived
//! triplets and numerical output bits are never bundled with the host.
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use stkcraft_ephem::spice::{CkBinding, ClockText, Sclk, SpiceError, Type1Clock};

const CLOCK: &str = r"KPL/SCLK
\begindata
SCLK_DATA_TYPE_82 = ( 1 )
SCLK01_N_FIELDS_82 = ( 2 )
SCLK01_TIME_SYSTEM_82 = ( 1 )
SCLK01_MODULI_82 = ( 2048 8 )
SCLK01_OFFSETS_82 = ( 0 0 )
SCLK01_OUTPUT_DELIM_82 = ( 2 )
SCLK_PARTITION_START_82 = ( 10 0 )
SCLK_PARTITION_END_82 = ( 26 32 )
SCLK01_COEFFICIENTS_82 = ( 0 500 2
                           16 504 4 )
\begintext
";

fn sealed(text: &str) -> ClockText<'_> {
    ClockText { bytes: text.as_bytes(), sha256: Sha256::digest(text).into() }
}

#[test]
fn encoded_ticks_use_partition_durations_and_rates_per_major_count() {
    let clock = Type1Clock::load(-82, sealed(CLOCK), None).unwrap();
    let id = clock.source();
    assert_eq!(id.spacecraft_id, -82);
    assert_eq!(id.sclk_sha256, sealed(CLOCK).sha256);
    assert_eq!(id.lsk_sha256, None);
    // Synthetic linear sections. Clock resets after 16 encoded ticks.
    for (tick, et) in [(0., 500.), (4., 501.), (15.5, 503.875), (16., 504.), (20., 506.), (48., 520.)] {
        assert_eq!(clock.tick_to_et(tick).unwrap(), et);
        assert_eq!(clock.et_to_tick(et).unwrap(), tick);
    }
    for bad in [-1., 48.00001, f64::INFINITY, f64::NAN] {
        assert!(clock.tick_to_et(bad).is_err());
    }
    for bad in [499.0, 520.0001, f64::INFINITY, f64::NAN] {
        assert!(clock.et_to_tick(bad).is_err());
    }
    assert!(Sclk::parse(CLOCK).is_err());
}

#[test]
fn clock_diagnostics_bind_source_units_and_error_without_kernel_text() {
    use std::sync::{Arc, Mutex};
    use stkcraft_trace::{Sink, Value};
    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);
    impl Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let capture = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(capture.clone());
    let input = sealed(CLOCK);
    let clock = Type1Clock::load(-82, input, None).unwrap();
    assert!(Type1Clock::load(-999, input, None).is_err());
    assert!(Type1Clock::load(-82, ClockText { sha256: [0; 32], ..input }, None).is_err());
    assert_eq!(clock.source().spacecraft_id, -82);
    assert_eq!(clock.tick_to_et(20.).unwrap(), 506.);
    assert_eq!(clock.et_to_tick(506.).unwrap(), 20.);
    assert!(clock.tick_to_et(-1.).is_err());
    assert!(clock.et_to_tick(f64::NAN).is_err());
    drop(guard);
    let records = capture.0.lock().unwrap();
    for function in [
        "ephem::ClockText::checked",
        "ephem::clock::check_pool",
        "ephem::Type1Clock::load",
        "ephem::Type1Clock::tick_to_et",
        "ephem::Type1Clock::et_to_tick",
    ] {
        for failed in [false, true] {
            assert!(records.iter().any(|r| r["function"] == function && r["error"] == failed), "{function} error={failed}");
        }
    }
    assert!(records.iter().any(|r| r["function"] == "ephem::Type1Clock::tick_to_et"
        && r["input"]["sclk_sha256"] == stkcraft_trace::json!(input.sha256)
        && r["input"]["encoded_ticks"] == 20.
        && r["output"]["et_tdb_j2000_s"] == 506.));
    assert!(records.iter().all(|r| !r.to_string().contains("SCLK01_COEFFICIENTS")));
}

#[test]
fn shared_file_entry_keeps_legacy_tests_distinct_from_native_clock_kernels() {
    let path = std::env::temp_dir().join(format!("stkcraft-clock-{}.tsc", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    use std::io::Write;
    let legacy = "\\begindata\nSCLK01_TICKS_PER_SECOND = 4\n";
    file.write_all(legacy.as_bytes()).unwrap();
    drop(file);
    assert_eq!(Sclk::from_path(&path).unwrap().tick_to_et(12.).unwrap(), 3.);
    assert!(Sclk::parse(&format!("\n KPL/SCLK\n{legacy}")).is_err());
    std::fs::write(&path, format!("KPL/SCLK\n{legacy}")).unwrap();
    assert!(Sclk::from_path(&path).is_err());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn identities_and_time_systems_cannot_be_inferred_or_mixed() {
    let mut input = sealed(CLOCK);
    input.sha256[0] ^= 1;
    assert!(matches!(Type1Clock::load(-82, input, None), Err(SpiceError::Integrity(_))));
    for id in [0, -38, 82, i32::MIN] {
        assert!(Type1Clock::load(id, sealed(CLOCK), None).is_err());
    }
    let tt = CLOCK.replace("TIME_SYSTEM_82 = ( 1", "TIME_SYSTEM_82 = ( 2");
    assert!(Type1Clock::load(-82, sealed(&tt), None).is_err());
    let partial = sealed("KPL/LSK\n\\begindata\nDELTET/K = 0.001\n");
    assert!(Type1Clock::load(-82, sealed(&tt), Some(partial)).is_err());
    assert!(Type1Clock::load(-82, sealed(CLOCK), Some(partial)).is_err());
    for invalid in [
        CLOCK.replace("DATA_TYPE_82 = ( 1", "DATA_TYPE_82 = ( 2"),
        CLOCK.replace("16 504 4", "16 504 -4"),
        CLOCK.replace("16 504 4", "16 504 NaN"),
        CLOCK.replace("MODULI_82", "MODULI_-82"),
        CLOCK.replace("TIME_SYSTEM_82", "TIME_SYSTEM_83"),
        CLOCK.replace("COEFFICIENTS_82 =", "COEFFICIENTS_82 +="),
        CLOCK.replace("\\begintext", "SCLK_DATA_TYPE_82 = 1\n\\begintext"),
        CLOCK.replace("\\begintext", "SCLK01_TICKS_PER_SECOND = 32\n\\begintext"),
        CLOCK.replace("\\begindata", "comment \\begindata"),
        CLOCK.replace("( 2048 8 )", "( 0 8 )"),
        CLOCK.repeat(10_000),
    ] {
        assert!(Type1Clock::load(-82, sealed(&invalid), None).is_err());
    }
}

#[allow(clippy::unwrap_used)] // Fixed hexadecimal literals in the external replay tests.
fn pin(hex: &str) -> [u8; 32] {
    assert_eq!(hex.len(), 64);
    std::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
}

#[test]
#[ignore = "requires STKCRAFT_GEOCALC_GOLDEN from the reviewed GeoCalc revision"]
fn replay_geocalc_descriptors_with_selected_clock() {
    let dir = PathBuf::from(std::env::var_os("STKCRAFT_GEOCALC_GOLDEN").unwrap());
    let data = std::fs::read(dir.join("ck_extended.tsc")).unwrap();
    let input = ClockText { bytes: &data, sha256: pin("c48d2050918fdb404b7daa09755ec583d7269acdac39b7f848395eb8e30965db") };
    let clock = Type1Clock::load(-740, input, None).unwrap();
    let other = Type1Clock::load(-750, input, None).unwrap();
    let binding = CkBinding {
        spacecraft_id: -740,
        instrument: -740000,
        frame: 1,
        ck_sha256: pin("ed09fd7afaeab7d390b17b5fe153ff27c34ccd1334d78b27d507d9ad92d113b8"),
    };
    let file = || std::fs::File::open(dir.join("ck4.bc")).unwrap();
    let records = clock.ck_descriptor_times(file(), binding).unwrap();
    assert!(!records.is_empty());
    for record in records {
        assert_eq!(record.binding, binding);
        assert_eq!(record.clock, clock.source());
        assert_eq!(record.data_type, 4);
        assert_eq!(record.et_tdb_s, record.encoded_ticks.map(|t| 1000.0 + t / 8.0));
    }
    assert!(other.ck_descriptor_times(file(), binding).is_err());
    assert!(clock.ck_descriptor_times(file(), CkBinding { ck_sha256: [0; 32], ..binding }).is_err());
    assert!(clock.ck_descriptor_times(file(), CkBinding { instrument: -999999, ..binding }).is_err());
    let big = std::fs::File::open(dir.join("ck4_big.bc")).unwrap();
    let swapped = CkBinding { ck_sha256: pin("dc34b974397eb03be1be31bb3b1c70c0e25993b437aab96b9b88928b80077127"), ..binding };
    let big_records = clock.ck_descriptor_times(big, swapped).unwrap();
    let little_image = clock.ck_snapshot(std::fs::read(dir.join("ck4.bc")).unwrap(), binding).unwrap();
    let big_image = clock.ck_snapshot(std::fs::read(dir.join("ck4_big.bc")).unwrap(), swapped).unwrap();
    assert_eq!(big_image.descriptors(), big_records);
    let little_records = clock.ck_descriptor_times(file(), binding).unwrap();
    assert_eq!(big_records.len(), little_records.len());
    for (big, mut little) in big_records.into_iter().zip(little_records) {
        little.binding = swapped;
        assert_eq!(big, little);
        for tick in little.encoded_ticks {
            for rates in [false, true] {
                let mut first = little_image.pointing(tick, rates).unwrap();
                if let Some(p) = &mut first {
                    p.binding = swapped;
                }
                assert_eq!(first, big_image.pointing(tick, rates).unwrap());
            }
        }
    }
}

#[test]
#[ignore = "requires STKCRAFT_SCLK_DATA and STKCRAFT_SCLK_LSK pinned to the time provider's archived N0067 inputs"]
fn replay_pinned_mro_and_juice_clock_references() {
    let data = PathBuf::from(std::env::var_os("STKCRAFT_SCLK_DATA").unwrap());
    let lsk = std::fs::read(std::env::var_os("STKCRAFT_SCLK_LSK").unwrap()).unwrap();
    let lsk = ClockText { bytes: &lsk, sha256: pin("254526ada55fea22f0ac929f67782556a364ac87b9efb4318626ec46d897d30b") };
    let load = |file: &str, id, hex: &str| {
        let bytes = std::fs::read(data.join("kernels").join(file)).unwrap();
        let clock = ClockText { bytes: &bytes, sha256: pin(hex) };
        assert!(Type1Clock::load(id, clock, None).is_err());
        let mut wrong = lsk;
        wrong.sha256[31] ^= 1;
        assert!(matches!(Type1Clock::load(id, clock, Some(wrong)), Err(SpiceError::Integrity(_))));
        let loaded = Type1Clock::load(id, clock, Some(lsk)).unwrap();
        assert_eq!(loaded.source().lsk_sha256, Some(lsk.sha256));
        loaded
    };
    let mro = load("MRO_SCLKSCET.00120.tsc", -74, "3d7d62528624421bdb5b74cfa842bb5eac7cbeab89211a4377c1c500fee76078");
    let juice = load("juice_step_250412_v01.tsc", -28, "a4a987d81ee3be7c1586ad8d6d270cddb1b1d4fb356510847d961cbd208edfc1");
    let csv = std::fs::read_to_string(data.join("golden/sclk.csv")).unwrap();
    let digest: [u8; 32] = Sha256::digest(csv.as_bytes()).into();
    assert_eq!(digest, pin("4a06d97b6edb6ee08295273dfa9ea3136c7029ff6f322afbde63efe842737b40"));
    let mut lines = csv.lines().filter(|line| !line.starts_with('#'));
    assert_eq!(lines.next(), Some("clock,direction,input_bits,expected_bits"));
    let mut counts = std::collections::BTreeMap::new();
    for line in lines {
        let fields: Vec<_> = line.split(',').collect();
        let [id, direction, input, expected] = fields.as_slice() else { panic!("unknown reference schema") };
        let clock = match *id {
            "-74" => &mro,
            "-28" => &juice,
            _ => panic!("unknown clock"),
        };
        let x = f64::from_bits(u64::from_str_radix(input, 16).unwrap());
        let actual = match *direction {
            "forward" => clock.tick_to_et(x),
            "inverse" => clock.et_to_tick(x),
            _ => panic!("unknown direction"),
        };
        assert_eq!(actual.unwrap().to_bits(), u64::from_str_radix(expected, 16).unwrap(), "{id} {direction} {input}");
        *counts.entry((*id, *direction)).or_insert(0usize) += 1;
    }
    assert_eq!(counts.len(), 4);
    println!("N0067 reference comparisons {counts:?}");
}
