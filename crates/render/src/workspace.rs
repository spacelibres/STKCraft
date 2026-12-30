//! Shared, toolkit-independent workspace in logical pixels. The scene
//! always owns the full surface. Windows are overlays, never insets.
use crate::universe::CameraInput;

/// Order, command IDs, translation keys and actions for both scene toolbars.
/// Commands affect the view only. They grant no project capability.
pub const CAMERA_TOOLS: [(&str, &str, CameraInput); 3] = [
    ("ui.camera.closer", "Zoom +", CameraInput::Closer),
    ("ui.camera.further", "Zoom -", CameraInput::Further),
    ("ui.camera.home", "Reset camera", CameraInput::Home),
];

use stkcraft_trace::{function_result, json};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Panel {
    Tree,
    Timeline,
    Inspector,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Default, Clone, Copy)]
pub struct Layout {
    pub tree: bool,
    pub inspector: bool,
    pub timeline: bool,
    pub maximized: bool,
    pub expanded: bool,
    pub front: Option<Panel>,
    tree_origin: Option<(i32, i32)>,
    time_origin: Option<(i32, i32)>,
    tools_origin: Option<(i32, i32)>,
}

impl Layout {
    /// The same commands back the native menu, shortcuts and WASM buttons.
    /// Focusing the scene temporarily hides panels without closing them.
    pub fn command(&mut self, id: &str) -> bool {
        let target = match id {
            "ui.window.tree" => Some((Panel::Tree, &mut self.tree)),
            "ui.window.time" => Some((Panel::Timeline, &mut self.timeline)),
            "ui.window.tools" => Some((Panel::Inspector, &mut self.inspector)),
            "ui.window.height" => Some((Panel::Timeline, &mut self.expanded)),
            _ => None,
        };
        let handled = if let Some((panel, flag)) = target {
            *flag = !*flag;
            self.maximized = false;
            self.front = Some(panel);
            true
        } else if id == "ui.window.focus" {
            self.maximized = !self.maximized;
            true
        } else {
            false
        };
        function_result("render::workspace::Layout::command", || {
            json!({
                "input":{"command":handled.then_some(id),"bytes":id.len()},
                "output":{"tree":self.tree,"timeline":self.timeline,"inspector":self.inspector,"expanded":self.expanded,"maximized":self.maximized},
                "error":!handled
            })
        });
        handled
    }

    /// Reset one window with None. Clamp the requested origin against the
    /// current surface on each frame so restored windows stay reachable.
    pub fn place(&mut self, panel: Panel, origin: Option<(i32, i32)>) {
        match panel {
            Panel::Tree => self.tree_origin = origin,
            Panel::Timeline => self.time_origin = origin,
            Panel::Inspector => self.tools_origin = origin,
        }
        self.front = Some(panel);
        function_result("render::workspace::Layout::place", || {
            json!({
                "input":{"panel":format!("{panel:?}"),"origin_px":origin},"output":{"reset":origin.is_none()},"error":false
            })
        });
    }

    /// `top` keeps the window controls reachable. It never reduces the scene.
    pub fn bounds(&self, panel: Panel, width: i32, height: i32, top: i32) -> Option<Bounds> {
        let result = (|| {
            if !(1..=65536).contains(&width) || !(1..=65536).contains(&height) || !(0..height).contains(&top) {
                return None;
            }
            let pad = if width < 660 { 6 } else { 12 };
            let available = (width - 2 * pad).max(1);
            let room = (height - top - pad).max(1);
            // Default floating windows share the vertical space. Preserve explicit
            // user placement, and leave small viewports free to stack panels.
            let separate = self.timeline && self.inspector && self.time_origin.is_none() && self.tools_origin.is_none() && room >= 500;
            let preferred = if self.expanded {
                (height * 59 / 100).clamp(350, 720)
            } else {
                (height * 29 / 100).clamp(if width <= 820 { 285 } else { 238 }, 360)
            };
            let inspector_height = if room >= 670 { 312 } else { 260 };
            let ruler = if separate { preferred.min(room - pad - inspector_height).max(210) } else { preferred.min(room) };
            let above = if separate { room - pad - ruler } else { room };
            let (w, h, origin) = match panel {
                Panel::Tree => (228.min(available), 340.min(if self.tree_origin.is_none() { above } else { room }), self.tree_origin),
                Panel::Inspector => ((width / 3).clamp(380, 570).min(available), 594.min(above), self.tools_origin),
                Panel::Timeline => ((width * 9 / 10).clamp(960, 1600).min(available), ruler, self.time_origin),
            };
            let right = (width - pad - w).max(0);
            let bottom = (height - pad - h).max(top);
            let (x, y) = origin.unwrap_or(match panel {
                Panel::Tree => (pad, top),
                Panel::Inspector => (right, top),
                Panel::Timeline => ((width - w) / 2, bottom),
            });
            Some(Bounds { x: x.clamp(pad.min(right), right), y: y.clamp(top, bottom), width: w, height: h })
        })();
        function_result("render::workspace::Layout::bounds", || {
            json!({
                "input":{"panel":format!("{panel:?}"),"surface_px":[width,height],"top_px":top,"expanded":self.expanded,"timeline":self.timeline,"inspector":self.inspector,"placed":self.tools_origin.is_some()||self.time_origin.is_some()},
                "output":{"rect_px":result.map(|b|[b.x,b.y,b.width,b.height])},"error":result.is_none()
            })
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_inspector_keeps_timeline_controls_reachable() {
        for expanded in [true, false] {
            let state = Layout { timeline: true, inspector: true, expanded, ..Default::default() };
            for (w, h, top) in [(1420, 900, 152), (1280, 800, 152), (1100, 700, 180), (390, 844, 162)] {
                let tools = state.bounds(Panel::Inspector, w, h, top).unwrap();
                let ruler = state.bounds(Panel::Timeline, w, h, top).unwrap();
                assert!(tools.y + tools.height < ruler.y);
                assert!(tools.height >= 260);
            }
        }
    }

    #[test]
    fn one_scene_and_independently_restorable_floating_windows() {
        let mut state = Layout::default();
        assert!(!state.command("ui.window.invalid"));
        for cmd in ["ui.window.tree", "ui.window.time", "ui.window.tools", "ui.window.height", "ui.window.focus"] {
            assert!(state.command(cmd));
        }
        assert!(state.maximized);
        assert!(state.command("ui.window.focus"));
        assert!(state.tree && state.timeline && state.inspector && state.expanded && !state.maximized);
        for panel in [Panel::Tree, Panel::Timeline, Panel::Inspector] {
            let start = state.bounds(panel, 1072, 990, 108);
            state.place(panel, Some((i32::MIN, i32::MAX)));
            for (w, h) in [(1072, 990), (320, 640), (2560, 1440), (640, 320)] {
                let b = state.bounds(panel, w, h, 108).unwrap();
                assert!(b.x >= 0 && b.y >= 108 && b.x + b.width <= w && b.y + b.height <= h);
            }
            assert!(state.bounds(panel, 0, 640, 100).is_none());
            assert!(state.bounds(panel, i32::MAX, 640, 100).is_none());
            assert!(state.bounds(panel, 960, 100, 100).is_none());
            state.place(panel, None);
            assert_eq!(state.bounds(panel, 1072, 990, 108), start);
        }
    }
}
