//! A document-scoped object selection. Names are presentation data, never
//! permission to attach an old selection to a newly created object.
use super::*;
use stkcraft_scenario::{ObjectScope, ScenarioIdentity};
use stkcraft_trace::function_result;

pub(super) struct Binding {
    scope: ObjectScope,
    instance: ScenarioIdentity,
    id: u32,
    label: String,
}

impl StkApp {
    /// Recheck a cached label at read boundaries that already hold the session lock.
    pub(crate) fn selection_name<'a>(&'a self, scene: &'a Scenario) -> Option<&'a str> {
        let cached = self.selected.as_deref();
        let result = match &self.binding {
            Some(b) if Some(b.label.as_str()) == cached => {
                if scene.object_scope() != b.scope {
                    None
                } else if scene.identity() == b.instance && scene.object(&b.label).is_some_and(|o| o.id() == b.id) {
                    cached
                } else {
                    scene.object_by_id(b.id).map(ObjectRef::name)
                }
            }
            _ => cached,
        };
        function_result("ui::selection_name", || {
            json!({"input":{"bound":self.binding.is_some(),"object_id":self.binding.as_ref().map(|b|b.id)},
            "output":{"selected":result.is_some()},"error":cached.is_some()&&result.is_none()})
        });
        result
    }

    pub(crate) fn remember_object(&mut self, scene: &Scenario, object: ObjectRef<'_>) {
        let id = object.id();
        let scope = scene.object_scope();
        let instance = scene.identity();
        let changed = self.binding.as_ref().is_none_or(|b| b.id != id || b.scope != scope || b.instance != instance || b.label != object.name());
        if changed {
            self.edit_for = None;
            self.frame_selected = false;
        }
        self.selected = Some(object.name().to_owned());
        self.binding = Some(Binding { scope, instance, id, label: object.name().to_owned() });
        function_result("ui::remember_object", || json!({"input":{"object_id":id},"output":{"changed":changed,"bound":true}}));
    }

    /// Called under a scene lock before properties or commands consume an old selection.
    pub(crate) fn refresh_selection(&mut self, scene: Option<&Scenario>) {
        let old = self.binding.as_ref().map(|b| b.id);
        let selected = scene.and_then(|s| self.selection_name(s).and_then(|name| s.object(name)).map(|o| (s, o)));
        if let Some((s, o)) = selected {
            if self.binding.as_ref().is_none_or(|b| b.id != o.id() || b.instance != s.identity() || b.label != o.name()) {
                self.remember_object(s, o);
            }
        } else {
            self.selected = None;
            self.binding = None;
            self.edit_for = None;
            self.frame_selected = false;
        }
        function_result("ui::refresh_selection", || {
            json!({"input":{"old_id":old,"scenario":scene.is_some()},
            "output":{"object_id":self.binding.as_ref().map(|b|b.id)},"error":old.is_some()&&self.binding.is_none()})
        });
    }

    /// A replay or a station batch publishes a selection on completion.
    /// The user's more recent pick takes precedence, even for an already queued result.
    pub(crate) fn interrupt_track_update(&mut self, name: &str) {
        let batch = self.timeline.batch.is_some();
        let mut cancelled = false;
        if let Some(pending) = self.panel_analysis.as_mut().filter(|p| p.stopping.is_none()) {
            let superseded = match &pending.intent {
                AnalysisIntent::Timeline { .. } => true,
                AnalysisIntent::Access { from, to, .. } => batch || (self.windows.timeline && from != name && to != name),
                AnalysisIntent::Report { .. } => false, // The linked draft checks its event buffer at publication.
            };
            if superseded {
                pending.job.cancel();
                pending.stopping = Some(crate::analysis::StopReason::InputsChanged);
                self.timeline.batch = None;
                cancelled = true;
            }
        }
        function_result("ui::interrupt_track_update", || {
            json!({"input":{"batch":batch,"pending":self.panel_analysis.is_some()},
            "output":{"cancelled":cancelled}})
        });
    }

    /// Called by tree, legend and both canvases. The object must still be
    /// in the very same scene that produced the hit target.
    pub(crate) fn choose_object(&mut self, e: &Engine, id: u32, expected: &ScenarioIdentity) -> bool {
        let selected = (|| {
            let s = e.scenario.as_ref().filter(|s| s.identity() == *expected)?;
            let object = s.object_by_id(id)?;
            self.remember_object(s, object);
            self.interrupt_track_update(object.name());
            if self.windows.timeline || self.access_run.is_some() {
                let mut timeline = std::mem::take(&mut self.timeline);
                let revision = e.scene_revision();
                timeline.follow_object(object.name(), self.current_access(e), revision.as_ref());
                self.timeline = timeline;
            }
            Some(())
        })()
        .is_some();
        function_result(
            "ui::choose_object",
            || json!({"input":{"object_id":id,"timeline":self.windows.timeline},"output":{"selected":selected},"error":!selected}),
        );
        selected
    }
}
