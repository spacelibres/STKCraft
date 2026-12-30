//! Link selection is independent of the open panels, visible clip area and
//! current editor selection. The renderer supplies the actual mission anchors.
use super::*;
use stkcraft_engine::intervals::ChainMode;
use stkcraft_time::TimeSpan;

impl TimelineState {
    pub(crate) fn has_chain(&self) -> bool {
        let active = self.layers.chain.is_some();
        stkcraft_trace::function_result("ui::timeline::has_chain", || json!({"input":{"tracks":self.layers.rows.len()},"output":{"chain":active}}));
        active
    }
}

struct Link<'a> {
    ids: (u32, u32),
    names: (&'a str, &'a str),
    color: [u8; 3],
}

impl StkApp {
    fn chain_links<'a>(&self, engine: &'a Engine) -> Vec<Link<'a>> {
        let layers = &self.timeline.layers;
        let selected = layers.chain.as_ref().and_then(|s| s.mode);
        let mut expired = None;
        let result = (|| {
            let summary = layers.chain.as_ref()?;
            let mode = selected?;
            let scene = engine.scenario.as_ref()?;
            if self.timeline.expired || layers.revision.as_ref()? != &engine.scene_revision()? || self.hidden.contains(&summary.name) {
                return None;
            }
            let t = TimeSpan::from_seconds_f64(engine.minutes * 60.).ok()?.as_nanoseconds();
            let frame = summary.playback.frame_at_ns(t, mode)?;
            expired = frame.expired;
            let palette = Tokens::get();
            let color = match mode {
                ChainMode::All => palette.interval,
                ChainMode::Continuous | ChainMode::Sampled => {
                    frame.strands.first().and_then(|&i| palette.tracks.get(i)).copied().unwrap_or(palette.interval_active)
                }
            }
            .to_array();
            let mut visible = Vec::new();
            for (a, b) in frame.links {
                let (from, to) = (scene.object_by_id(a)?.name(), scene.object_by_id(b)?.name());
                let i = layers.rows.iter().position(|row| row.run.overlay.from == from && row.run.overlay.to == to)?;
                if layers.source_visible(Some(i)) && !self.hidden.contains(from) && !self.hidden.contains(to) {
                    visible.push(Link { ids: (a, b), names: (from, to), color: [color[0], color[1], color[2]] });
                }
            }
            Some(visible)
        })();
        stkcraft_trace::function_result("ui::StkApp::chain_links", || {
            json!({
                "input":{"minutes":engine.minutes,"time_scale":"TAI","mode":selected.map(|m|format!("{m:?}")),"tracks":layers.rows.len()},
                "output":{"visible":result.as_ref().map(Vec::len),"expired":expired},"error":selected.is_some() && result.is_none()
            })
        });
        result.unwrap_or_default()
    }

    pub(crate) fn chain_highlights(&self, engine: &Engine, name: &str) -> Vec<((u32, u32), Color32)> {
        let matching = self.timeline.layers.chain.as_ref().is_some_and(|summary| summary.name == name);
        let mut colors = Vec::new();
        if matching {
            for line in self.chain_links(engine) {
                let [r, g, b] = line.color;
                colors.push((line.ids, Color32::from_rgb(r, g, b)));
            }
        }
        stkcraft_trace::function_result("ui::StkApp::chain_highlights", || {
            json!({
                "input":{"minutes":engine.minutes,"time_scale":"TAI","matching_chain":matching},"output":{"highlighted":colors.len()}
            })
        });
        colors
    }

    pub(crate) fn apply_chain_3d(&self, engine: &Engine, world: &mut WorldSnapshot) -> usize {
        let links = self.chain_links(engine);
        let mut drawn = 0;
        for link in &links {
            let (a, b) = link.names;
            // The current world has already applied host, hidden-parent and
            // state-source filters. Never synthesize a missing endpoint.
            if world.objects.iter().any(|o| o.id == a) && world.objects.iter().any(|o| o.id == b) && world.add_access(a, b, link.color).is_ok() {
                drawn += 1;
            }
        }
        stkcraft_trace::function_result("ui::StkApp::apply_chain_3d", || {
            json!({
                "input":{"links":links.len(),"minutes":engine.minutes,"time_scale":"TAI","frame":"ICRF","unit":"km"},
                "output":{"drawn":drawn,"omitted":links.len()-drawn}
            })
        });
        drawn
    }

    pub(crate) fn apply_chain_map(&self, engine: &Engine, scene: &mut stkcraft_render::Scene, width: u32, height: u32) -> usize {
        let links = self.chain_links(engine);
        let mut drawn = 0;
        for link in &links {
            if scene.add_map_link(link.ids, link.color, width, height) {
                drawn += 1;
            }
        }
        stkcraft_trace::function_result("ui::StkApp::apply_chain_map", || {
            json!({
                "input":{"links":links.len(),"minutes":engine.minutes,"time_scale":"TAI","frame":"ECEF","size_px":[width,height]},
                "output":{"drawn":drawn,"omitted":links.len()-drawn}
            })
        });
        drawn
    }
}
