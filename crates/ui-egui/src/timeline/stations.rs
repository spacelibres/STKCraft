//! A bounded sequence of ordinary panel jobs. Only one job owns a
//! worker at a time. Cancelling a job never submits the rest.
use super::*;
use std::collections::VecDeque;

pub(crate) struct Stations {
    pub revision: SceneRevision,
    names: VecDeque<String>,
    target: String,
    open_intervals: Option<&'static str>,
}

impl StkApp {
    pub(super) fn station_target<'a>(&self, scene: &'a Scenario) -> Option<&'a str> {
        let target = match &self.access_to {
            Some(to) => scene.satellites.iter().find(|s| s.name == *to),
            None => scene.satellites.iter().find(|s| Some(&s.name) == self.selected.as_ref()).or_else(|| scene.satellites.first()),
        };
        stkcraft_trace::function_result("ui::station_target", || {
            json!({
                "input":{"editor":self.access_to.is_some(),"tree":self.selected.is_some(),"satellites":scene.satellites.len()},
                "output":{"available":target.is_some()},"error":target.is_none().then_some("select_satellite")
            })
        });
        target.map(|s| s.name.as_str())
    }

    pub(crate) fn station_tracks(&mut self) -> bool {
        let busy = self.panel_analysis.is_some() || self.startup_analysis.is_some();
        let setup = (|| {
            let missing = "Select a satellite and add stations";
            let limit = "Track limit reached";
            let engine = self.engine.lock().map_err(|_| missing)?;
            let scene = engine.scenario.as_ref().ok_or(missing)?;
            let revision = engine.scene_revision().ok_or(missing)?;
            if scene.facilities.is_empty() {
                return Err(missing);
            }
            let target = self.station_target(scene).ok_or(missing)?.to_owned();
            if scene.facilities.len() > layers::MAX_TRACKS {
                return Err(limit);
            }
            let filters = self.access_constraints();
            let rows = &self.timeline.layers.rows;
            let names: VecDeque<_> = scene
                .facilities
                .iter()
                .filter(|f| {
                    !rows.iter().any(|row| {
                        let r = &row.run;
                        r.revision == revision && r.overlay.from == f.name && r.overlay.to == target && r.constraints == filters
                    })
                })
                .map(|f| f.name.clone())
                .collect();
            if names.len() + rows.iter().filter(|row| row.run.revision == revision).count() > layers::MAX_TRACKS {
                return Err(limit);
            }
            Ok(Stations { revision, names, target, open_intervals: None })
        })();
        stkcraft_trace::function_result("ui::station_tracks", || {
            json!({
                "input":{"busy":busy,"pinned":self.timeline.layers.rows.len(),"frame":"ECEF","time_scale":"TAI"},
                "output":{"interval_command":self.timeline.startup_intervals,"pending":setup.as_ref().ok().map(|s|s.names.len()),"accepted":!busy && setup.is_ok()},
                "error":setup.as_ref().err()
            })
        });
        if busy {
            return false;
        }
        self.windows.timeline = true;
        // Without a saved view the startup preset builds ordinary station
        // tracks. Tie its selection to this batch so a cancelled run cannot
        // apply it to a later manually opened view.
        let open_intervals = self.timeline.startup_intervals.take();
        match setup {
            Ok(mut batch) => {
                batch.open_intervals = open_intervals;
                self.timeline.notice = None;
                self.timeline.batch = Some(batch);
                self.next_station();
                true
            }
            Err(key) => {
                self.timeline.notice = Some(key);
                false
            }
        }
    }

    pub(crate) fn next_station(&mut self) {
        let pair = self.timeline.batch.as_mut().and_then(|batch| Some((batch.names.pop_front()?, batch.target.clone())));
        let complete = pair.is_none();
        if let Some((from, to)) = pair {
            self.access_from = Some(from.clone());
            self.access_to = Some(to.clone());
            self.compute_access(&from, &to);
        }
        let running = self.panel_analysis.is_some();
        let selection = if !running { self.timeline.batch.take().filter(|_| complete).and_then(|b| b.open_intervals) } else { None };
        if let Some(id) = selection {
            self.run_command(id);
        }
        stkcraft_trace::function_result("ui::next_station", || {
            json!({
                "input":{"complete":complete,"time_scale":"TAI","frame":"ECEF"},
                "output":{"interval_command":selection,"started":running,"remaining":self.timeline.batch.as_ref().map(|s|s.names.len())},
                "error":(!complete && !running).then_some("submission_failed")
            })
        });
    }
}
