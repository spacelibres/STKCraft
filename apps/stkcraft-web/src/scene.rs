//! One bounded stream of read-only state requests. The timeline owns the
//! clock. Never reserve a command ID while a submission or recovery is active.
use super::*;
use crate::panel::workspace::{CanvasDrag, Frame, Moment};
use stkcraft_render::universe::{CameraButton, CameraInput, EarthViewport, WheelUnit};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData, PointerEvent, WheelEvent};

async fn sample(moment: &Moment, base: &Moment) -> Result<Frame> {
    let result = async {
        let mut points = std::collections::BTreeMap::new();
        if !moment.ids.is_empty() {
            let mut client = BrowserClient::connect().await?;
            if client.session().snapshot != moment.snapshot {
                return Err(Error::Protocol);
            }
            for &id in &moment.ids {
                let name =
                    edit(|v| (!v.busy && v.pending.is_none() && v.moment().as_ref() == Some(base)).then(|| v.names.get(&id).cloned()).flatten())
                        .flatten()
                        .ok_or(Error::Protocol)?;
                let req = command(&client, "object.state", json!({"name":name,"frame":"bodyfixed","minutes":moment.minutes}))?;
                match client.submit(&req).await {
                    Ok(Submission::Complete(answer)) if answer.snapshot == moment.snapshot => {
                        let p = moment.point(id, &name, &answer.result).ok_or(Error::Protocol)?;
                        points.insert(id, p);
                    }
                    // Unsupported states have no marker. Never invent a
                    // position or extrapolate another object's trajectory.
                    Err(Error::Remote(_)) => continue,
                    Err(e) => return Err(e),
                    _ => return Err(Error::Protocol),
                }
            }
        }
        Ok(Frame { moment: moment.clone(), points })
    }
    .await;
    function_result(
        "web::scene::sample",
        || json!({"input":{"tai_min":moment.minutes,"objects":moment.ids.len(),"revision":moment.snapshot.scenario_revision,"frame":"ECEF"},"output":{"points":result.as_ref().ok().map(|f|f.points.len())},"error":result.is_err()}),
    );
    result
}

/// Prefetch while playing. The old cursor and its exact positions stay
/// together until the entire next frame is ready. Manual seeks instead
/// invalidate the old positions immediately and coalesce pending reads.
pub(super) fn sync(advance: bool) {
    let next = edit(|v| {
        let base = v.moment()?;
        if v.busy || v.failed || v.pending.is_some() || v.space.inflight || !advance && v.scene_frame().is_some() {
            return None;
        }
        let target = if advance {
            let m = v.model.as_ref().map(|m| m.clock()).or_else(|| v.light_display()?.solo)?;
            v.at_cursor(Some((m.cursor + m.span() / 600.).min(m.stop)))?
        } else {
            base.clone()
        };
        v.space.inflight = true;
        Some((base, target))
    })
    .flatten();
    let scheduled = next.is_some();
    if !advance {
        paint(false);
    }
    if let Some((base, m)) = next {
        spawn_local(async move {
            let result = sample(&m, &base).await;
            let success = result.is_ok();
            let accepted = edit(|v| {
                v.space.inflight = false;
                if v.busy || v.pending.is_some() || v.moment().as_ref() != Some(&base) || advance && !v.playing {
                    return false;
                }
                if !success {
                    v.close_lighting();
                    v.space.frame = None;
                    v.failed = true;
                    v.status = "三维状态读取失败，请刷新工程会话。".into();
                    return true;
                }
                v.space.frame = result.ok();
                true
            });
            function_result(
                "web::scene::sync::complete",
                || json!({"input":{"tai_min":m.minutes,"revision":m.snapshot.scenario_revision,"play":advance},"output":{"accepted":accepted},"error":!success}),
            );
            match accepted {
                Some(false) => sync(false),
                Some(true) if !success => render(),
                Some(true) if advance => position(None),
                Some(true) => paint(false),
                None => {}
            }
        });
    } else if advance {
        // The timeline remains usable for supported offline reports and
        // for non-Earth scenarios which have no ECEF presentation.
        position(None);
    }
    function_result("web::scene::sync", || json!({"input":{"time_scale":"TAI","advance":advance},"output":{"scheduled":scheduled}}));
}

pub(super) fn paint(redraw: bool) {
    let result = (|| {
        let doc = document()?;
        let canvas = doc.get_element_by_id("earth")?.dyn_into::<HtmlCanvasElement>().ok()?;
        let rect = canvas.parent_element()?.get_bounding_client_rect();
        let (width, height) = crate::panel::workspace::raster_size(rect.width(), rect.height(), web_sys::window()?.device_pixel_ratio())?;
        let resized = (canvas.width(), canvas.height()) != (width, height);
        let (globe, draw, instant, state, labels, info, reference) = edit(|v| {
            let now = v.moment();
            let utc = now
                .as_ref()
                .and_then(|m| stkcraft_time::format_epoch(m.tai, stkcraft_time::TimeFormat::Iso8601).ok())
                .map(|s| s.replace('T', " ").chars().take(23).collect::<String>() + " UTC")
                .unwrap_or_default();
            let focused = v.space.aim.is_some() && v.camera_action("focus");
            let globe = EarthViewport::from_fixed(&v.space.camera, width, height).ok()?;
            let (labels, info, visible) = v.overlay(&globe);
            let mut reference = "";
            let status = if let Some(m) = now {
                reference = "ECEF";
                if let Some(frame) = v.scene_frame() {
                    let missing = m.ids.len().saturating_sub(frame.points.len());
                    if missing > 0 {
                        format!("{missing} 个状态不可用")
                    } else if visible == 0 && !frame.points.is_empty() {
                        "对象在视野外".to_owned()
                    } else {
                        String::new()
                    }
                } else if v.space.inflight {
                    "同步中".to_owned()
                } else {
                    "无当前状态".to_owned()
                }
            } else if v.snapshot.is_some() {
                "当前场景无可用地固视图".to_owned()
            } else {
                "等待工程".to_owned()
            };
            Some((globe, focused || resized || redraw || !canvas.has_attribute("data-ready"), utc, status, labels, info, reference))
        })??;
        canvas.set_hidden(reference.is_empty());
        if draw && !reference.is_empty() {
            if resized {
                canvas.set_width(width);
                canvas.set_height(height);
                canvas.remove_attribute("data-ready").ok()?;
            }
            let context = canvas.get_context("2d").ok()??.dyn_into::<CanvasRenderingContext2d>().ok()?;
            let pixels = globe.rgba().ok()?;
            let image = ImageData::new_with_u8_clamped_array_and_sh(wasm_bindgen::Clamped(&pixels), canvas.width(), canvas.height()).ok()?;
            context.put_image_data(&image, 0., 0.).ok()?;
            canvas.set_attribute("data-ready", "true").ok()?;
        }
        doc.get_element_by_id("anchors")?.set_inner_html(&labels);
        doc.get_element_by_id("coordinates")?.set_inner_html(&info);
        doc.get_element_by_id("instant")?.set_text_content(Some(&instant));
        doc.get_element_by_id("reference")?.set_text_content(Some(reference));
        doc.get_element_by_id("frame-status")?.set_text_content(Some(&state));
        Some(draw)
    })();
    function_result("web::scene::paint", || json!({"input":{"frame":"ECEF","redraw":redraw},"output":{"painted":result},"error":result.is_none()}));
}

pub(super) fn install_camera(root: &Element) -> Option<()> {
    let ok = (|| {
        for name in ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture"] {
            let handle = Closure::<dyn FnMut(PointerEvent)>::new(move |event: PointerEvent| {
                let id = event.pointer_id();
                let x = event.client_x();
                let y = event.client_y();
                match name {
                    "pointerdown" if event.is_primary() => {
                        let button = match event.button() {
                            0 => CameraButton::Primary,
                            1 => CameraButton::Middle,
                            2 => CameraButton::Secondary,
                            _ => return,
                        };
                        if let Some(canvas) = event.target().and_then(|t| t.dyn_into::<HtmlCanvasElement>().ok())
                            && canvas.id() == "earth"
                            && canvas.set_pointer_capture(id).is_ok()
                        {
                            event.prevent_default();
                            let _ = canvas.focus();
                            edit(|v| v.space.drag = Some(CanvasDrag { id, button, x, y }));
                        }
                    }
                    "pointermove" => {
                        let changed = edit(|v| {
                            let drag = v.space.drag.filter(|d| d.id == id)?;
                            let canvas = event.target()?.dyn_into::<HtmlCanvasElement>().ok()?;
                            let rect = canvas.get_bounding_client_rect();
                            v.space.drag = Some(CanvasDrag { x, y, ..drag });
                            Some(v.navigate(CameraInput::Drag {
                                button: drag.button,
                                dx_pt: f64::from(x) - f64::from(drag.x),
                                dy_pt: f64::from(y) - f64::from(drag.y),
                                width_pt: rect.width().ceil() as u32,
                                height_pt: rect.height().ceil() as u32,
                            }))
                        });
                        if changed == Some(Some(true)) {
                            paint(true);
                        }
                    }
                    _ => {
                        edit(|v| {
                            if v.space.drag.is_some_and(|d| d.id == id) {
                                v.space.drag = None;
                            }
                        });
                    }
                }
            });
            root.add_event_listener_with_callback(name, handle.as_ref().unchecked_ref()).ok()?;
            handle.forget();
        }
        // Only the interactive globe consumes secondary click and middle autoscroll.
        let suppress = Closure::<dyn FnMut(Event)>::new(|event: Event| {
            if event.target().and_then(|t| t.dyn_into::<HtmlCanvasElement>().ok()).is_some_and(|e| e.id() == "earth") {
                event.prevent_default();
            }
        });
        for name in ["contextmenu", "auxclick"] {
            root.add_event_listener_with_callback(name, suppress.as_ref().unchecked_ref()).ok()?;
        }
        suppress.forget();
        let resize = Closure::<dyn FnMut(Event)>::new(|_| {
            super::floating::arrange();
            paint(false);
        });
        web_sys::window()?.add_event_listener_with_callback("resize", resize.as_ref().unchecked_ref()).ok()?;
        resize.forget();
        let wheel = Closure::<dyn FnMut(WheelEvent)>::new(move |event: WheelEvent| {
            if event.ctrl_key() || event.meta_key() {
                return;
            }
            if event.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|e| e.id() == "earth") {
                let unit = match event.delta_mode() {
                    WheelEvent::DOM_DELTA_PIXEL => WheelUnit::Point,
                    WheelEvent::DOM_DELTA_LINE => WheelUnit::Line,
                    WheelEvent::DOM_DELTA_PAGE => WheelUnit::Page,
                    _ => return,
                };
                if event.delta_y() == 0. {
                    return;
                }
                event.prevent_default();
                if edit(|v| v.navigate(CameraInput::Wheel { unit, up: -event.delta_y() })) == Some(true) {
                    paint(true);
                }
            }
        });
        root.add_event_listener_with_callback("wheel", wheel.as_ref().unchecked_ref()).ok()?;
        wheel.forget();
        Some(())
    })();
    function_result(
        "web::scene::install_camera",
        || json!({"input":{"target":"workspace"},"output":{"installed":ok.is_some()},"error":ok.is_none()}),
    );
    ok
}
