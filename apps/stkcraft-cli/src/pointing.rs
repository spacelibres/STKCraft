//! Host-only startup selection. MCP requests never contain a file selector.
use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use std::io::Read;
use stkcraft_engine::Engine;
use stkcraft_ephem::spice::{CkBinding, ClockText, MAX_BINARY_KERNEL_MEMORY_BYTES, MAX_CLOCK_TEXT_BYTES, Type1Clock};
use stkcraft_trace::function_result;

#[derive(clap::Args, Debug)]
pub(super) struct Selection {
    /// Native CK. Supply an independently reviewed digest and local file.
    #[arg(long, value_name = "SHA256:PATH")]
    ck: Option<String>,
    /// Type-1 spacecraft clock.
    #[arg(long, value_name = "SHA256:PATH")]
    sclk: Option<String>,
    /// Leap seconds kernel required only for a TDT clock.
    #[arg(long, value_name = "SHA256:PATH")]
    clock_lsk: Option<String>,
    /// NAIF spacecraft ID for the selected clock. Never inferred from the instrument.
    #[arg(long, allow_negative_numbers = true)]
    spacecraft: Option<i32>,
    /// CK instrument ID.
    #[arg(long, allow_negative_numbers = true)]
    instrument: Option<i32>,
    /// Native reference frame ID.
    #[arg(long, allow_negative_numbers = true)]
    frame: Option<i32>,
}

// Decode the host pin but leave comparison against the original bytes to
// Type1Clock and CkSnapshot. Do not reopen the file after verification.
fn read_input(spec: &str, limit: u64) -> Result<(Vec<u8>, [u8; 32])> {
    let result = (|| {
        let (pin, path) = spec.split_once(':').context("expected SHA256:PATH")?;
        ensure!(pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit()) && !path.is_empty(), "invalid CK or clock selector");
        let mut digest = [0; 32];
        for (byte, pair) in digest.iter_mut().zip(pin.as_bytes().chunks_exact(2)) {
            *byte = u8::from_str_radix(std::str::from_utf8(pair)?, 16)?;
        }
        let file = std::fs::File::open(path).context("cannot open selected input")?;
        let metadata = file.metadata()?;
        let len = metadata.len();
        ensure!(metadata.is_file() && (1..=limit).contains(&len), "input must be a nonempty regular file within its limit");
        let mut bytes = vec![0u8; usize::try_from(len)?];
        let mut file = file;
        file.read_exact(&mut bytes)?;
        ensure!(file.read(&mut [0])? == 0, "selected input grew while reading");
        Ok((bytes, digest))
    })();
    function_result("cli::pointing::read_input", || {
        json!({
            "input":{"byte_limit":limit},"output":result.as_ref().ok().map(|(v,pin)|json!({"bytes":v.len(),"expected_sha256":pin})),"error":result.is_err()
        })
    });
    result
}

#[derive(clap::Args, Debug)]
pub(super) struct Query {
    /// Require the exact result digest in replayParams from a previous query.
    #[arg(long)]
    expected_result_sha256: Option<String>,
    #[arg(long, required_unless_present = "request_et_tdb_seconds", conflicts_with = "request_et_tdb_seconds")]
    encoded_ticks: Option<f64>,
    /// TDB seconds past J2000. Converted to continuous ticks using the selected clock.
    #[arg(long, allow_negative_numbers = true, required_unless_present = "encoded_ticks")]
    request_et_tdb_seconds: Option<f64>,
    /// Inclusive absolute limit for both the clock round trip and hit in ET mode. Default zero seconds.
    #[arg(long, requires = "request_et_tdb_seconds")]
    max_et_offset_seconds: Option<f64>,
    /// Explicit tolerance in encoded ticks. Zero keeps a strict match.
    #[arg(long, default_value_t = 0.)]
    tolerance_ticks: f64,
    /// Output axes. Omit for native. Inertial conversion is limited to built-in IDs 1 through 21.
    #[arg(long, allow_negative_numbers = true)]
    output_frame: Option<i32>,
    /// Search only records with angular velocity.
    #[arg(long)]
    require_rates: bool,
}

impl Selection {
    pub(super) fn bind(&self, engine: &mut Engine) -> Result<Option<String>> {
        let _scope = engine.debug_trace_scope();
        let result = (|| {
            let (ck, sclk, spacecraft_id, instrument, frame) = match (&self.ck, &self.sclk, self.spacecraft, self.instrument, self.frame) {
                (None, None, None, None, None) if self.clock_lsk.is_none() => return Ok(None),
                (Some(ck), Some(sclk), Some(id), Some(inst), Some(frame)) => (ck, sclk, id, inst, frame),
                _ => bail!("native CK selection requires --ck, --sclk, --spacecraft, --instrument and --frame"),
            };
            let (pool, sha256) = read_input(sclk, MAX_CLOCK_TEXT_BYTES as u64)?;
            let lsk = self.clock_lsk.as_deref().map(|s| read_input(s, MAX_CLOCK_TEXT_BYTES as u64)).transpose()?;
            let clock = Type1Clock::load(
                spacecraft_id,
                ClockText { bytes: &pool, sha256 },
                lsk.as_ref().map(|(data, sha)| ClockText { bytes: data, sha256: *sha }),
            )?;
            let (image, ck_sha256) = read_input(ck, MAX_BINARY_KERNEL_MEMORY_BYTES)?;
            let snapshot = clock.into_ck_snapshot(image, CkBinding { spacecraft_id, instrument, frame, ck_sha256 })?;
            Ok(Some(engine.bind_pointing(snapshot)?))
        })();
        function_result("cli::pointing::Selection::bind", || {
            json!({
                "input":{"ck":self.ck.is_some(),"sclk":self.sclk.is_some(),"lsk":self.clock_lsk.is_some(),"spacecraft":self.spacecraft,
                    "instrument":self.instrument,"frame":self.frame},"output":{"source_sha256":result.as_ref().ok()},"error":result.is_err()
            })
        });
        result
    }

    pub(super) fn query(&self, mut engine: Engine, query: Query) -> Result<()> {
        let Query {
            expected_result_sha256,
            encoded_ticks: ticks,
            request_et_tdb_seconds: et,
            max_et_offset_seconds: limit,
            tolerance_ticks: tolerance,
            output_frame,
            require_rates: rates,
        } = query;
        let _scope = engine.debug_trace_scope();
        let result = (|| {
            let pin = self.bind(&mut engine)?.context("pointing requires a native CK selection")?;

            ensure!(ticks.into_iter().chain(et).chain(limit).all(f64::is_finite), "time values must be finite");
            ensure!(tolerance.is_finite(), "tick tolerance must be finite");
            let mut params = json!({"expectedSourceSha256":pin,"toleranceTicks":tolerance,"requireRates":rates});
            if let Some(expected) = &expected_result_sha256 {
                params["expectedResultSha256"] = json!(expected);
            }
            for (key, value) in [("encodedTicks", ticks), ("requestEtTdbSeconds", et), ("maxEtOffsetSeconds", limit)] {
                if let Some(v) = value {
                    params[key] = json!(v);
                }
            }
            if let Some(frame) = output_frame {
                params["outputFrame"] = json!(frame);
            }
            let output = engine.execute("kernel.pointing", &params)?;
            use std::io::Write;
            writeln!(std::io::stdout().lock(), "{output}")?;
            Ok(output)
        })();
        function_result("cli::pointing::Selection::query", || {
            json!({
                "input":{"encoded_ticks":ticks,"request_et_tdb_j2000_s":et,"max_et_offset_s":limit,"tolerance_ticks":tolerance,"output_frame":output_frame,"require_rates":rates,"frame":self.frame,"instrument":self.instrument,"expected_result_supplied":expected_result_sha256.is_some()},
                "output":result.as_ref().ok(),"error":result.is_err()
            })
        });
        result.map(|_| ())
    }
}
