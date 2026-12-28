//! Extract numeric transitions only. The provider's bundled kernel text is a
//! build input, never a runtime resource or a substitute for a verified LSK.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use sha2::{Digest, Sha256};
#[cfg(not(test))]
use std::path::PathBuf;
use stkcraft_modules::time as provider;

// Fingerprint of the previously shipped policy v1, in chronological order.
// Each tuple is an i64 UTC Unix second and an i32 TAI-UTC offset, big endian.
// A provider upgrade changing even one effective day requires policy review.
const POLICY_V1: &str = "e9fa2ab7b6645e15449b648ea89c2ded998af28d5ab236888d7c7c82ed1815b8";

fn transition_source(rows: &[provider::LeapEntry]) -> Result<String, &'static str> {
    let result = (|| {
        if rows.len() != 28 {
            return Err("UTC policy v1 transition count changed");
        }
        let mut hash = Sha256::new();
        let mut dates = Vec::new();
        let mut entries = String::new();
        for row in rows {
            let (year, month, day) = provider::checked_jdn_to_calendar(row.jdn, provider::Calendar::Gregorian).map_err(|_| "invalid leap date")?;
            let unix = chrono::NaiveDate::from_ymd_opt(year, month.into(), day.into())
                .and_then(|v| v.and_hms_opt(0, 0, 0))
                .ok_or("unsupported leap date")?
                .and_utc()
                .timestamp();
            hash.update(unix.to_be_bytes());
            hash.update(row.delta_at.to_be_bytes());
            dates.push((unix, row.delta_at));
            entries.push_str(&format!("provider::LeapEntry{{jdn:{},delta_at:{}}},", row.jdn, row.delta_at));
        }
        if format!("{:x}", hash.finalize()) != POLICY_V1 {
            return Err("UTC policy v1 transition identity changed");
        }
        let source = format!("const UTC_TRANSITIONS:&[(i64,i32)]=&{dates:?};\nconst LEAP_ENTRIES:&[provider::LeapEntry]=&[{entries}];\n");
        Ok(source)
    })();
    stkcraft_trace::function_result("time::build::transition_source", || {
        stkcraft_trace::json!({
            "input":{"rows":rows.len(),"policy_v1_sha256":POLICY_V1},"output":{"bytes":result.as_ref().ok().map(String::len)},"error":result.as_ref().err()
        })
    });
    result
}

#[cfg(not(test))]
fn main() -> Result<(), &'static str> {
    let result = (|| {
        println!("cargo:rerun-if-changed=build.rs");
        let dir = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing build output")?);
        let table = provider::LeapSecondTable::builtin().map_err(|_| "time provider table unavailable")?;
        let source = transition_source(table.entries())?;
        std::fs::write(dir.join("transitions.rs"), source).map_err(|_| "cannot emit UTC transition data")
    })();
    stkcraft_trace::function_result("time::build::main", || {
        stkcraft_trace::json!({
            "input":{"provider":"stkcraft-time","policy_v1_sha256":POLICY_V1},
            "output":{"emitted":result.is_ok()},"error":result.as_ref().err()
        })
    });
    result
}

#[cfg(test)]
#[test]
fn transition_identity_guards_every_row() -> Result<(), &'static str> {
    let table = provider::LeapSecondTable::builtin().map_err(|_| "missing provider data")?;
    let mut rows = table.entries().to_vec();
    let source = transition_source(&rows)?;
    assert_eq!(source, include_str!(concat!(env!("OUT_DIR"), "/transitions.rs")));
    assert!(!source.contains("KPL/LSK"));
    assert!(transition_source(&[]).is_err());
    for at in 0..rows.len() {
        rows[at].delta_at += 1;
        assert!(transition_source(&rows).is_err());
        rows[at].delta_at -= 1;
        rows[at].jdn += 1;
        assert!(transition_source(&rows).is_err());
        rows[at].jdn -= 1;
    }
    Ok(())
}
