//! Injectable DEBUG function traces for lower-layer crates.
//!
//! Lower layers (time, frames, ephem, astro, scenario, access, ...) cannot own log files or
//! depend on the engine. They call [`function_result`] with a function name and explicitly
//! whitelisted fields; an application installs a [`Sink`] for the current thread with
//! [`install`]. Without a sink, or when the sink has DEBUG disabled, the field closure is never
//! evaluated, so tracing costs one thread-local lookup.
//!
//! Guards:
//! - No I/O and no panics here; the sink owns writing and its failures.
//! - Each function records at most [`MAX_RECORDS_PER_FUNCTION`] results per installed scope;
//!   further calls are only counted and reported once, as `function.suppressed`, when the scope
//!   ends. This keeps sampling loops (access, trajectories) from flooding the log.
//! - Calls made while a record is being built or written (from the field closure or the sink
//!   itself) are ignored, so tracing cannot recurse.
//! - The sink is per thread: work moved to another thread is untraced until it installs one.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

pub use serde_json::{Value, json};

/// Records kept per function name in one installed scope before further calls are only counted.
pub const MAX_RECORDS_PER_FUNCTION: u32 = 16;

/// Destination for DEBUG records, supplied by the application layer.
pub trait Sink: Send + Sync {
    fn debug_enabled(&self) -> bool;
    fn record_debug(&self, event: &'static str, fields: Value);
}

struct State {
    sink: Option<Arc<dyn Sink>>,
    counts: BTreeMap<&'static str, u32>,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State { sink: None, counts: BTreeMap::new() }) };
}

/// Restores the previously installed sink when dropped.
#[must_use = "the sink is uninstalled when the guard is dropped"]
pub struct SinkGuard {
    previous: Option<State>,
}

/// Install `sink` for the current thread until the returned guard is dropped. Nested installs
/// restore the outer sink and its record counts. If the thread-local state is unavailable
/// (thread teardown, or a call from inside a sink), nothing is installed.
pub fn install(sink: Arc<dyn Sink>) -> SinkGuard {
    let previous = STATE
        .try_with(|state| {
            state.try_borrow_mut().ok().map(|mut state| State { sink: state.sink.replace(sink), counts: std::mem::take(&mut state.counts) })
        })
        .ok()
        .flatten();
    SinkGuard { previous }
}

impl Drop for SinkGuard {
    fn drop(&mut self) {
        let Some(previous) = self.previous.take() else {
            return;
        };
        let _ = STATE.try_with(|state| {
            let Ok(mut state) = state.try_borrow_mut() else {
                return;
            };
            let suppressed: BTreeMap<&'static str, u32> = state
                .counts
                .iter()
                .filter(|(_, count)| **count > MAX_RECORDS_PER_FUNCTION)
                .map(|(function, count)| (*function, count - MAX_RECORDS_PER_FUNCTION))
                .collect();
            if let Some(sink) = state.sink.as_ref().filter(|sink| !suppressed.is_empty() && sink.debug_enabled()) {
                sink.record_debug("function.suppressed", json!({"limit_per_function": MAX_RECORDS_PER_FUNCTION, "suppressed": suppressed}));
            }
            *state = previous;
        });
    }
}

/// Record one function result. `fields` should be an object of whitelisted inputs, outputs and
/// error classes with units, time scale and frame; it is evaluated only when the record is kept.
/// The `function` name is inserted into the object.
pub fn function_result(function: &'static str, fields: impl FnOnce() -> Value) {
    let _ = STATE.try_with(|state| {
        // Holding the borrow while building and writing makes re-entrant calls no-ops.
        let Ok(mut state) = state.try_borrow_mut() else {
            return;
        };
        let Some(sink) = state.sink.clone() else {
            return;
        };
        if !sink.debug_enabled() {
            return;
        }
        let count = state.counts.entry(function).or_insert(0);
        *count = count.saturating_add(1);
        if *count > MAX_RECORDS_PER_FUNCTION {
            return;
        }
        let record = match fields() {
            Value::Object(mut map) => {
                map.insert("function".into(), Value::from(function));
                Value::Object(map)
            }
            other => json!({"function": function, "fields": other}),
        };
        sink.record_debug("function.result", record);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Capture {
        enabled: bool,
        records: Mutex<Vec<(&'static str, Value)>>,
    }

    impl Sink for Capture {
        fn debug_enabled(&self) -> bool {
            self.enabled
        }
        fn record_debug(&self, event: &'static str, fields: Value) {
            // A sink that calls traced code must not recurse.
            function_result("inside_sink", || json!({}));
            self.records.lock().unwrap().push((event, fields));
        }
    }

    fn capture(enabled: bool) -> Arc<Capture> {
        Arc::new(Capture { enabled, records: Mutex::new(Vec::new()) })
    }

    #[test]
    fn no_sink_or_disabled_sink_never_builds_fields() {
        let built = AtomicUsize::new(0);
        let build = || {
            built.fetch_add(1, Ordering::Relaxed);
            json!({})
        };
        function_result("f", build);
        let disabled = capture(false);
        let guard = install(disabled.clone());
        function_result("f", build);
        drop(guard);
        assert_eq!(built.load(Ordering::Relaxed), 0);
        assert!(disabled.records.lock().unwrap().is_empty());
    }

    #[test]
    fn records_function_name_and_fields() {
        let sink = capture(true);
        let guard = install(sink.clone());
        function_result("Demo::f", || json!({"input": {"minutes": 1.5}, "output": {"tai_s": 90.0}}));
        function_result("Demo::g", || json!(7));
        drop(guard);
        let records = sink.records.lock().unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].0, "function.result");
        assert_eq!(records[0].1["function"], "Demo::f");
        assert_eq!(records[0].1["input"]["minutes"], 1.5);
        assert_eq!(records[1].1, json!({"function": "Demo::g", "fields": 7}));
        assert!(!records.iter().any(|(_, fields)| fields["function"] == "inside_sink"));
    }

    #[test]
    fn records_are_capped_per_function_and_summarised() {
        let sink = capture(true);
        let guard = install(sink.clone());
        for index in 0..(MAX_RECORDS_PER_FUNCTION + 5) {
            function_result("loop", || json!({"index": index}));
        }
        function_result("other", || json!({}));
        drop(guard);
        let records = sink.records.lock().unwrap();
        let kept = records.iter().filter(|(_, fields)| fields["function"] == "loop").count();
        assert_eq!(kept, MAX_RECORDS_PER_FUNCTION as usize);
        assert!(records.iter().any(|(_, fields)| fields["function"] == "other"));
        let (event, summary) = records.last().unwrap();
        assert_eq!(*event, "function.suppressed");
        assert_eq!(summary["suppressed"]["loop"], 5);
        assert!(summary["suppressed"].get("other").is_none());
    }

    #[test]
    fn nested_install_restores_outer_sink_and_counts() {
        let outer = capture(true);
        let inner = capture(true);
        let outer_guard = install(outer.clone());
        function_result("f", || json!({"scope": "outer"}));
        {
            let _inner_guard = install(inner.clone());
            function_result("f", || json!({"scope": "inner"}));
        }
        function_result("f", || json!({"scope": "outer-again"}));
        drop(outer_guard);
        function_result("f", || json!({"scope": "none"}));
        let scopes = |sink: &Capture| sink.records.lock().unwrap().iter().map(|(_, fields)| fields["scope"].clone()).collect::<Vec<_>>();
        assert_eq!(scopes(&outer), [json!("outer"), json!("outer-again")]);
        assert_eq!(scopes(&inner), [json!("inner")]);
    }

    #[test]
    fn sink_is_not_visible_on_other_threads() {
        let sink = capture(true);
        let guard = install(sink.clone());
        std::thread::spawn(|| function_result("worker", || json!({}))).join().unwrap();
        drop(guard);
        assert!(sink.records.lock().unwrap().is_empty());
    }
}
