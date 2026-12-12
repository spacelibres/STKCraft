//! UI-local navigation commands generated from the same celestial hierarchy as the scene.
pub fn navigation_commands() -> Vec<(String, String, String)> {
    let trace = stkcraft_trace::begin("ui::menus::navigation_commands", || serde_json::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let result = (|| {
        let mut commands = vec![
            ("view.galaxy".into(), "Milky Way".into(), "View".into()),
            ("view.solar_system".into(), "Solar System".into(), "View".into()),
            ("view.solar_inner".into(), "Inner Solar System".into(), "View".into()),
            ("ui.window.tree".into(), "Scenario tree".into(), "View".into()),
            ("ui.window.tools".into(), "Properties".into(), "View".into()),
            ("ui.window.time".into(), "Time".into(), "View".into()),
        ];
        for node in stkcraft_render::universe::nodes() {
            let label = node.body.map(|body| body.name.to_string()).unwrap_or_else(|| node.id.to_string());
            commands.push((format!("view.focus.{}", node.id), label, "View/Focus".into()));
        }
        commands
    })();
    stkcraft_trace::finish(trace, || serde_json::json!({"commands":result.len()}));
    result
}
pub fn focus_path(id: &str, scenario: Option<&stkcraft_scenario::Scenario>) -> Vec<(String, String)> {
    let trace = stkcraft_trace::begin("ui::menus::focus_path", || serde_json::json!({"id_redacted":true,"scenario_present":scenario.is_some()}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let result = (|| {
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
                current = scenario.and_then(|s| s.object(&id)).map(|object| match object {
                    ObjectRef::Satellite(s) => stkcraft_scenario::body_slug(s.body).to_string(),
                    ObjectRef::Facility(s) => stkcraft_scenario::body_slug(s.body).to_string(),
                    ObjectRef::Target(s) => stkcraft_scenario::body_slug(s.body).to_string(),
                    ObjectRef::Sensor(s) => s.parent.clone(),
                });
                path.push((id.clone(), id));
            }
        }
        path.reverse();
        path
    })();
    stkcraft_trace::finish(trace, || serde_json::json!({"depth":result.len(),"content_redacted":true}));
    result
}
#[cfg(test)]
mod tests {
    #[test]
    fn focus_breadcrumbs_follow_actual_ownership() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::menus::focus_breadcrumbs_follow_actual_ownership", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            assert_eq!(super::focus_path("milky-way", None).len(), 1);
            assert_eq!(
                super::focus_path("titan", None).iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
                vec!["milky-way", "solar-system", "sun", "saturn", "titan"]
            );
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn every_celestial_node_has_a_focus_command() {
        let __trace = stkcraft_trace::begin("crates::ui-egui::src::menus::every_celestial_node_has_a_focus_command", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let commands = super::navigation_commands();
            for node in stkcraft_render::universe::nodes() {
                assert!(commands.iter().any(|(id, _, _)| id == &format!("view.focus.{}", node.id)));
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
