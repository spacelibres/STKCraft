//! Browser event and element bindings for the shared workspace.
use super::*;
use stkcraft_render::workspace::Panel;
use web_sys::PointerEvent;

const WINDOWS: [(&str, Panel); 3] = [("tree", Panel::Tree), ("timeline", Panel::Timeline), ("inspector", Panel::Inspector)];

pub(super) fn arrange() {
    let result = (|| {
        let doc = document()?;
        let work = doc.query_selector(".work").ok()??;
        let (w, h) = (work.client_width(), work.client_height());
        let top = doc.query_selector(".scene-tools").ok()??.get_bounding_client_rect().bottom().ceil() as i32;
        let top = top.saturating_add(10).min((h / 2).max(0));
        for (key, panel) in WINDOWS {
            let el = work.query_selector(&format!("[data-float={key}]")).ok()??;
            let (rect, z) = edit(|v| {
                let state = &v.space.windows;
                (state.bounds(panel, w, h, top), if state.front == Some(panel) { 6 } else { 4 })
            })?;
            let b = rect?;
            el.set_attribute("style", &format!("left:{}px;top:{}px;width:{}px;height:{}px;z-index:{z}", b.x, b.y, b.width, b.height)).ok()?;
        }
        Some((w, h, top))
    })();
    function_result(
        "web::floating::arrange",
        || json!({"input":{"windows":WINDOWS.len()},"output":{"surface_and_toolbar_px":result},"error":result.is_none()}),
    );
}

fn target(el: &Element) -> Option<(Panel, Element)> {
    let result = (|| {
        let parent = el.closest("[data-float]").ok()??;
        let id = parent.get_attribute("data-float")?;
        let (_, kind) = WINDOWS.iter().find(|(k, _)| *k == id)?;
        Some((*kind, parent))
    })();
    function_result(
        "web::floating::target",
        || json!({"input":{"element":true},"output":{"panel":result.as_ref().map(|(p,_)|format!("{p:?}"))},"error":false}),
    );
    result
}

pub(super) fn key(handle: &Element, key: &str) -> bool {
    let result = (|| {
        let (panel, el) = target(handle)?;
        let r = el.get_bounding_client_rect();
        let (x, y) = (r.left() as i32, r.top() as i32);
        let xy = match key {
            "ArrowLeft" => Some((x.saturating_sub(16), y)),
            "ArrowRight" => Some((x.saturating_add(16), y)),
            "ArrowUp" => Some((x, y.saturating_sub(16))),
            "ArrowDown" => Some((x, y.saturating_add(16))),
            "Home" => None,
            _ => return None,
        };
        edit(|v| v.space.windows.place(panel, xy))?;
        arrange();
        Some(())
    })();
    function_result("web::floating::key", || json!({"input":{"reset":key=="Home","step_px":16},"output":{"handled":result.is_some()},"error":false}));
    result.is_some()
}

pub(super) fn install(root: &Element) -> Option<()> {
    let result = (|| {
        // Capture on the persistent root so a playback refresh cannot lose the drag.
        let moving = std::rc::Rc::new(std::cell::Cell::new(None::<(i32, Panel, i32, i32)>));
        for name in ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture"] {
            let active = moving.clone();
            let area = root.clone();
            let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
                let id = e.pointer_id();
                if name == "pointerdown" && e.button() == 0 && e.is_primary() {
                    if let Some(node) = e.target().and_then(|t| t.dyn_into::<Element>().ok())
                        && let Some((panel, el)) = target(&node)
                    {
                        edit(|v| v.space.windows.front = Some(panel));
                        arrange();
                        if node.matches(".grip").unwrap_or(false) && area.set_pointer_capture(id).is_ok() {
                            let r = el.get_bounding_client_rect();
                            active.set(Some((id, panel, e.client_x().saturating_sub(r.left() as i32), e.client_y().saturating_sub(r.top() as i32))));
                        }
                    }
                } else if let Some((pointer, panel, dx, dy)) = active.get()
                    && id == pointer
                {
                    if name == "pointermove" {
                        let origin = (e.client_x().saturating_sub(dx), e.client_y().saturating_sub(dy));
                        edit(|v| v.space.windows.place(panel, Some(origin)));
                        arrange();
                    } else {
                        active.set(None);
                    }
                }
            });
            root.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref()).ok()?;
            cb.forget();
        }
        Some(())
    })();
    function_result(
        "web::floating::install",
        || json!({"input":{"windows":WINDOWS.len()},"output":{"installed":result.is_some()},"error":result.is_none()}),
    );
    result
}
