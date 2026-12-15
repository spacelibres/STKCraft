//! One rule for the hosts body trajectories are sampled about, shared by every GUI view, the PNG
//! export, the app's headless screenshot, the control-channel screenshot and the CLI render.

use crate::BodyCatalog;

/// The kind of view a set of body trajectories is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrajectoryView {
    /// A view that draws no body trajectories (the 2D map, the galaxy).
    None,
    /// The solar-system view: trajectories about the Sun.
    SolarSystem,
    /// A globe about a focus body: trajectories about the focus and its catalog parent.
    Globe,
    /// The 2D orbit view: trajectories about the focus only.
    Orbit2d,
}

impl TrajectoryView {
    fn trace_name(self) -> &'static str {
        match self {
            TrajectoryView::None => "none",
            TrajectoryView::SolarSystem => "solar_system",
            TrajectoryView::Globe => "globe",
            TrajectoryView::Orbit2d => "orbit_2d",
        }
    }
}

/// Hosts to sample body trajectories about for `view` focused on `focus` (a catalog id; trimmed and
/// lowercased). `None` gives no host; the solar-system view, or the focus `solar-system`, gives the
/// Sun; the 2D orbit view gives the focus; a globe gives the focus and, when the catalog has one, its
/// parent. An unknown focus is kept as given, without a parent, so the trajectory query reports it.
///
/// DEBUG contract `render::trajectory_hosts`: the view class and whether the focus is a catalog body
/// in; the host count and host ids out. Host ids outside the catalog are recorded as `unknown`, never
/// as their text.
pub fn trajectory_hosts(view: TrajectoryView, focus: &str) -> Vec<String> {
    let focus = focus.trim().to_ascii_lowercase();
    let hosts = trajectory_hosts_untraced(view, &focus);
    stkcraft_trace::function_result("render::trajectory_hosts", || {
        let ids: Vec<&str> = hosts.iter().map(|host| if BodyCatalog::get(host).is_some() { host.as_str() } else { "unknown" }).collect();
        stkcraft_trace::json!({
            "input": {"view": view.trace_name(), "focus_known": BodyCatalog::get(&focus).is_some() || focus == "solar-system"},
            "output": {"host_count": hosts.len(), "hosts": ids},
        })
    });
    hosts
}

fn trajectory_hosts_untraced(view: TrajectoryView, focus: &str) -> Vec<String> {
    if view == TrajectoryView::None {
        return Vec::new();
    }
    if view == TrajectoryView::SolarSystem || focus == "solar-system" {
        return vec!["sun".to_string()];
    }
    let mut hosts = vec![focus.to_string()];
    if view == TrajectoryView::Globe {
        if let Some(parent) = BodyCatalog::get(focus).and_then(|body| body.parent) {
            hosts.push(parent.to_string());
        }
    }
    hosts
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }

    #[test]
    fn every_view_asks_for_its_hosts_by_one_rule() {
        use TrajectoryView::*;
        let cases: [(TrajectoryView, &str, &[&str]); 13] = [
            (Globe, "earth", &["earth", "sun"]),
            (Globe, "titan", &["titan", "saturn"]),
            (Globe, "moon", &["moon", "earth"]),
            (Globe, "sun", &["sun"]),
            (Globe, " Earth ", &["earth", "sun"]),
            (Globe, "solar-system", &["sun"]),
            (SolarSystem, "earth", &["sun"]),
            (SolarSystem, "titan", &["sun"]),
            (Orbit2d, "mars", &["mars"]),
            (Orbit2d, "titan", &["titan"]),
            (None, "earth", &[]),
            (None, "solar-system", &[]),
            (Globe, "Not-A-Body", &["not-a-body"]),
        ];
        for (view, focus, want) in cases {
            assert_eq!(trajectory_hosts(view, focus), want, "{view:?} {focus:?}");
        }
    }

    #[test]
    fn trajectory_hosts_traces_classes_without_unknown_text() {
        let sink = std::sync::Arc::new(Capture::default());
        let guard = stkcraft_trace::install(sink.clone());
        trajectory_hosts(TrajectoryView::Globe, "earth");
        trajectory_hosts(TrajectoryView::Orbit2d, "Secret-Name");
        trajectory_hosts(TrajectoryView::None, "earth");
        trajectory_hosts(TrajectoryView::SolarSystem, "moon");
        drop(guard);
        let records: Vec<_> = sink.0.lock().unwrap().iter().filter(|record| record["function"] == "render::trajectory_hosts").cloned().collect();
        assert_eq!(records.len(), 4);
        let views: Vec<&str> = records.iter().map(|record| record["input"]["view"].as_str().unwrap()).collect();
        assert_eq!(views, ["globe", "orbit_2d", "none", "solar_system"]);
        let known: Vec<bool> = records.iter().map(|record| record["input"]["focus_known"].as_bool().unwrap()).collect();
        assert_eq!(known, [true, false, true, true]);
        let counts: Vec<u64> = records.iter().map(|record| record["output"]["host_count"].as_u64().unwrap()).collect();
        assert_eq!(counts, [2, 1, 0, 1]);
        assert_eq!(records[0]["output"]["hosts"], stkcraft_trace::json!(["earth", "sun"]));
        assert_eq!(records[1]["output"]["hosts"], stkcraft_trace::json!(["unknown"]));
        assert_eq!(records[3]["output"]["hosts"], stkcraft_trace::json!(["sun"]));
        for record in &records {
            let text = record.to_string().to_ascii_lowercase();
            assert!(!text.contains("secret"), "unknown focus text in trace: {text}");
        }
    }
}
