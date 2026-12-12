//! Scoped, opt-in function diagnostics for lower-level crates.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use serde_json::Value;
pub use serde_json::json;
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The application owns the sink; libraries must not write files or expose raw data.
pub trait Sink: Send + Sync {
    fn function_start(&self, _call_id: u64, _function: &'static str, _input: &Value) {}
    fn function_result(&self, call_id: u64, function: &'static str, input: Value, output: Value);
}

/// Pending input is captured before the original function moves or mutates its arguments.
pub struct Invocation {
    sink: Arc<dyn Sink>,
    call_id: u64,
    function: &'static str,
    input: Value,
}

/// Preserve non-finite IEEE values explicitly instead of silently turning them into JSON null.
pub fn number(value: f64) -> Value {
    if value.is_nan() {
        Value::String("NaN".into())
    } else if value == f64::INFINITY {
        Value::String("+Infinity".into())
    } else if value == f64::NEG_INFINITY {
        Value::String("-Infinity".into())
    } else {
        serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
    }
}

/// Start a diagnostic call only in a test scope. The input closure must redact user data.
pub fn begin(function: &'static str, input: impl FnOnce() -> Value) -> Option<Invocation> {
    if EMITTING.try_with(Cell::get).unwrap_or(true) {
        return None;
    }
    let sink = ACTIVE.try_with(|active| active.try_borrow().ok().and_then(|slot| slot.clone())).ok().flatten()?;
    if EMITTING.try_with(|flag| flag.replace(true)).unwrap_or(true) {
        return None;
    }
    let _guard = EmissionGuard;
    let input = capture(input)?;
    let call_id = NEXT_CALL.fetch_add(1, Ordering::Relaxed);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sink.function_start(call_id, function, &input)));
    #[cfg(target_arch = "wasm32")]
    sink.function_start(call_id, function, &input);
    Some(Invocation { sink, call_id, function, input })
}

/// Emit a finished call while protecting the operation from diagnostic recursion or sink failure.
pub fn finish(invocation: Option<Invocation>, output: impl FnOnce() -> Value) {
    if let Some(invocation) = invocation {
        let emitting = EMITTING.try_with(|flag| flag.replace(true)).unwrap_or(true);
        if !emitting {
            let _guard = EmissionGuard;
            let Some(values) = capture(output) else {
                return;
            };
            #[cfg(not(target_arch = "wasm32"))]
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                invocation.sink.function_result(invocation.call_id, invocation.function, invocation.input, values)
            }));
            #[cfg(target_arch = "wasm32")]
            invocation.sink.function_result(invocation.call_id, invocation.function, invocation.input, values);
        }
    }
}

/// A diagnostic formatter must never turn an otherwise successful computation into a panic.
fn capture(operation: impl FnOnce() -> Value) -> Option<Value> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation)).ok()
    }
    #[cfg(target_arch = "wasm32")]
    {
        Some(operation())
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<Arc<dyn Sink>>> = RefCell::new(None);
    static EMITTING: Cell<bool> = const { Cell::new(false) };
}

static NEXT_CALL: AtomicU64 = AtomicU64::new(1);

struct EmissionGuard;
impl Drop for EmissionGuard {
    fn drop(&mut self) {
        let _ = EMITTING.try_with(|flag| flag.set(false));
    }
}

struct Restore(Option<Arc<dyn Sink>>);
impl Drop for Restore {
    fn drop(&mut self) {
        let previous = self.0.take();
        let _ = ACTIVE.try_with(|active| {
            if let Ok(mut slot) = active.try_borrow_mut() {
                *slot = previous;
            }
        });
    }
}

/// Attach a sink only to the current thread and restore any surrounding scope.
pub fn with_sink<R>(sink: Arc<dyn Sink>, operation: impl FnOnce() -> R) -> R {
    let previous = ACTIVE.try_with(|active| active.try_borrow_mut().ok().map(|mut slot| slot.replace(sink))).ok().flatten();
    match previous {
        Some(previous) => {
            let _restore = Restore(previous);
            operation()
        }
        None => operation(),
    }
}

/// Copy the current sink explicitly when launching a worker; thread-local state is not inherited.
pub fn current_sink() -> Option<Arc<dyn Sink>> {
    ACTIVE.try_with(|active| active.try_borrow().ok().and_then(|slot| slot.clone())).ok().flatten()
}

/// Run a worker in the same diagnostic scope as the thread that created it.
pub fn with_inherited_sink<R>(sink: Option<Arc<dyn Sink>>, operation: impl FnOnce() -> R) -> R {
    match sink {
        Some(sink) => with_sink(sink, operation),
        None => operation(),
    }
}

/// Evaluate inputs and outputs only when a diagnostic sink is active.
pub fn function<R>(name: &'static str, input: impl FnOnce() -> Value, operation: impl FnOnce() -> R, output: impl FnOnce(&R) -> Value) -> R {
    let invocation = begin(name, input);
    let result = operation();
    finish(invocation, || output(&result));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    #[derive(Default)]
    struct Capture(Mutex<Vec<(String, Value, Value)>>);
    impl Sink for Capture {
        fn function_result(&self, _call_id: u64, name: &'static str, input: Value, output: Value) {
            self.0.lock().unwrap().push((name.into(), input, output));
        }
    }
    #[test]
    fn scope_restores_sink_and_reports_values() {
        let sink = Arc::new(Capture::default());
        let result = with_sink(sink.clone(), || function("add", || serde_json::json!({"x":2}), || 3, |n| serde_json::json!({"value":n})));
        assert_eq!(result, 3);
        assert_eq!(sink.0.lock().unwrap()[0].2["value"], 3);
        function("outside", || Value::Null, || (), |_| Value::Null);
        assert_eq!(sink.0.lock().unwrap().len(), 1);
    }

    #[test]
    fn inherited_scope_records_worker_and_restores_parent() {
        let sink = Arc::new(Capture::default());
        with_sink(sink.clone(), || {
            let inherited = current_sink();
            let worker = std::thread::spawn(move || {
                with_inherited_sink(inherited, || function("worker", || json!({"input": 2}), || 4, |value| json!({"output": value})))
            });
            assert_eq!(worker.join().unwrap(), 4);
        });
        assert!(current_sink().is_none());
        let records = sink.0.lock().unwrap();
        assert_eq!(records[0].0, "worker");
        assert_eq!(records[0].1["input"], 2);
        assert_eq!(records[0].2["output"], 4);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn failed_diagnostic_formatter_does_not_change_computation() {
        let sink = Arc::new(Capture::default());
        let value = with_sink(sink, || function("test", || panic!("formatter failed"), || 7, |_| json!(null)));
        assert_eq!(value, 7);
    }
}
