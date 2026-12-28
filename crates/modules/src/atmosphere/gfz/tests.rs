use super::*;
use chrono::TimeZone;
use serde_json::Value;
use std::sync::{Arc, Mutex};

fn instant() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2017, 1, 1, 0, 0, 0).single().unwrap()
}

fn fixtures() -> [Value; 3] {
    let date = instant();
    let stamp = |t: DateTime<Utc>| t.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let meta = json!({"license":"CC BY 4.0","source":"GFZ Potsdam"});
    let dates = (-40..=40).map(|d| stamp(date + TimeDelta::days(d))).collect::<Vec<_>>();
    let bins = (-19..=1).map(|lag| stamp(date + TimeDelta::hours(3 * lag))).collect::<Vec<_>>();
    [
        json!({"datetime":dates,"meta":meta,"Fobs":(60..=140).collect::<Vec<_>>()}),
        json!({"datetime":[stamp(date)],"meta":meta,"Ap":[12],"Apstatus":["def"]}),
        json!({"datetime":bins,"meta":meta,"ap":(1..=21).collect::<Vec<_>>(),"status":vec!["def";21]}),
    ]
}

fn pin(bytes: &[u8]) -> PinnedJson<'_> {
    PinnedJson { bytes, sha256: Sha256::digest(bytes).into() }
}

fn open(data: [Value; 3]) -> Result<GfzArchive, WeatherError> {
    let [flux, daily, history] = data.map(|v| serde_json::to_vec(&v).unwrap());
    GfzArchive::open(pin(&flux), pin(&daily), Some(pin(&history)))
}

#[test]
fn gfz_is_calendar_based_and_keeps_both_sides_of_three_hour_boundaries() {
    let archive = open(fixtures()).unwrap();
    let at = instant();
    let solar = [7; 32];
    let (first, digest) = archive.activity(at, ApMode::History, 23.5, solar).unwrap();
    assert_eq!(first.daily_f107_sfu, 99.);
    assert_eq!(first.mean81_f107_sfu, 100.);
    assert_eq!(first.ap, Ap::History([12., 20., 19., 18., 17., 12.5, 4.5]));
    let transition = at + TimeDelta::hours(3);
    let before = transition - TimeDelta::nanoseconds(1);
    assert_eq!(archive.activity(before, ApMode::History, 23.5, solar).unwrap().0.ap, first.ap);
    let next = archive.activity(transition, ApMode::History, 23.5, solar).unwrap();
    assert_eq!(next.0.ap, Ap::History([12., 21., 20., 19., 18., 13.5, 5.5]));
    let (daily, daily_pin) = archive.activity(at, ApMode::Daily, 23.5, solar).unwrap();
    assert_eq!(daily.ap, Ap::Daily(12.));
    assert_ne!(digest, daily_pin);
    assert_ne!(archive.activity(at, ApMode::History, 23.5, [1; 32]).unwrap().1, digest);
    let [flux, ap, _] = fixtures().map(|v| serde_json::to_vec(&v).unwrap());
    let without = GfzArchive::open(pin(&flux), pin(&ap), None).unwrap();
    assert_eq!(without.activity(at, ApMode::Daily, 23.5, solar).unwrap().1, daily_pin);
    assert_eq!(without.activity(at, ApMode::History, 23.5, solar), Err(WeatherError::MissingHistory));
    let leap = Utc.with_ymd_and_hms(2016, 12, 31, 23, 59, 59).single().unwrap().with_nanosecond(1_000_000_000).unwrap();
    assert_eq!(archive.activity(leap, ApMode::History, 23.5, solar), Err(WeatherError::Time));
    for hours in [-1., 24., f64::NAN] {
        assert_eq!(archive.activity(at, ApMode::Daily, hours, solar), Err(WeatherError::SolarTime));
    }
}

#[test]
fn gfz_definitive_ap_and_full_centered_flux_are_required() {
    use WeatherError::*;
    for (index, field, i, bad, expected) in [
        (0, "Fobs", 0, json!(-1), MissingFlux),
        (0, "Fobs", 80, Value::Null, MissingFlux),
        (1, "Apstatus", 0, json!("pre"), MissingDailyAp),
        (1, "Ap", 0, Value::Null, MissingDailyAp),
        (2, "ap", 0, json!(-1), MissingHistory),
        (2, "status", 19, json!("now"), MissingHistory),
    ] {
        let mut data = fixtures();
        data[index][field][i] = bad;
        let archive = open(data).unwrap();
        assert_eq!(archive.activity(instant(), ApMode::History, 0., [1; 32]), Err(expected));
    }
    let mut changed = fixtures();
    changed[0]["Fobs"][0] = json!(141.);
    let sample = |f| open(f).unwrap().activity(instant(), ApMode::History, 0., [1; 32]).unwrap();
    let original = sample(fixtures());
    let modified = sample(changed);
    assert_ne!(original.1, modified.1);
    assert_eq!(modified.0.mean81_f107_sfu, 101.);
}

#[test]
fn gfz_rejects_ambiguous_wrong_or_unpinned_input_and_traces_only_review_fields() {
    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let sink = Arc::new(Capture::default());
    let scope = stkcraft_trace::install(sink.clone());
    let archive = open(fixtures()).unwrap();
    archive.activity(instant(), ApMode::History, 1., [7; 32]).unwrap();
    assert!(archive.activity(instant(), ApMode::History, 1., [0; 32]).is_err());
    let [flux, daily, three] = fixtures().map(|v| serde_json::to_vec(&v).unwrap());
    let wrong = PinnedJson { bytes: &flux, sha256: [0; 32] };
    assert!(matches!(GfzArchive::open(wrong, pin(&daily), None), Err(WeatherError::Source)));
    assert!(GfzArchive::open(pin(&flux), pin(&three), Some(pin(&daily))).is_err());
    assert!(GfzArchive::open(pin(&vec![b' '; MAX_BYTES + 1]), pin(&daily), None).is_err());
    for (index, field, bad) in [
        (0, "Fadj", json!([1.])),
        (1, "Apstatus", json!([])),
        (1, "Ap", json!([401])),
        (0, "meta", json!({"license":"CC BY 4.0","source":"private-marker"})),
        (2, "unknown", Value::Null),
    ] {
        let mut data = fixtures();
        data[index][field] = bad;
        assert!(open(data).is_err());
    }
    for invalid in ["2017-01-01T00:00:00Z", "2017-01-01T03:01:00Z", "2017-01-01T03:00:00+00:00", "2017-02-30T03:00:00Z"] {
        let mut data = fixtures();
        data[2]["datetime"][20] = json!(invalid);
        assert!(open(data).is_err());
    }
    drop(scope);
    let logs = sink.0.lock().unwrap();
    for name in ["Series::read", "GfzArchive::open", "GfzArchive::activity"] {
        let calls = logs.iter().filter(|v| v["function"] == format!("modules::gfz::{name}")).collect::<Vec<_>>();
        assert!(calls.iter().any(|v| v["error"].is_string()));
        assert!(calls.iter().any(|v| v["error"].is_null()));
    }
    assert!(!serde_json::to_string(&*logs).unwrap().contains("private-marker"));
}
