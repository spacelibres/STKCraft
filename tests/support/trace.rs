//! Shared observation of scoped DEBUG calls in scientific regression tests.
use std::sync::{Arc, Mutex};
use stkcraft_trace::{Sink, Value};

#[derive(Default)]
struct Capture(Mutex<Vec<Value>>);

impl Sink for Capture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: Value) {
        self.0.lock().unwrap().push(fields);
    }
}

pub fn capture(run: impl FnOnce()) -> Vec<Value> {
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    run();
    drop(guard);
    std::mem::take(&mut *sink.0.lock().unwrap())
}
