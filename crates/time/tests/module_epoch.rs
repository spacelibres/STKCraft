#![allow(clippy::unwrap_used)]
#[path = "../build.rs"]
mod provider_build;
use stkcraft_modules::time::Epoch as ModuleEpoch;
use stkcraft_time::{ClockScale, Epoch, EpochParts, TimeError, leap_transitions, tai_minus_utc};

#[test]
fn independent_epoch_uses_tai_midnight_and_keeps_the_fraction() {
    let midnight = Epoch::from_iso_utc("2000-01-01T00:00:00Z").unwrap();
    assert_eq!(midnight.tai_nanoseconds(), 0);
    assert_eq!(midnight.to_module().unwrap().sec(), 32);
    for text in [
        "1972-01-01T00:00:00Z",
        "1999-12-31T23:59:59.999999999Z",
        "2016-12-31T23:59:60.999999999Z",
        "2027-05-19T23:59:59.999999999Z",
        "2027-05-20T00:00:00.000000001Z",
        "2040-02-29T12:34:56.123456789Z",
    ] {
        let t = Epoch::from_iso_utc(text).unwrap();
        let wire = t.to_module().unwrap();
        let tai = t.reading(ClockScale::Tai).unwrap().nanoseconds_since_2000_midnight();
        assert_eq!(tai, i128::from(wire.sec()) * 1_000_000_000 + i128::from(wire.nanos()));
        assert_eq!(Epoch::from_module(wire).unwrap(), t);
        assert_eq!(Epoch::from_utc(t.to_utc().unwrap()).unwrap(), t);
    }
}

#[test]
fn epoch_bridge_checks_both_limits_and_the_policy() {
    const LIMIT: i64 = 9_007_199_254_740_991;
    for seconds in [-LIMIT, LIMIT] {
        let t = Epoch::from_parts(EpochParts { seconds, nanoseconds: 999_999_999 }).unwrap();
        assert_eq!(Epoch::from_module(t.to_module().unwrap()).unwrap(), t);
    }
    for seconds in [i64::MIN, -LIMIT + 31, LIMIT + 33, i64::MAX] {
        assert!(Epoch::from_module(ModuleEpoch::checked_from_parts(seconds, 0).unwrap()).is_err());
    }
    for ns in [i128::MIN, i128::MAX] {
        assert!(Epoch::from_tai_nanoseconds(ns).to_module().is_err());
    }
    assert_eq!(leap_transitions().len(), 28);
    assert_eq!(leap_transitions().first(), Some(&(63_072_000, 10)));
    assert_eq!(leap_transitions().last(), Some(&(1_483_228_800, 37)));
    assert!(matches!(Epoch::from_iso_utc("1971-12-31T23:59:59Z"), Err(TimeError::BeforeUtcTable)));
    assert!(matches!(Epoch::from_iso_utc("2027-05-19T23:59:60Z"), Err(TimeError::InvalidLeapSecond)));
    assert!(matches!(tai_minus_utc(i64::MIN), Err(TimeError::BeforeUtcTable)));
    assert_eq!(tai_minus_utc(i64::MAX).unwrap(), 37);
    for &(at, offset) in leap_transitions() {
        assert_eq!(tai_minus_utc(at).unwrap(), offset);
        if offset > 10 {
            assert_eq!(tai_minus_utc(at - 1).unwrap(), offset - 1);
        }
    }
}
