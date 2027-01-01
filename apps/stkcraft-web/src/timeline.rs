//! Display checked results. Local projections reuse the common Rust interval APIs.
use serde::Deserialize;
use serde_json::{Value, json};
use stkcraft_compute_api::Snapshot;
use stkcraft_compute_api::timeline::durations::{DurationFilter, IntervalLimit};
use stkcraft_compute_api::timeline::groups::{GapRule, GroupedIntervals};
use stkcraft_compute_api::timeline::transitions::{Input, Lane, Source, Transitions};
use stkcraft_compute_api::timeline::transitions::{extrema::IntervalSummary, gap_extrema::GapSummary};
use stkcraft_scenario::timeline::{MAX_PINNED_INTERVALS, MAX_TRACKS, TrackFilters};
use stkcraft_time::{Epoch, EpochParts};
use stkcraft_trace::function_result;

mod difference;
mod evidence;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub start_minutes: f64,
    pub end_minutes: f64,
    #[serde(skip)]
    pub duration_ns: u128,
    /// Zero-based address in the complete lane. Never accepted from JSON.
    #[serde(skip)]
    pub index: usize,
    #[serde(skip)]
    ticks: (i128, i128),
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub from: String,
    pub to: String,
    pub windows: Vec<Span>,
    pub count: usize,
    #[serde(skip)]
    pub filters: TrackFilters,
    #[serde(skip)]
    pub events: Vec<stkcraft_compute_api::timeline::evidence::WindowEvidence>,
    #[serde(skip)]
    pub context_sha256: String,
    #[serde(skip)]
    pub total_ns: u128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Any,
    All,
    Coincidence { minimum: u64, members: usize },
    Gaps,
    Minus,
    Reverse,
    Xor,
}

/// Immutable positions in canonical source order and their display bindings.
pub struct Pair {
    pub left: usize,
    pub right: usize,
    pub tracks: [usize; 2],
    pub source_set: String,
    pub digest: String,
}

/// A projection of a validated backend series. Never infer these intervals
/// from the displayed subset or the pixel positions of source clips.
pub struct Derived {
    pub kind: Kind,
    pub windows: Vec<Span>,
    pub total_ns: u128,
}

struct Selection {
    windows: Vec<Span>,
    grouped: Option<GroupedIntervals>,
    total_ns: u128,
}

pub struct Timeline {
    selection: Option<Vec<Selection>>,
    pub epoch: Epoch,
    pub tracks: Vec<Track>,
    pub visible: Vec<bool>,
    pub colors: Vec<usize>,
    /// Original track indices first, then fixed result rows. Moving a
    /// source changes only order and cannot reassign a row to a result.
    pub selected: usize,
    pub derived: Vec<Derived>,
    pub pair: Option<Pair>,
    pub transitions: Transitions,
    /// Row positions reference immutable indices in the server's result.
    pub order: Vec<usize>,
    pub compact: bool,
    pub start: f64,
    pub stop: f64,
    pub left: f64,
    pub zoom: u8,
    pub cursor: f64,
    pub solo: Option<usize>,
}

/// Only offer concurrency for distinct counterparts with the same directed anchor.
pub fn common(view: &Value) -> Option<(u64, usize)> {
    let rows = view.get("tracks").and_then(Value::as_array);
    let result = (|| {
        let items = rows.filter(|v| (2..=8).contains(&v.len()))?;
        for (key, other) in [("fromId", "toId"), ("toId", "fromId")] {
            let id = items.first()?.get(key)?.as_u64()?;
            let mut seen = std::collections::BTreeSet::new();
            if id > 0 && items.iter().all(|v| v.get(key).and_then(Value::as_u64) == Some(id)) {
                for item in items {
                    seen.insert(item.get(other)?.as_u64().filter(|v| *v != 0 && *v != id)?);
                }
                if seen.len() > 1 {
                    return Some((id, seen.len()));
                }
            }
        }
        None
    })();
    function_result("web::common", || json!({"input":{"tracks":rows.map(Vec::len)},"output":{"anchor_and_count":result},"error":result.is_none()}));
    result
}

#[derive(Clone, Copy)]
pub(crate) struct Clock {
    pub start: f64,
    pub stop: f64,
    pub cursor: f64,
    pub left: f64,
    pub zoom: u8,
}

impl Clock {
    pub fn span(self) -> f64 {
        let width = (self.stop - self.start) * 2f64.powi(-i32::from(self.zoom));
        function_result(
            "web::timeline::Clock::span",
            || json!({"input":{"start_tai_min":self.start,"stop_tai_min":self.stop,"zoom":self.zoom},"output":{"span_tai_min":width}}),
        );
        width
    }
    pub fn seek(&mut self, at: f64, zoom: u8) {
        let ok = at.is_finite() && zoom <= 12;
        if ok {
            let change = self.zoom != zoom;
            self.cursor = at.clamp(self.start, self.stop);
            self.zoom = zoom;
            let span = self.span();
            if change || self.cursor < self.left || self.cursor > self.left + span {
                self.left = (self.cursor - span / 2.).clamp(self.start, (self.stop - span).max(self.start));
            }
        }
        function_result(
            "web::timeline::Clock::seek",
            || json!({"input":{"tai_min":at,"zoom":zoom},"output":{"cursor_tai_min":self.cursor,"left_tai_min":self.left},"error":!ok}),
        );
    }
}

impl Timeline {
    /// Use the selected lane's exact accepted offsets. A duration or ordinal
    /// projection applies to the whole lane, independently of table pagination.
    pub(crate) fn selected_intervals(&self) -> Option<String> {
        use stkcraft_formats::stk_int::{self, Encoding};
        use stkcraft_time::TimeSpan;
        let rows = self.windows(self.selected);
        let result = (|| {
            let rows = rows.filter(|w| !w.is_empty() && w.len() <= stk_int::MAX_ROWS)?;
            let mut intervals = Vec::with_capacity(rows.len());
            for row in rows {
                let instant = |ns| self.epoch.checked_add(TimeSpan::from_nanoseconds(ns)).ok();
                intervals.push([instant(row.ticks.0)?, instant(row.ticks.1)?]);
            }
            stk_int::write(&intervals, Encoding::Utcg, self.epoch).ok()
        })();
        function_result("web::Timeline::selected_intervals", || {
            json!({
                "input":{"lane":self.selected,"rows":rows.map(<[Span]>::len),"source":"TAI ns"},
                "output":{"utcg_bytes":result.as_ref().map(String::len)},"error":result.is_none()
            })
        });
        result
    }

    /// Validate the complete saved view, source identities and finite window
    /// bounds before any screen coordinates or statistics can be displayed.
    pub fn parse(data: &Value, view: &Value, scene: &Value, snapshot: &Snapshot, minimum: Option<u64>) -> Option<Self> {
        let result = (|| {
            let report = data.get("intervalReport")?;
            let start = report.get("startMinutes")?.as_f64()?;
            let stop = report.get("stopMinutes")?.as_f64()?;
            let specs = view.get("tracks")?.as_array()?;
            let rows = data.get("tracks")?.as_array()?;
            let sources = report.get("sources")?.as_array()?;
            let n = rows.len();
            if !snapshot.has_scenario
                || data.get("view")? != view
                || !(1..=MAX_TRACKS).contains(&n)
                || specs.len() != n
                || sources.len() != n
                || data.get("count")?.as_u64()? != n as u64
                || report.get("trackCount")?.as_u64()? != n as u64
                || report.get("timeScale")? != "TAI"
                || report.get("epochTai")? != scene.get("epochTai")?
                || scene.get("startMinutes")?.as_f64()? != start
                || scene.get("stopMinutes")?.as_f64()? != stop
                || !(stop - start).is_finite()
                || stop <= start
            {
                return None;
            }
            let step = report.get("stepSeconds")?.as_f64()?;
            let tolerance = report.get("toleranceSeconds")?.as_f64()?;
            let parts = EpochParts::deserialize(report.get("epochTai")?).ok()?;
            let epoch = Epoch::from_parts(parts).ok()?;
            if step <= 0. || tolerance <= 0. || (stop - start) / 4096. <= 0. {
                return None;
            }
            let mut remaining: Vec<_> = sources.iter().collect();
            let mut bindings = Vec::with_capacity(n);
            let mut tracks = Vec::with_capacity(n);
            let mut colors = Vec::with_capacity(n);
            let mut visible = Vec::with_capacity(n);
            let mut total = 0usize;
            for (row, spec) in rows.iter().zip(specs) {
                let ctx = row.get("stateContext")?;
                let from = u32::try_from(spec.get("fromId")?.as_u64()?).ok()?;
                let to = u32::try_from(spec.get("toId")?.as_u64()?).ok()?;
                let digest = ctx.pointer("/access/contextSha256")?.as_str()?;
                if from == 0
                    || to == 0
                    || from == to
                    || digest.len() != 64
                    || ctx.pointer("/sources/0/objectId")?.as_u64()? != u64::from(from)
                    || ctx.pointer("/sources/1/objectId")?.as_u64()? != u64::from(to)
                    || row.get("stepSeconds")?.as_f64()? != step
                    || row.get("toleranceSeconds")?.as_f64()? != tolerance
                    || ctx.get("loadedKernelSetSha256")?.as_str()? != snapshot.kernel_set_sha256
                    || ctx.get("eopSha256")? != &json!(snapshot.eop_sha256)
                    || ctx.get("timeScale")? != "TAI"
                    || row.get("startMinutes")?.as_f64()? != start
                    || row.get("stopMinutes")?.as_f64()? != stop
                {
                    return None;
                }
                if let Some(daily) = ctx.get("dailyEop").filter(|v| !v.is_null()) {
                    let identity = scene.pointer("/eop/sha256")?.as_str()?;
                    if daily.get("sha256")?.as_str()? != identity {
                        return None;
                    }
                }
                // Different masks can share both endpoints. Verify the exact
                // filter translation used by the saved view before matching sources.
                let filters = spec.get("filters")?;
                if !filters.is_object() {
                    return None;
                }
                let filters = TrackFilters::deserialize(filters).ok()?;
                if !filters.matches_access_context(ctx) {
                    return None;
                }
                let windows = row.get("windows")?.as_array()?;
                total = total.checked_add(windows.len()).filter(|v| *v <= MAX_PINNED_INTERVALS)?;
                if row.get("from")?.as_str()?.len() > 1024 || row.get("to")?.as_str()?.len() > 1024 {
                    return None;
                }
                let mut track = Track::deserialize(row).ok()?;
                if track.count != windows.len() {
                    return None;
                }
                let duration = evidence::check_track(row, &mut track, epoch, (start, stop), step, tolerance)?;
                let i = remaining.iter().position(|s| {
                    s.get("fromId") == spec.get("fromId")
                        && s.get("toId") == spec.get("toId")
                        && s.get("contextSha256").and_then(Value::as_str) == Some(digest)
                })?;
                // position() found this index in the same bounded list.
                let source = remaining.swap_remove(i);
                if source.get("totalNs")?.as_str()? != duration.to_string() {
                    return None;
                }
                track.filters = filters;
                track.total_ns = duration;
                bindings.push((from, to, digest, duration));
                visible.push(spec.get("visible")?.as_bool()?);
                colors.push(usize::try_from(spec.get("swatch")?.as_u64()?).ok().filter(|c| *c < 8 && !colors.contains(c))?);
                tracks.push(track);
            }
            // Capture each event binding before check_report sorts the source
            // keys. Visual order and the optional eye toggles have no votes.
            let inputs: Vec<_> = tracks
                .iter()
                .zip(&bindings)
                .map(|(track, &(from_id, to_id, _, _))| Input {
                    source: Source { from_id, to_id, context_sha256: track.context_sha256.clone() },
                    events: &track.events,
                })
                .collect();
            let derived = evidence::check_report(report, view, parts, (start, stop), &mut bindings, total, minimum)?;
            // Positional selectors must refer to the same canonical ordering
            // as the verified event sweep, including repeated endpoint pairs.
            // Legacy aggregates without a transition index have no positional
            // selectors. Their original order-insensitive contract still applies.
            if report.get("transitions").is_some()
                && sources.iter().zip(&bindings).any(|(s, (a, b, h, _))| {
                    s.get("fromId").and_then(Value::as_u64) != Some(u64::from(*a))
                        || s.get("toId").and_then(Value::as_u64) != Some(u64::from(*b))
                        || s.get("contextSha256").and_then(Value::as_str) != Some(*h)
                })
            {
                return None;
            }
            let query = if let Some(k) = minimum { Some((u32::try_from(common(view)?.0).ok()?, usize::try_from(k).ok()?)) } else { None };
            let transitions = Transitions::check(epoch, (start, stop), &inputs, query)?;
            for row in &derived {
                let lane = match row.kind {
                    Kind::Any => Lane::Any,
                    Kind::All => Lane::All,
                    Kind::Gaps => Lane::Gaps,
                    Kind::Minus | Kind::Reverse | Kind::Xor => return None,
                    Kind::Coincidence { .. } => Lane::Coincidence,
                };
                if !transitions.matches(lane, row.windows.iter().map(|w| (w.start_minutes, w.end_minutes))) {
                    return None;
                }
            }
            if report.get("transitions").is_some_and(|wire| *wire != transitions.as_json()) {
                return None;
            }
            let selected = usize::try_from(view.get("selected")?.as_u64()?).ok().filter(|v| *v < n)?;
            let zoom = u8::try_from(view.get("zoomPower")?.as_u64()?).ok().filter(|v| *v <= 12)?;
            let fraction = view.get("left")?.as_f64()?;
            if !(0.0..=1. - 2f64.powi(-i32::from(zoom))).contains(&fraction) {
                return None;
            }
            let left = start + (stop - start) * fraction;
            Some(Self {
                epoch,
                tracks,
                visible,
                colors,
                derived,
                transitions,
                selected,
                order: (0..n).collect(),
                compact: view.get("compact")?.as_bool()?,
                start,
                stop,
                left,
                zoom,
                cursor: left,
                solo: None,
                selection: None,
                pair: None,
            })
        })();
        function_result(
            "web::Timeline::parse",
            || json!({"input":{"time_scale":"TAI","has_scenario":snapshot.has_scenario,"revision":snapshot.scenario_revision,"eop_sha256":snapshot.eop_sha256,"minimum":minimum},"output":result.as_ref().map(|v|json!({"tracks":v.tracks.len(),"result_rows":v.derived.len(),"filtered":v.selection.is_some(),"start_tai_min":v.start,"stop_tai_min":v.stop})),"error":result.is_none()}),
        );
        result
    }

    /// Filter the completed lanes independently. Hiding or moving a track
    /// never changes the sweep, its source addresses or the coverage votes.
    pub fn project_duration(&mut self, filter: Option<DurationFilter>, limit: Option<IntervalLimit>, gap: Option<GapRule>) -> bool {
        let lanes = self.tracks.iter().map(|t| &t.windows).chain(self.derived.iter().map(|d| &d.windows));
        let candidate = match (filter, limit, gap) {
            (None, None, None) => Some(None),
            _ => lanes
                .map(|rows| {
                    let ticks = rows.iter().map(|w| w.ticks);
                    let grouped = match gap {
                        Some(rule) => Some(rule.group(ticks.clone(), filter, limit)?),
                        None => None,
                    };
                    // A group envelope can contain inactive time. Only
                    // original members may supply clips or navigation targets.
                    let (numbers, total_ns) = if let Some(set) = &grouped {
                        (set.groups.iter().flat_map(|g| g.numbers.iter().copied()).collect(), set.selected_ns)
                    } else if let Some(limit) = limit {
                        let hits = limit.select(ticks, filter)?;
                        (hits.numbers, hits.total_ns)
                    } else {
                        let hits = filter?.select(ticks)?;
                        (hits.numbers, hits.total_ns)
                    };
                    let windows = numbers.iter().map(|n| rows.get(n.checked_sub(1)?).cloned()).collect::<Option<Vec<_>>>()?;
                    Some(Selection { windows, total_ns, grouped })
                })
                .collect::<Option<Vec<_>>>()
                .map(Some),
        };
        let ok = candidate.is_some();
        if let Some(projection) = candidate {
            self.selection = projection;
        }
        function_result("web::Timeline::project_duration", || {
            json!({
                "input":{"time_scale":"TAI","seconds":filter.map(DurationFilter::seconds_text),"ordinal":limit.is_some(),"gap_ns":gap.map(|r|format!("{r:?}")),"lanes":self.tracks.len()+self.derived.len()},
                "output":{"groups":self.selection.as_ref().map(|s|s.iter().filter_map(|r|r.grouped.as_ref().map(|g|g.groups.len())).collect::<Vec<_>>()),"counts":self.selection.as_ref().map(|s|s.iter().map(|r|r.windows.len()).collect::<Vec<_>>())},"error":!ok
            })
        });
        ok
    }

    pub fn groups(&self, index: usize) -> Option<&GroupedIntervals> {
        let result = self.selection.as_ref().and_then(|s| s.get(index)).and_then(|s| s.grouped.as_ref());
        function_result("web::Timeline::groups", || {
            json!({"input":{"row":index,"time_scale":"TAI"},
                "output":{"count":result.map(|s|s.groups.len()),"bridged_ns":result.map(|s|s.bridged_ns.to_string())},
                "error":index>=self.tracks.len()+self.derived.len()})
        });
        result
    }

    /// The group number is local to the current projection. Check membership
    /// against the original row address before moving either selection or time.
    pub fn select_group(&mut self, index: usize, id: usize, member: usize) -> bool {
        let at = (|| {
            let group = self.groups(index)?.groups.get(id)?;
            group.numbers.binary_search(&member.checked_add(1)?).ok()?;
            let n = group.numbers.first()?.checked_sub(1)?;
            let rows = self.windows(index)?;
            let w = rows.get(rows.binary_search_by_key(&n, |w| w.index).ok()?)?;
            Some(w.start_minutes.midpoint(w.end_minutes))
        })();
        if let Some(t) = at {
            self.selected = index;
            self.seek(t, self.zoom);
        }
        function_result("web::Timeline::select_group", || {
            json!({"input":{"row":index,"group_index":id,"member_index":member,"time_scale":"TAI"},
                "output":{"selected":self.selected,"tai_minutes":self.cursor},"error":at.is_none()})
        });
        at.is_some()
    }

    /// Original order, including hidden rows. Never derive offsets from pixels.
    pub fn interval_summary(&self, index: usize) -> Option<IntervalSummary> {
        let result = (|| {
            let (rows, total) = if let Some(t) = self.tracks.get(index) {
                (&t.windows, t.total_ns)
            } else {
                let d = self.derived.get(index.checked_sub(self.tracks.len())?)?;
                (&d.windows, d.total_ns)
            };
            IntervalSummary::from_intervals(rows.iter().map(|w| w.ticks)).filter(|s| s.total_ns == total)
        })();
        function_result("web::Timeline::interval_summary", || {
            json!({
                "input":{"row":index,"filtered":self.selection.is_some(),"time_scale":"TAI","unit":"ns"},
                "output":result.map(|s|json!({"count":s.count,"total_ns":s.total_ns.to_string()})),"error":result.is_none()
            })
        });
        result
    }

    /// Always include original neighbours, even when display filters hide a row.
    pub fn gap_summary(&self, index: usize) -> Option<GapSummary> {
        let result = (|| {
            let rows =
                if let Some(t) = self.tracks.get(index) { &t.windows } else { &self.derived.get(index.checked_sub(self.tracks.len())?)?.windows };
            GapSummary::from_intervals(rows.iter().map(|w| w.ticks))
        })();
        function_result("web::Timeline::gap_summary", || {
            json!({
                "input":{"row":index,"filtered":self.selection.is_some(),"time_scale":"TAI","unit":"ns"},
                "output":result.map(|s|json!({"count":s.count,"total_ns":s.total_ns.to_string()})),"error":result.is_none()
            })
        });
        result
    }

    /// Visible windows, original count and visible time in TAI nanoseconds.
    pub fn series(&self, index: usize) -> Option<(&[Span], usize, u128)> {
        let result = (|| {
            let (rows, total) = if let Some(t) = self.tracks.get(index) {
                (&t.windows, t.total_ns)
            } else {
                let d = self.derived.get(index.checked_sub(self.tracks.len())?)?;
                (&d.windows, d.total_ns)
            };
            if let Some(selection) = &self.selection {
                let lane = selection.get(index)?;
                Some((lane.windows.as_slice(), rows.len(), lane.total_ns))
            } else {
                Some((rows.as_slice(), rows.len(), total))
            }
        })();
        function_result("web::Timeline::series", || {
            json!({
                "input":{"row":index,"filtered":self.selection.is_some(),"time_scale":"TAI"},
                "output":result.map(|(v,n,t)|json!({"count":v.len(),"original":n,"total_ns":t.to_string()})),"error":result.is_none()
            })
        });
        result
    }

    pub fn windows(&self, index: usize) -> Option<&[Span]> {
        let rows = self.series(index).map(|s| s.0);
        function_result(
            "web::Timeline::windows",
            || json!({"input":{"row":index,"tracks":self.tracks.len()},"output":{"count":rows.map(<[Span]>::len)},"error":rows.is_none()}),
        );
        rows
    }

    /// Resolve a clip before changing either the active row or the playhead.
    pub fn select(&mut self, index: usize, clip: Option<usize>) -> bool {
        let selection = self.windows(index).and_then(|rows| match clip {
            None => Some(None),
            Some(n) => rows.binary_search_by_key(&n, |w| w.index).ok().and_then(|i| rows.get(i)).map(|w| Some(w.start_minutes)),
        });
        if let Some(at) = selection {
            self.selected = index;
            if let Some(t) = at {
                self.seek(t, self.zoom);
            }
        }
        function_result("web::Timeline::select", || {
            json!({"input":{"row":index,"clip":clip},
            "output":{"selected":self.selected,"tai_minutes":self.cursor},"error":selection.is_none()})
        });
        selection.is_some()
    }

    /// Keep paging anchored to the selected row. In a gap, show the
    /// upcoming window's page without highlighting an unrelated window.
    pub fn cursor_row(&self) -> Option<(usize, Option<usize>)> {
        let result = self.windows(self.selected).map(|rows| {
            // An opening belongs to the next positive span. Keep the exact
            // source endpoints inspectable, as on desktop.
            let combined = self.selected >= self.tracks.len();
            let n = rows.partition_point(|w| w.end_minutes < self.cursor || (combined && w.end_minutes == self.cursor));
            let active = rows.get(n).filter(|w| w.start_minutes <= self.cursor).map(|w| w.index);
            (n.min(rows.len().saturating_sub(1)) / 6, active)
        });
        function_result(
            "web::Timeline::cursor_row",
            || json!({"input":{"row":self.selected,"tai_minutes":self.cursor,"combined":self.selected>=self.tracks.len()},"output":{"page_and_active":result},"error":result.is_none()}),
        );
        result
    }

    /// The source edge displayed inside one merged interval may change
    /// while both the table page and the active window stay the same.
    pub fn interior(&self, active: Option<usize>) -> Option<usize> {
        let result = (|| {
            let lane = self.derived.get(self.selected.checked_sub(self.tracks.len())?)?;
            let w = lane.windows.get(active?)?;
            self.transitions.focus(w.start_minutes, w.end_minutes, self.cursor)?.interior.map(|(_, i, _)| i)
        })();
        function_result("web::Timeline::interior", || {
            json!({
                "input":{"row":self.selected,"window":active,"cursor_tai_min":self.cursor},"output":{"change":result}
            })
        });
        result
    }

    pub fn move_selected(&mut self, up: bool) -> bool {
        let before = self.order.iter().position(|i| *i == self.selected);
        let dest = before.and_then(|i| if up { i.checked_sub(1) } else { i.checked_add(1) }).filter(|i| *i < self.order.len());
        if let (Some(a), Some(b)) = (before, dest) {
            self.order.swap(a, b);
        }
        function_result(
            "web::Timeline::move_selected",
            || json!({"input":{"index":self.selected,"position":before,"up":up},"output":{"position":dest},"error":dest.is_none()}),
        );
        dest.is_some()
    }

    pub fn clock(&self) -> Clock {
        let clock = Clock { start: self.start, stop: self.stop, cursor: self.cursor, left: self.left, zoom: self.zoom };
        function_result(
            "web::Timeline::clock",
            || json!({"input":{"cursor_tai_min":self.cursor},"output":{"zoom":clock.zoom,"left_tai_min":clock.left}}),
        );
        clock
    }
    pub fn span(&self) -> f64 {
        let width = self.clock().span();
        function_result("web::Timeline::span", || json!({"input":{"zoom":self.zoom},"output":{"width_tai_min":width}}));
        width
    }
    pub fn seek(&mut self, minutes: f64, zoom: u8) {
        let mut m = self.clock();
        m.seek(minutes, zoom);
        self.left = m.left;
        self.cursor = m.cursor;
        self.zoom = m.zoom;
        function_result(
            "web::Timeline::seek",
            || json!({"input":{"tai_minutes":minutes,"zoom":zoom},"output":{"tai_minutes":self.cursor,"left_tai_min":self.left},"error":!minutes.is_finite()||zoom>12}),
        );
    }
    pub fn jump(&mut self, next: bool) {
        let mut choice: Option<(usize, f64)> = None;
        let derived = self.selected >= self.tracks.len();
        // Result rows navigate within their own series. Source navigation
        // still follows the visible inputs, even with a solo selection.
        let mut consider = |i: usize, windows: &[Span]| {
            let at = if next {
                Some(windows.partition_point(|w| w.start_minutes <= self.cursor))
            } else {
                windows.partition_point(|w| w.start_minutes < self.cursor).checked_sub(1)
            };
            if let Some(w) = at.and_then(|n| windows.get(n)) {
                let t = w.start_minutes;
                if choice.is_none_or(|(_, v)| if next { t < v } else { t > v }) {
                    choice = Some((i, t));
                }
            }
        };
        if derived {
            if let Some(rows) = self.windows(self.selected) {
                consider(self.selected, rows);
            }
        } else {
            for i in 0..self.tracks.len() {
                if self.shown(i)
                    && let Some(rows) = self.windows(i)
                {
                    consider(i, rows);
                }
            }
        }
        if let Some((i, t)) = choice {
            self.selected = i;
            self.seek(t, self.zoom);
        }
        function_result(
            "web::Timeline::jump",
            || json!({"input":{"next":next,"derived":derived,"filtered":self.selection.is_some()},"output":{"selected":self.selected,"tai_minutes":self.cursor},"error":choice.is_none()}),
        );
    }

    pub fn shown(&self, i: usize) -> bool {
        let value = self.solo.map_or_else(|| self.visible.get(i).copied().unwrap_or(false), |s| s == i);
        function_result("web::Timeline::shown", || json!({"input":{"row":i},"output":{"visible":value}}));
        value
    }
}
