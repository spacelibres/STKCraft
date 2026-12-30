//! UI-local navigation commands generated from the same celestial hierarchy as the scene.
use egui::{Key, Modifiers};

// IDs, labels and shortcuts for the timeline toolbar and command palette.
pub(crate) const TRANSPORT: &[(&str, &str, Key, Modifiers, &str)] = &[
    ("ui.timeline.reverse", "Play backward", Key::J, Modifiers::NONE, "J"),
    ("ui.timeline.pause", "Pause playback", Key::K, Modifiers::NONE, "K"),
    ("ui.timeline.forward", "Play forward", Key::L, Modifiers::NONE, "L"),
    ("ui.timeline.step_back", "Step backward", Key::ArrowLeft, Modifiers::NONE, "←"),
    ("ui.timeline.step_forward", "Step forward", Key::ArrowRight, Modifiers::NONE, "→"),
    ("ui.timeline.prev_edge", "Previous boundary", Key::ArrowUp, Modifiers::NONE, "↑"),
    ("ui.timeline.next_edge", "Next boundary", Key::ArrowDown, Modifiers::NONE, "↓"),
    ("ui.timeline.prev_visible", "Previous visible source boundary", Key::ArrowUp, Modifiers::SHIFT, "Shift+↑"),
    ("ui.timeline.next_visible", "Next visible source boundary", Key::ArrowDown, Modifiers::SHIFT, "Shift+↓"),
];

pub(crate) const STEPS_MS: &[(&str, u32)] = &[
    ("ui.timeline.step_100ms", 100),
    ("ui.timeline.step_1", 1000),
    ("ui.timeline.step_10", 10_000),
    ("ui.timeline.step_60", 60_000),
    ("ui.timeline.step_600", 600_000),
];

pub(crate) const RATES: &[(&str, f64)] = &[
    ("ui.timeline.rate_quarter", 0.25),
    ("ui.timeline.rate_1", 1.),
    ("ui.timeline.rate_10", 10.),
    ("ui.timeline.rate_60", 60.),
    ("ui.timeline.rate_600", 600.),
    ("ui.timeline.rate_3600", 3600.),
];

pub(crate) const LLA_VIEWS: [(&str, &str, crate::Icon); 5] = [
    ("ui.report.lla_position", "LLA position", crate::Icon::Globe),
    ("ui.report.lla_rates", "LLA rates", crate::Icon::Rates),
    ("ui.report.lla_heading", "Velocity heading", crate::Icon::Aer),
    ("ui.report.lla_speed", "Speed magnitudes", crate::Icon::Velocity),
    ("ui.report.lla_centric", "Geocentric subpoint", crate::Icon::Position),
];

pub fn navigation_commands(language: crate::Language) -> Vec<(String, String, String)> {
    let mut commands = vec![
        ("view.galaxy".into(), "Milky Way".into(), "View".into()),
        ("view.solar_system".into(), "Solar System".into(), "View".into()),
        ("view.solar_inner".into(), "Inner Solar System".into(), "View".into()),
        ("ui.window.height".into(), language.t("Timeline height").into(), language.t("View").into()),
        ("ui.window.focus".into(), language.t("Focus scene").into(), language.t("View").into()),
        ("ui.window.tree".into(), "Scenario tree".into(), "View".into()),
        ("ui.selection.properties".into(), language.t("Selected object").into(), language.t("Properties").into()),
        ("ui.window.tools".into(), "Properties".into(), "View".into()),
        ("ui.window.time".into(), language.t("Timeline").into(), language.t("View").into()),
        ("ui.window.access".into(), language.t("Access").into(), language.t("Tools").into()),
        ("ui.analysis.cancel".into(), language.t("Cancel analysis").into(), language.t("Tools").into()),
    ];
    for (id, label) in [
        ("ui.timeline.views", "Views"),
        ("ui.timeline.chain_save", "Save chain"),
        ("ui.timeline.chain_run", "Longest remaining path"),
        ("ui.timeline.chain_shortest", "Shortest remaining path"),
        ("ui.timeline.chain_grid", "Sample path selection"),
        ("ui.timeline.chain_edges", "Include path boundaries"),
        ("ui.timeline.chain_all", "Toggle all active paths"),
        ("ui.timeline.chain_live", "Toggle continuous path"),
        ("ui.timeline.chain_sampled", "Toggle sampled path"),
        ("ui.timeline.save", "Save view"),
        ("ui.timeline.delete", "Delete view"),
        ("ui.timeline.replay", "Recompute view"),
        ("ui.timeline.stations", "All stations"),
        ("ui.timeline.report", "Report"),
        ("ui.timeline.aer", "AER"),
        ("ui.timeline.aer_rates", "AER rates"),
        ("ui.timeline.aer_summary", "AER summary"),
        ("ui.timeline.orbit", "ICRF"),
        ("ui.timeline.lighting", "Satellite lighting"),
        ("ui.timeline.lighting_preview", "Low precision lighting preview"),
        ("ui.timeline.lighting_close", "Close lighting tracks"),
        ("ui.timeline.position", "Position"),
        ("ui.timeline.velocity", "Velocity"),
        ("ui.timeline.intervals", "Combine tracks"),
        ("ui.timeline.schedule", "Fixed time offset"),
        ("ui.timeline.schedule_source", "Next schedule source"),
        ("ui.timeline.schedule_apply", "Apply time offset"),
        ("ui.timeline.schedule_prev", "Previous schedule row"),
        ("ui.timeline.schedule_next", "Next schedule row"),
        ("ui.timeline.schedule_origin_start", "Original start"),
        ("ui.timeline.schedule_origin_stop", "Original end"),
        ("ui.timeline.schedule_seek", "Scheduled start"),
        ("ui.timeline.difference", "Compare two tracks"),
        ("ui.timeline.next_a", "Next source A"),
        ("ui.timeline.next_b", "Next source B"),
        ("ui.timeline.swap_sources", "Swap sources"),
        ("ui.timeline.minus", "Only A"),
        ("ui.timeline.reverse_minus", "Only B"),
        ("ui.timeline.xor", "Exclusive to either track"),
        ("ui.timeline.copy_intervals", "Copy combined CSV"),
        ("ui.timeline.any", "Any track"),
        ("ui.timeline.all", "All tracks"),
        ("ui.timeline.gaps", "Access gaps"),
        ("ui.timeline.coincidence", "Concurrent"),
        ("ui.timeline.fewer", "Decrease minimum objects"),
        ("ui.timeline.more", "Increase minimum objects"),
        ("ui.timeline.source", "Select source"),
        ("ui.timeline.destination", "Select destination"),
        ("ui.timeline.previous", "Previous track"),
        ("ui.timeline.next", "Next track"),
        ("ui.timeline.pin", "Pin track"),
        ("ui.timeline.remove", "Unpin track"),
        ("ui.timeline.up", "Move track up"),
        ("ui.timeline.down", "Move track down"),
        ("ui.timeline.visibility", "Toggle track"),
        ("ui.timeline.solo", "Solo track"),
        ("ui.timeline.show_all", "Show all tracks"),
        ("ui.timeline.height", "Track height"),
        ("ui.timeline.in", "Zoom +"),
        ("ui.timeline.out", "Zoom -"),
        ("ui.timeline.fit", "Fit timeline"),
        ("ui.timeline.focus", "Focus interval"),
        ("ui.timeline.bounds", "Window bounds"),
        ("ui.timeline.duration", "Filter intervals"),
        ("ui.timeline.first_intervals", "First N intervals"),
        ("ui.timeline.last_intervals", "Last N intervals"),
        ("ui.timeline.keep_gaps_at_least", "Keep gaps ≥ threshold"),
        ("ui.timeline.keep_gaps_at_most", "Keep gaps ≤ threshold"),
        ("ui.timeline.apply_duration", "Apply interval filter"),
        ("ui.timeline.clear_duration", "Clear interval filter"),
        ("ui.timeline.mark_in", "Mark in"),
        ("ui.timeline.mark_out", "Mark out"),
        ("ui.timeline.mark_clip", "Mark interval"),
        ("ui.timeline.goto_in", "Go to in"),
        ("ui.timeline.goto_out", "Go to out"),
        ("ui.timeline.fit_range", "Zoom to range"),
        ("ui.timeline.loop_range", "Loop range"),
        ("ui.timeline.edit_period", "Use marks for analysis"),
        ("ui.timeline.clear_range", "Clear marks"),
    ] {
        commands.push((id.into(), language.t(label).into(), language.t("Timeline").into()));
    }
    for (id, key, _) in LLA_VIEWS {
        commands.push((id.into(), format!("{} · {}", language.t("Report"), language.t(key)), language.t("Report").into()));
    }
    commands.push(("ui.report.aer_summary".into(), format!("{} · {}", language.t("Report"), language.t("AER summary")), language.t("Report").into()));
    commands.push(("ui.report.aer_rates".into(), format!("{} · {}", language.t("Report"), language.t("AER rates")), language.t("Report").into()));
    for &(id, key, _, _, shortcut) in TRANSPORT {
        commands.push((id.into(), format!("{}  {shortcut}", language.t(key)), language.t("Timeline").into()));
    }
    for &(id, ms) in STEPS_MS {
        commands.push((id.into(), format!("{}  {} s", language.t("Playback step"), f64::from(ms) / 1000.), language.t("Timeline").into()));
    }
    for &(id, rate) in RATES {
        commands.push((id.into(), format!("{}  {rate}×", language.t("Playback speed")), language.t("Timeline").into()));
    }
    for (id, label, _) in stkcraft_render::workspace::CAMERA_TOOLS {
        commands.push((id.into(), language.t(label).into(), language.t("View").into()));
    }
    for node in stkcraft_render::universe::nodes() {
        let label = node.body.map(|body| body.name.to_string()).unwrap_or_else(|| node.id.to_string());
        commands.push((format!("view.focus.{}", node.id), label, "View/Focus".into()));
    }
    stkcraft_trace::function_result(
        "ui::menus::navigation_commands",
        || serde_json::json!({"input":{"language":language.code()},"output":{"commands":commands.len()}}),
    );
    commands
}
pub fn focus_path(id: &str, scenario: Option<&stkcraft_scenario::Scenario>) -> Vec<(String, String)> {
    let mut path = Vec::new();
    let mut current = Some(id.to_string());
    for _ in 0..16 {
        let Some(id) = current else {
            break;
        };
        if let Some(node) = stkcraft_render::universe::node(&id) {
            let label = node
                .body
                .map(|body| body.name.to_string())
                .unwrap_or_else(|| if id == "milky-way" { "Milky Way".into() } else { "Solar System".into() });
            path.push((id, label));
            current = node.parent.map(str::to_string);
        } else {
            use stkcraft_scenario::ObjectRef;
            current = scenario.and_then(|s| s.object(&id)).and_then(|object| match object {
                ObjectRef::Satellite(s) => Some(stkcraft_scenario::body_slug(s.body).to_string()),
                ObjectRef::Facility(s) => Some(stkcraft_scenario::body_slug(s.body).to_string()),
                ObjectRef::Target(s) => Some(stkcraft_scenario::body_slug(s.body).to_string()),
                ObjectRef::Sensor(s) => Some(s.parent.clone()),
                ObjectRef::Constellation(_) | ObjectRef::Chain(_) => None,
            });
            path.push((id.clone(), id));
        }
    }
    path.reverse();
    stkcraft_trace::function_result("ui::menus::focus_path", || {
        // Object names in the path are project data. Only record sizes and the lookup context.
        serde_json::json!({"input":{"id_bytes":id.len(),"scenario":scenario.is_some()},"output":{"nodes":path.len()}})
    });
    path
}
#[cfg(test)]
mod tests {
    #[test]
    fn focus_breadcrumbs_follow_actual_ownership() {
        assert_eq!(super::focus_path("milky-way", None).len(), 1);
        assert_eq!(
            super::focus_path("titan", None).iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            vec!["milky-way", "solar-system", "sun", "saturn", "titan"]
        );
    }
    #[test]
    fn every_celestial_node_has_a_focus_command() {
        let commands = super::navigation_commands(crate::Language::En);
        for node in stkcraft_render::universe::nodes() {
            assert!(commands.iter().any(|(id, _, _)| id == &format!("view.focus.{}", node.id)));
        }
    }
}
