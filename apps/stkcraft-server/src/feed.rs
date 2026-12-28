//! Bounded per-ticket progress. Result bytes never enter the event history.
use crate::*;
use std::collections::VecDeque;
use stkcraft_compute_api::events::{self, Event, Notice, Subscription};

const HISTORY: usize = 64;

#[derive(Default)]
pub(super) struct Feed {
    buffer: VecDeque<Notice>,
    unavailable: bool,
}

impl Feed {
    pub(super) fn observe(&mut self, backend: &str, p: &Progress) {
        let changed = self.buffer.back().is_none_or(|last| last.progress != *p);
        let saved = (|| {
            if self.unavailable {
                return None;
            }
            if !changed {
                return Some(());
            }
            let sequence = self.buffer.back().map_or(0, |v| v.sequence).checked_add(1).filter(|n| *n <= MAX_REMOTE_ID)?;
            let data_snapshot_id = events::snapshot_id(backend, &p.snapshot)?;
            if self.buffer.len() == HISTORY {
                self.buffer.pop_front();
            }
            self.buffer.push_back(Notice {
                backend_id: backend.into(),
                session_id: p.snapshot.session_id,
                task_id: p.request_id,
                request_id: p.request_id,
                scenario_revision: p.snapshot.scenario_revision,
                data_snapshot_id,
                sequence,
                progress: p.clone(),
            });
            Some(())
        })();
        self.unavailable = saved.is_none();
        function_result(
            "server::Feed::observe",
            || json!({"input":{"id":p.request_id,"phase":p.phase,"state_calls":p.state_calls},"output":{"changed":changed,"retained":self.buffer.len()},"error":self.unavailable}),
        );
    }

    pub(super) fn next(&self, sub: Subscription, terminal: bool) -> Option<Event> {
        let after = sub.after;
        let last = self.buffer.back().map_or(0, |n| n.sequence);
        let next = self.buffer.iter().find(|n| n.sequence > after);
        let result =
            if self.unavailable || after > last || after == last && terminal || next.is_some_and(|n| n.sequence.checked_sub(1) != Some(after)) {
                Some(Event::ResyncRequired(sub.ticket))
            } else {
                next.map(|n| Event::Progress(Box::new(n.clone())))
            };
        function_result(
            "server::Feed::next",
            || json!({"input":{"after":after,"id":sub.ticket.request_id,"terminal":terminal},"output":{"last":last,"ready":result.is_some(),"resync":matches!(result,Some(Event::ResyncRequired(_)))}}),
        );
        result
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use stkcraft_compute_api::events::Cursor;

    #[test]
    fn ordered_resume_bounded_history_and_invalid_transitions() {
        let mut engine = Engine::new();
        let mut service = Service::new(&mut engine).unwrap();
        let (_, bytes) = service.route("GET", "/api/v1/session", &[]);
        let Response::Session(mut hello) = remote::decode(200, &bytes).unwrap() else { panic!("expected service handshake") };
        let ticket = Ticket { session_id: hello.snapshot.session_id, request_id: 1 };
        let mut sub = Subscription { ticket, after: 0 };
        assert!(Cursor::new(&hello, sub).is_none());
        assert!(matches!(service.event(sub, true), Some(Event::ResyncRequired(_))));
        // Exercise control-message ordering only. No simulated scientific results.
        hello.last_request_id = 1;
        hello.retained_task = Some(ticket);
        let mut progress = Progress { snapshot: hello.snapshot.clone(), request_id: 1, state_calls: 0, phase: Phase::Running, error_class: None };
        let mut feed = Feed::default();
        let backend = &hello.capabilities.backend_id;
        let mut cursor = Cursor::new(&hello, sub).unwrap();
        feed.observe(backend, &progress);
        feed.observe(backend, &progress);
        assert_eq!(feed.buffer.len(), 1);
        let first = feed.next(sub, false).unwrap();
        let encode = |v: &Event| serde_json::to_vec(v).unwrap();
        assert!(cursor.decode(&encode(&first)).is_some());
        assert!(cursor.decode(&encode(&first)).is_none());
        assert!(cursor.decode(&encode(&first)).is_none());
        let value = serde_json::to_value(&first).unwrap();
        for pointer in [
            "/data/taskId",
            "/data/sessionId",
            "/data/requestId",
            "/data/sequence",
            "/data/scenarioRevision",
            "/data/progress/requestId",
            "/data/progress/snapshot/revision",
            "/data/dataSnapshotId",
            "/data/backendId",
        ] {
            let mut bad = value.clone();
            let v = bad.pointer_mut(pointer).unwrap();
            *v = if v.is_string() { json!("invalid") } else { json!(v.as_u64().unwrap() + 1) };
            assert!(Cursor::new(&hello, sub).unwrap().decode(&serde_json::to_vec(&bad).unwrap()).is_none(), "{pointer}");
        }
        assert!(Cursor::new(&hello, sub).unwrap().decode(&vec![0; events::MAX_EVENT_BYTES + 1]).is_none());
        for i in 1..=HISTORY {
            progress.state_calls = i as u64;
            feed.observe(backend, &progress);
        }
        let missing = feed.next(sub, false).unwrap();
        assert!(matches!(missing, Event::ResyncRequired(_)));
        assert!(Cursor::new(&hello, sub).unwrap().decode(&encode(&missing)).unwrap().ends_stream());
        sub.after = 1;
        let mut cursor = Cursor::new(&hello, sub).unwrap();
        for _ in 0..HISTORY {
            let event = feed.next(sub, false).unwrap();
            assert!(!cursor.decode(&encode(&event)).unwrap().ends_stream());
            sub.after += 1;
        }
        assert!(feed.next(sub, false).is_none());
        progress.phase = Phase::CancelRequested;
        feed.observe(backend, &progress);
        assert!(cursor.decode(&encode(&feed.next(sub, false).unwrap())).is_some());
        sub.after += 1;
        progress.phase = Phase::Running;
        feed.observe(backend, &progress);
        assert!(cursor.decode(&encode(&feed.next(sub, false).unwrap())).is_none());
        sub.after = MAX_REMOTE_ID;
        assert!(matches!(feed.next(sub, false), Some(Event::ResyncRequired(_))));
        assert!(events::snapshot_id("", &hello.snapshot).is_none());
    }
}
