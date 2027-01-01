use super::*;

fn list(header: &str, rows: &str) -> String {
    format!("StK.v.8.0\r\n# synthetic\r\nbegin\tINTERVALLIST\r\n{header}\r\nBEGIN  Intervals\r\n{rows}\r\nEnd intervals\r\nend intervallist\r\n")
}

#[test]
fn leap_and_file_epoch_preserve_ticks_across_both_encodings() {
    let project = Epoch::from_iso_utc("2017-01-01T00:00:00Z").unwrap();
    let body = list("ScenarioEpoch 31 Dec 2016 23:59:59.25", "-0.25 0.750000001  Site/NotAnInstruction\n\"1.75\" 1.750000001");
    let parsed = parse(&body, project).unwrap();
    assert_eq!(parsed.version, (8, 0));
    assert_eq!(parsed.rows_with_data, 1);
    assert_eq!(
        parsed.intervals,
        [
            [Epoch::from_iso_utc("2016-12-31T23:59:59Z").unwrap(), Epoch::from_iso_utc("2016-12-31T23:59:60.000000001Z").unwrap()],
            [project, project.checked_add(TimeSpan::from_nanoseconds(1)).unwrap()]
        ]
    );
    let minutes = parsed.windows_minutes(project).unwrap();
    assert_eq!(minutes[0][0], -2. / 60.);
    assert_eq!(minutes[1], [0., 1e-9 / 60.]);
    for encoding in [Encoding::Utcg, Encoding::EpochSeconds] {
        let out = write(&parsed.intervals, encoding, project).unwrap();
        assert!(!out.contains("Site"));
        if encoding == Encoding::Utcg {
            assert!(out.contains("23:59:60.000000001"));
        }
        let again = parse(&out, Epoch::default()).unwrap();
        assert_eq!(parsed.intervals, again.intervals);
        assert_eq!(again.rows_with_data, 0);
    }
}

#[test]
fn refuses_unrepresentable_clock_values_without_rounding_or_partial_output() {
    let body = list("dateunitabrv utcg", r#""19 May 2027 23:59:59.999999999" "20 May 2027 00:00:00""#);
    let parsed = parse(&body, Epoch::default()).unwrap();
    assert_eq!(parsed.intervals[0][1].duration_since(parsed.intervals[0][0]).unwrap().as_nanoseconds(), 1);
    assert!(parsed.windows_minutes(Epoch::default()).is_err());
    assert!(parsed.windows_minutes(parsed.intervals[0][0]).is_ok());
    for bad in ["19 May 2027 23:59:60", "20 May 2027 23:59:60", "31 Dec 2026 23:59:59.0000000000", "31 Feb 2025 01:02:03", "1 Jan 1971 00:00:00"] {
        assert!(parse(&body.replace("19 May 2027 23:59:59.999999999", bad), Epoch::default()).is_err(), "{bad}");
    }
    assert!(write(&[[Epoch::default(); 2]], Encoding::Utcg, Epoch::default()).is_err());
    assert!(write(&parsed.intervals, Encoding::EpochSeconds, Epoch::from_tai_nanoseconds(i128::MAX)).is_err());
}

#[test]
fn invalid_documents_reject_unknown_clocks_partial_sections_and_excess_work() {
    let ok = list("", "0 1");
    for text in [
        list("DateUnitAbrv UTCG", "0 1"),
        list("DateUnitAbrv LCLG", "0 1"),
        list("DateUnitAbrv UTCG\nScenarioEpoch 1 Jan 2017 00:00:00", "0 1"),
        list("ScenarioEpoch 1 Jan 2017 00:00:00\nScenarioEpoch 1 Jan 2017 00:00:00", "0 1"),
        list("", "1 2\n1 1"),
        list("", "2 1"),
        list("", "-1 2.1111111111"),
        list("", "NaN 1"),
        list("", "0 \"1\"x"),
        list("", "0 1\0"),
        list("", "0 1\r2 3"),
        list("", "0 1 附加"),
        list("", "0 1\nBEGIN Intervals"),
        list("", "0"),
        list("", "0 1\n2"),
        ok.replace("8.0", "14.0"),
        ok.replace("8.0", "8.0.1"),
        ok.replace("End intervals", ""),
        format!("\n{ok}"),
        format!("{ok}1 2"),
        list("", &"0 1\n".repeat(MAX_ROWS + 1)),
        list("", &"x".repeat(MAX_LINE + 1)),
        "a".repeat(MAX_BYTES + 1),
    ] {
        assert!(parse(&text, Epoch::default()).is_err(), "{:?}", text.get(..text.len().min(100)));
    }
}
