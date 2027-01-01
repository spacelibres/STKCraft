//! Only an explicit file picker may read local text. Decode through the same
//! command as MCP. A canceled, malformed or stale edit leaves every row intact.
use super::*;
use std::{io::Read, path::Path};
use stkcraft_scenario::timeline::TemporalFilter;

impl StkApp {
    pub(crate) fn import_interval_file(&mut self, row: usize, revision: &stkcraft_engine::SceneRevision, path: &Path) -> Result<String, String> {
        let result = (|| {
            let failure = || self.language.t("Cannot read .int file").to_owned();
            let Some(TemporalFilter::Intervals { endpoint, action, .. }) = self.access_temporal.get(row) else {
                return Err(failure());
            };
            if !path.is_file() {
                return Err(failure());
            }
            let mut text = String::new();
            std::fs::File::open(path).map_err(|_| failure())?.take(65537).read_to_string(&mut text).map_err(|_| failure())?;
            let mut engine = self.engine.lock().map_err(|_| failure())?;
            if engine.scene_revision().as_ref() != Some(revision) {
                return Err(self.language.t("Scenario changed. Reopen the editor.").to_owned());
            }
            let reply =
                engine.execute("access.intervals.import", &json!({"text":text,"endpoint":endpoint,"action":action})).map_err(|e| e.to_string())?;
            let filter = reply.get("constraint").and_then(TemporalFilter::parse).ok_or_else(failure)?;
            let ignored = reply.get("rowsWithData").and_then(serde_json::Value::as_u64).ok_or_else(failure)?;
            let count = reply.get("count").and_then(serde_json::Value::as_u64).ok_or_else(failure)?;
            *self.access_temporal.get_mut(row).ok_or_else(failure)? = filter;
            let note = if ignored == 0 { String::new() } else { format!(" · {} × {ignored}", self.language.t("Ignored data strings")) };
            Ok(format!(".int × {count} · TAI min{note}"))
        })();
        stkcraft_trace::function_result("ui::import_interval_file", || {
            json!({
                "input":{"row":row,"source":"STK .int","scale":"TAI"},"output":{"replaced":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stkcraft_scenario::timeline::{TemporalEndpoint, WindowAction};
    #[test]
    fn only_an_intact_current_list_replaces_the_selected_draft() {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &serde_json::Value::Null).unwrap();
        let revision = engine.scene_revision().unwrap();
        let shared = std::sync::Arc::new(std::sync::Mutex::new(engine));
        let mut app = StkApp::new(shared.clone());
        let filter = |a| TemporalFilter::Intervals { endpoint: TemporalEndpoint::To, action: WindowAction::Exclude, windows_minutes: vec![[a, 1.]] };
        app.access_temporal = vec![filter(0.)];
        let path = std::env::temp_dir().join(format!("stkcraft-int-{}.int", std::process::id()));
        let mut file = std::fs::File::create_new(&path).unwrap();
        use std::io::Write;
        file.write_all(b"stk.v.13.1\nBEGIN IntervalList\nBEGIN Intervals\n15 60 ignored\nEND Intervals\nEND IntervalList").unwrap();
        drop(file);
        assert!(app.import_interval_file(0, &revision, &path).unwrap().contains('\u{00d7}'));
        assert_eq!(app.access_temporal, vec![filter(0.25)]);
        shared.lock().unwrap().execute("scenario.new", &json!({"name":"Changed"})).unwrap();
        assert!(app.import_interval_file(0, &revision, &path).is_err());
        let current = shared.lock().unwrap().scene_revision().unwrap();
        std::fs::write(&path, b"bad").unwrap();
        assert!(app.import_interval_file(0, &current, &path).is_err());
        assert_eq!(app.access_temporal, vec![filter(0.25)]);
        std::fs::remove_file(path).unwrap();
    }
}
