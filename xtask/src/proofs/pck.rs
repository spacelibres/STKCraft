//! Operator-only check of the final GM and RADII tokens of separate text kernels.
//! Source selection stays in ephem. Lean sees numeric byte and word literals only.
use super::{ALLOWED_AXIOMS, BTreeSet, Command, Context, Digest, LEAN_VERSION, MATHLIB_REV, Result, Sha256, ensure, fs};
use serde_json::{Value, json};
use std::{
    fmt::Write as _,
    io::{Read, Write as _},
    process::Stdio,
};
use stkcraft_ephem::spice::{MAX_TEXT_KERNEL_BYTES, TextPck};
use stkcraft_modules::formal;

#[derive(PartialEq)]
pub(super) struct Batch {
    source: String,
    records: Vec<Value>,
}

impl Batch {
    pub(super) fn load(args: &[String]) -> Result<Self> {
        audited!("pck::Batch::load", json!({"arguments":args.len(),"model":formal::DECIMAL64_SHA256}), {
            ensure!(
                !args.is_empty() && args.len() % 2 == 0 && args.len() <= 2 * formal::PCK_MAX_FILES,
                "expected one to eight PCK file and SHA-256 pairs"
            );
            let mut seen = BTreeSet::new();
            // At Lean 4.7.0's default depth, reduction fails on valid
            // 128-byte decimals. Raise it only in this bounded stdin unit.
            let mut batch =
                Self { source: "import GeoCalc.Decimal64\nopen Stkcraft.GeoCalc\nset_option maxRecDepth 2048\n".into(), records: Vec::new() };
            for pair in args.chunks_exact(2) {
                let [path, pin] = pair else { anyhow::bail!("missing PCK digest") };
                ensure!(
                    pin.len() == 64 && pin.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) && seen.insert(pin),
                    "invalid or duplicate PCK digest"
                );
                let limit = MAX_TEXT_KERNEL_BYTES as u64;
                ensure!(fs::symlink_metadata(path)?.is_file(), "expected a regular PCK file");
                let file = fs::File::open(path)?;
                let meta = file.metadata()?;
                ensure!(meta.is_file() && meta.len() <= limit, "invalid PCK file or size");
                let mut bytes = Vec::new();
                file.take(limit + 1).read_to_end(&mut bytes)?;
                ensure!(bytes.len() <= MAX_TEXT_KERNEL_BYTES && format!("{:x}", Sha256::digest(&bytes)) == *pin, "PCK size or digest mismatch");
                batch.append(std::str::from_utf8(&bytes)?, pin)?;
            }
            Ok(batch)
        })
    }

    // Report the host decision for the entire field independently of rounding.
    // Zero GM is an informative negative control even when its encoding is exact.
    fn append(&mut self, text: &str, pin: &str) -> Result<()> {
        audited!("pck::Batch::append", json!({"sourceSha256":pin,"bytes":text.len(),"components":self.records.len()}), {
            let (kernel, fields) = TextPck::standalone_tokens(text)?;
            ensure!(!fields.is_empty(), "no GM or RADII assignments");
            for (key, tokens) in fields {
                let (id, field) = key.strip_prefix("BODY").and_then(|s| s.split_once('_')).context("invalid PCK name")?;
                let body = id.parse::<i32>().context("invalid PCK body")?;
                ensure!(body.to_string() == id, "noncanonical PCK body");
                let words = kernel.array(&key).context("missing PCK array")?;
                let (unit, checked) = match field {
                    "GM" if words.len() == 1 => ("km**3/s**2", kernel.checked_gm(body).map(|v| v.map(|x| vec![x]))),
                    "RADII" if words.len() == 3 => ("km", kernel.checked_radii(body).map(|v| v.map(Vec::from))),
                    _ => anyhow::bail!("invalid PCK field or arity"),
                };
                ensure!(
                    words.len() == tokens.len() && self.records.len().saturating_add(words.len()) <= formal::PCK_MAX_COMPONENTS,
                    "PCK token count mismatch or batch limit"
                );
                let accepted = !words.contains(&0.);
                if accepted {
                    ensure!(checked?.as_deref() == Some(words), "checked PCK field differs");
                } else {
                    ensure!(checked.is_err(), "zero-valued PCK field accepted");
                }
                for (component, (token, value)) in tokens.iter().zip(words).enumerate() {
                    let bytes = token.as_bytes();
                    ensure!(
                        !value.is_sign_negative()
                            && value.is_finite()
                            && bytes.len() <= formal::PCK_MAX_TOKEN_BYTES
                            && bytes.iter().all(|b| matches!(b, b'0'..=b'9' | b'+' | b'-' | b'.' | b'D' | b'd' | b'E' | b'e')),
                        "unsupported PCK numeric token"
                    );
                    let index = self.records.len();
                    let bits = value.to_bits();
                    writeln!(
                        self.source,
                        "theorem pckWord{index} : matchesDecimal64 {bytes:?} ⟨{bits}, by decide⟩ := decimal64_certificate _ _ (by decide)\n#print axioms pckWord{index}"
                    )?;
                    self.records.push(json!({"theorem":format!("pckWord{index}"),"fileSha256":pin,"body":body,"field":field,
                        "component":component,"unit":unit,"physicalFieldAccepted":accepted,"binary64":format!("{bits:016x}"),
                        "tokenSha256":format!("{:x}",Sha256::digest(bytes))}));
                }
            }
            Ok(())
        })
    }

    // Feed Lean through stdin, keeping numeric input bytes out of the build tree.
    // Drain both output pipes while writing so long batches cannot deadlock.
    pub(super) fn check(&self, command: &mut Command) -> Result<()> {
        audited!("pck::Batch::check", json!({"components":self.records.len(),"sourceBytes":self.source.len(),"model":formal::DECIMAL64_SHA256}), {
            let mut child = command.arg("--stdin").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
            let mut pipe = child.stdin.take().context("missing Lean input pipe")?;
            let bytes = self.source.as_bytes();
            let out = std::thread::scope(|scope| -> Result<_> {
                let writer = std::thread::Builder::new().spawn_scoped(scope, move || pipe.write_all(bytes));
                let output = child.wait_with_output();
                writer?.join().map_err(|_| anyhow::anyhow!("Lean input writer failed"))??;
                Ok(output?)
            })?;
            ensure!(out.status.success() && out.stderr.is_empty(), "Lean rejected the PCK batch");
            self.audit(std::str::from_utf8(&out.stdout)?)
        })
    }

    fn audit(&self, output: &str) -> Result<()> {
        audited!("pck::Batch::audit", json!({"components":self.records.len(),"reportBytes":output.len()}), {
            ensure!(output.len() <= formal::PCK_MAX_COMPONENTS * 128, "oversized PCK axiom report");
            let mut lines = output.lines();
            for index in 0..self.records.len() {
                let list = lines
                    .next()
                    .and_then(|line| line.strip_prefix(&format!("'pckWord{index}' depends on axioms: [")))
                    .and_then(|line| line.strip_suffix(']'))
                    .context("missing or reordered PCK declaration")?;
                ensure!(
                    list.split(", ").count() == ALLOWED_AXIOMS.len() && ALLOWED_AXIOMS.iter().all(|a| list.split(", ").any(|b| b == *a)),
                    "unexpected PCK axioms"
                );
            }
            ensure!(lines.next().is_none(), "extra PCK declaration");
            Ok(())
        })
    }

    pub(super) fn report(&self, args: &[String]) -> Result<Value> {
        audited!("pck::Batch::report", json!({"components":self.records.len(),"files":args.len()/2,"provider":formal::REVISION}), {
            ensure!(*self == Self::load(args)?, "PCK inputs changed during verification");
            Ok(json!({"schema":"stkcraft.pck-decimal.v1","scope":"standalonePckGmAndRadiiTokenWordPairs",
                "leanVersion":LEAN_VERSION,"mathlibRev":MATHLIB_REV,"providerRevision":formal::REVISION,
                "decimal64Sha256":formal::DECIMAL64_SHA256,"binary64Sha256":formal::BINARY64_SHA256,
                "witnessSha256":format!("{:x}",Sha256::digest(self.source.as_bytes())),"axioms":ALLOWED_AXIOMS,
                "rustCorrespondence":"unverified","fileParsingProved":false,"physicalValidityProved":false,
                "algorithmStatus":"unproved","files":args.len()/2,"components":self.records.len(),"outputs":self.records}))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_binds_the_last_assignment_and_rechecks_each_source() -> Result<()> {
        let path = std::env::temp_dir().join(format!("stkcraft-pck-decimal-{}.tpc", std::process::id()));
        let text = "private header\n\\begindata\nBODY2_GM=9\nBODY2_GM=+1.25D0\nBODY-1_RADII=(5,4,3)\nBODY3_GM=0\nBODY4_RADII=(0,2,3)";
        fs::File::create_new(&path)?.write_all(text.as_bytes())?;
        let args = [path.to_string_lossy().into_owned(), format!("{:x}", Sha256::digest(text.as_bytes()))];
        let batch = Batch::load(&args)?;
        assert!(batch.source.starts_with("import GeoCalc.Decimal64\nopen Stkcraft.GeoCalc\nset_option maxRecDepth 2048\n"));
        assert!(!batch.source.contains("private header") && !batch.source.contains("1.25D0"));
        assert!(batch.source.contains("[43, 49, 46, 50, 53, 68, 48] ⟨4608308318706860032, by decide⟩"));
        let report = batch.report(&args)?;
        assert!(!report.to_string().contains(&args[0]));
        assert_eq!(report["components"], 8);
        assert_eq!(batch.records[3]["binary64"], "3ff4000000000000");
        assert_eq!(batch.records[3]["tokenSha256"], format!("{:x}", Sha256::digest(b"+1.25D0")));
        assert_eq!(batch.records[4]["binary64"], "0000000000000000");
        assert!(batch.records[4..].iter().all(|r| r["physicalFieldAccepted"] == false));
        assert_eq!(batch.records[0]["unit"], "km");
        assert_eq!(batch.records[3]["unit"], "km**3/s**2");
        for bad in [
            vec![],
            args[..1].to_vec(),
            [args.to_vec(), args.to_vec()].concat(),
            vec![args[0].clone(), args[1].to_uppercase()],
            vec![args[0].clone(), "0".repeat(64)],
            vec![String::new(); 18],
        ] {
            assert!(Batch::load(&bad).is_err());
        }
        fs::write(&path, "\\begindata\nBODY1_GM=3")?;
        assert!(batch.report(&args).is_err());
        fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn invalid_fields_and_oversized_batches_fail_closed() {
        let check =
            |assignment: &str| Batch { source: String::new(), records: Vec::new() }.append(&format!("\\begindata\n{assignment}"), &"0".repeat(64));
        for invalid in [
            "BODY1_GM=1\nBODY1_GM='hidden'",
            "BODY1_GM=(1 2)",
            "BODY1_GM=-1",
            "BODY1_GM=-0",
            "BODY1_GM+=1",
            "BODY1_RADII=(3 2)",
            "BODY1_OTHER=5",
            "BODY0001_GM=1",
            "BODY1_GM=1\nBODY2_GM=NaN",
            "BODY1_GM=1\nBODYX_RADII=(1 2 3)",
        ] {
            assert!(check(invalid).is_err(), "{invalid}");
        }
        assert!(check(&format!("BODY1_GM=1.{}", "0".repeat(127))).is_err());
        let limit = (0..formal::PCK_MAX_COMPONENTS).map(|i| format!("BODY{i}_GM=1\n")).collect::<String>();
        assert!(check(&limit).is_ok());
        assert!(check(&(limit + "BODY-1_GM=1")).is_err());
    }

    #[test]
    fn each_word_requires_one_ordered_complete_axiom_report() {
        let batch = Batch { source: String::new(), records: vec![Value::Null; 2] };
        let line = |i| format!("'pckWord{i}' depends on axioms: [propext, Quot.sound, Classical.choice]\n");
        let valid = line(0) + &line(1);
        assert!(batch.audit(&valid).is_ok());
        for bad in [
            line(0),
            line(1) + &line(0),
            line(0) + &line(0),
            valid.clone() + &line(2),
            valid.replace("propext", "sorryAx"),
            valid.replace("propext", "Quot.sound"),
            "x".repeat(65537),
        ] {
            assert!(batch.audit(&bad).is_err());
        }
        assert!(batch.check(&mut Command::new("")).is_err());
    }
}
