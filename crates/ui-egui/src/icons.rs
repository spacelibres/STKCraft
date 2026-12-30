//! External SVG controls. Rasterize coverage only, then apply the active
//! foreground when painting. The cache retains one density per asset and logical size.
use crate::Tokens;
use egui::{Color32, Rect, Response, Sense, Ui, Vec2};
use resvg::{tiny_skia, usvg};
use sha2::{Digest, Sha256};
use stkcraft_trace::{function_result, json};

macro_rules! icons {
    ($($key:ident => $file:literal,)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon { $($key,)+ Brand }

        pub const ALL: [Icon; 95] = [$(Icon::$key,)+ Icon::Brand];

        // Runtime resolution and diagnostics at the texture boundary.
        const fn resource(icon: Icon, dark: bool) -> &'static str {
            match icon {
                $(Icon::$key => concat!("icons/", $file, ".svg"),)+
                Icon::Brand => if dark {"brand/icon-white.svg"}else{"brand/icon-navy.svg"},
            }
        }
    }
}
icons! {
    Satellite => "satellite",
    Facility => "house",
    Target => "crosshair",
    Sensor => "radar",
    Planet => "orbit",
    Moon => "moon",
    Galaxy => "sparkles",
    Sun => "sun",
    New => "file-plus",
    Open => "folder-open",
    Save => "save",
    Undo => "undo-2",
    Redo => "redo-2",
    Settings => "settings",
    Help => "circle-help",
    Theme => "palette",
    Play => "play",
    Pause => "pause",
    Time => "clock",
    ZoomIn => "zoom-in",
    ZoomOut => "zoom-out",
    View => "eye",
    Visible => "eye",
    Fullscreen => "maximize-2",
    Export => "download",
    Search => "search",
    Hidden => "eye-off",
    Selected => "circle-check",
    Success => "circle-check",
    Warning => "triangle-alert",
    Add => "plus",
    Close => "ui-close",
    Reset => "ui-reset",
    Tree => "ui-tree",
    Properties => "ui-properties",
    Map => "ui-map",
    Globe => "ui-globe",
    System => "ui-system",
    Access => "ui-access",
    Compute => "ui-compute",
    Stations => "ui-stations",
    Timeline => "ui-timeline",
    Stack => "ui-stack",
    Merge => "ui-merge",
    Schedule => "ui-schedule",
    Difference => "ui-difference",
    Swap => "ui-swap",
    Filter => "ui-filter",
    GapLarge => "ui-gap-large",
    GapSmall => "ui-gap-small",
    Pin => "ui-pin",
    Unpin => "ui-unpin",
    Solo => "ui-solo",
    ShowAll => "ui-show-all",
    Report => "ui-report",
    Chart => "ui-chart",
    Aer => "ui-aer",
    Rates => "ui-rates",
    Summary => "ui-summary",
    Position => "ui-position",
    Velocity => "ui-velocity",
    Up => "ui-up",
    Down => "ui-down",
    Previous => "ui-previous",
    Next => "ui-next",
    Back => "ui-back",
    StepBack => "ui-step-back",
    StepForward => "ui-step-forward",
    PrevEdge => "ui-prev-edge",
    NextEdge => "ui-next-edge",
    PrevVisible => "ui-prev-visible",
    NextVisible => "ui-next-visible",
    Height => "ui-height",
    Fit => "ui-fit",
    MarkIn => "ui-mark-in",
    MarkOut => "ui-mark-out",
    Clip => "ui-clip",
    Loop => "ui-loop",
    Clear => "ui-clear",
    Apply => "ui-apply",
    Remove => "ui-remove",
    Source => "ui-source",
    Destination => "ui-destination",
    Copy => "ui-copy",
    Edit => "ui-edit",
    Delete => "ui-delete",
    Refresh => "ui-refresh",
    Load => "ui-load",
    Import => "ui-import",
    Link => "ui-link",
    Send => "ui-send",
    Keyboard => "ui-keyboard",
    Stop => "ui-stop",
    Language => "ui-language",
}

/// Do not allow installed artwork to fetch files, load CSS, expand
/// references or create nested drawing trees. Only the verified masters
/// may use the mask and transforms in the original VI.
fn raster(svg: &str, name: &str, size: u32) -> Option<egui::ColorImage> {
    let result = (|| {
        if svg.len() > 16384 || !(1..=256).contains(&size) {
            return None;
        }
        let mark = match name {
            "brand/icon-white.svg" => Some("91e2e044a633df1b388040d425345f1737776da53d6fde3c0bb8bb581886fa79"),
            "brand/icon-navy.svg" => Some("42da2ed4c0bac6900e1b444de64db223f7981e67e607aed0f8b2b022b46d5728"),
            _ => None,
        };
        if let Some(hash) = mark
            && format!("{:x}", Sha256::digest(svg.as_bytes())) != hash
        {
            return None;
        }
        let doc = usvg::roxmltree::Document::parse_with_options(svg, usvg::roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: 128 }).ok()?;
        if mark.is_none() {
            let root = doc.root_element();
            if !root.has_tag_name("svg") || root.attribute("viewBox") != Some("0 0 24 24") || root.attribute("stroke") != Some("currentColor") {
                return None;
            }
            for node in doc.descendants().filter(|n| n.is_element()) {
                if node != root && (node.parent() != Some(root) || !matches!(node.tag_name().name(), "path" | "rect" | "circle" | "line")) {
                    return None;
                }
                if !node.attributes().all(|a| match a.name() {
                    "fill" | "stroke" => matches!(a.value(), "none" | "currentColor"),
                    "stroke-linejoin" | "stroke-linecap" => a.value() == "round",
                    "class" | "viewBox" | "stroke-width" | "width" | "height" | "d" | "r" | "rx" | "ry" | "x" | "x1" | "x2" | "y" | "y1" | "y2"
                    | "cx" | "cy" => a.value().len() <= 4096,
                    _ => false,
                }) {
                    return None;
                }
            }
        }
        let tree = usvg::Tree::from_xmltree(&doc, &usvg::Options::default()).ok()?;
        let mut map = tiny_skia::Pixmap::new(size, size)?;
        let scale = size as f32 / tree.size().width().max(tree.size().height());
        resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut map.as_mut());
        if !map.pixels().iter().any(|p| p.alpha() > 0) {
            return None;
        }
        let pixels = map
            .pixels()
            .iter()
            .map(|p| {
                if mark.is_some() {
                    Color32::from_rgba_premultiplied(p.red(), p.green(), p.blue(), p.alpha())
                } else {
                    Color32::from_white_alpha(p.alpha())
                }
            })
            .collect();
        Some(egui::ColorImage::new([size as usize; 2], pixels))
    })();
    function_result(
        "ui::icons::raster",
        || json!({"input":{"asset":name,"svg_bytes":svg.len(),"edge_px":size},"output":{"pixels":result.as_ref().map(|v|v.pixels.len())},"error":result.is_none()}),
    );
    result
}

fn texture(ctx: &egui::Context, icon: Icon, edge: f32) -> Option<egui::TextureHandle> {
    let name = resource(icon, Tokens::get().chrome == Tokens::DARK.chrome);
    let size = (edge * ctx.pixels_per_point()).round().clamp(1., 256.);
    let mut cached = false;
    let result = (|| {
        if !size.is_finite() || !edge.is_finite() || edge <= 0. {
            return None;
        }
        let size = size as u32;
        // The same artwork can appear in a rail and toolbar in one frame.
        // Keep their densities independently without accumulating monitor scales.
        let id = egui::Id::unique(("svg", name, edge.round().clamp(1., 64.) as u32));
        if let Some((px, handle)) = ctx.data(|d| d.get_temp::<(u32, Option<egui::TextureHandle>)>(id))
            && px == size
        {
            cached = true;
            return handle;
        }
        let image = match stkcraft_render::load_interface_svg(name) {
            Ok(svg) => raster(&svg, name, size),
            #[cfg(target_arch = "wasm32")]
            Err(stkcraft_render::ResourceError::Pending(_)) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
                return None;
            }
            Err(_) => None,
        };
        let texture = image.map(|im| ctx.load_texture(name, im, egui::TextureOptions::LINEAR));
        ctx.data_mut(|d| d.insert_temp(id, (size, texture.clone())));
        texture
    })();
    function_result(
        "ui::icons::texture",
        || json!({"input":{"asset":name,"size_pt":edge,"edge_px":size},"output":{"cached":cached,"available":result.is_some()}}),
    );
    result
}

/// Paint the verified VI mark in its original ink, or a theme-tinted SVG.
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let image = texture(painter.ctx(), icon, rect.width());
    if let Some(handle) = &image {
        // Align only the origin so narrow track icons do not straddle texels.
        let scale = painter.ctx().pixels_per_point();
        let origin = egui::pos2((rect.min.x * scale).round() / scale, (rect.min.y * scale).round() / scale);
        painter.image(
            handle.id(),
            Rect::from_min_size(origin, rect.size()),
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            if icon == Icon::Brand { Color32::WHITE } else { color },
        );
    }
    function_result(
        "ui::icons::paint",
        || json!({"input":{"icon":resource(icon,Tokens::get().chrome==Tokens::DARK.chrome),"edge_pt":rect.width()},"output":{"painted":image.is_some()}}),
    );
}

pub fn button(ui: &mut Ui, icon: Icon, size: f32, tooltip: &str) -> Response {
    let r = control(ui, icon, size, tooltip, true, false);
    function_result(
        "ui::icons::button",
        || json!({"input":{"icon":resource(icon,false),"size_pt":size},"output":{"clicked":r.clicked(),"enabled":r.enabled()}}),
    );
    r
}

pub(crate) fn action(ui: &mut Ui, icon: Icon, tooltip: &str, enabled: bool, selected: bool) -> Response {
    let r = control(ui, icon, 18., tooltip, enabled, selected);
    function_result(
        "ui::icons::action",
        || json!({"input":{"icon":resource(icon,false),"enabled":enabled,"selected":selected},"output":{"clicked":r.clicked(),"focused":r.has_focus()}}),
    );
    r
}

fn control(ui: &mut Ui, icon: Icon, size: f32, tooltip: &str, enabled: bool, selected: bool) -> Response {
    let t = Tokens::get();
    let image = texture(ui.ctx(), icon, size);
    let response = ui.add_enabled(enabled, |ui: &mut Ui| {
        // Missing data must never leave an invisible command under the cursor.
        let Some(handle) = &image else {
            return ui.small_button(tooltip.lines().next().unwrap_or_default());
        };
        let (rect, r) = ui.allocate_exact_size(Vec2::splat(size + 8.), Sense::click());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, r.enabled(), selected, tooltip));
        let hot = r.hovered() || r.has_focus();
        if selected || hot || r.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, 4., if selected || r.is_pointer_button_down_on() { t.select_bg } else { t.control_hover });
        }
        if r.has_focus() {
            ui.painter().rect_stroke(rect, 4., egui::Stroke::new(1.5, t.hover), egui::StrokeKind::Inside);
        }
        let color = if selected {
            t.text
        } else if hot {
            t.hover
        } else {
            t.icon
        };
        ui.painter().image(
            handle.id(),
            Rect::from_center_size(rect.center(), Vec2::splat(size)),
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            color,
        );
        r
    });
    if response.has_focus() && !response.hovered() {
        response.show_tooltip_text(tooltip);
    }
    function_result(
        "ui::icons::control",
        || json!({"input":{"icon":resource(icon,false),"size_pt":size,"selected":selected,"enabled":enabled},"output":{"svg":image.is_some(),"clicked":response.clicked(),"hovered":response.hovered(),"focused":response.has_focus()}}),
    );
    response.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// The mark is an optional installation asset. Leave room only when verified.
pub(crate) fn brand(ui: &mut Ui, size: f32) {
    let image = texture(ui.ctx(), Icon::Brand, size);
    if let Some(handle) = &image {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        ui.painter().image(handle.id(), rect, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)), Color32::WHITE);
    }
    function_result(
        "ui::icons::brand",
        || json!({"input":{"asset":resource(Icon::Brand,Tokens::get().chrome==Tokens::DARK.chrome),"size_pt":size},"output":{"painted":image.is_some()}}),
    );
}

/// Non-interactive icon.
pub fn show(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint(ui.painter(), rect, icon, color);
    response
}

pub fn kind_icon(kind: stkcraft_scenario::ObjectKind) -> Icon {
    let icon = match kind {
        stkcraft_scenario::ObjectKind::Satellite => Icon::Satellite,
        stkcraft_scenario::ObjectKind::Facility => Icon::Facility,
        stkcraft_scenario::ObjectKind::Target => Icon::Target,
        stkcraft_scenario::ObjectKind::Sensor => Icon::Sensor,
        stkcraft_scenario::ObjectKind::Chain => Icon::Link,
        stkcraft_scenario::ObjectKind::Constellation => Icon::Stack,
    };
    function_result("ui::icons::kind_icon", || json!({"input":{"kind":kind.as_str()},"output":{"icon":format!("{icon:?}")}}));
    icon
}

#[cfg(test)]
pub(crate) fn named_buttons(out: &egui::PlatformOutput) -> Vec<(String, Rect)> {
    out.accesskit_update
        .iter()
        .flat_map(|tree| &tree.nodes)
        .filter_map(|(_, node)| {
            if node.role() != egui::Role::Button {
                return None;
            }
            let b = node.bounds()?;
            Some((
                node.label()?.lines().next()?.to_owned(),
                Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_loads_its_tintable_svg() {
        for icon in ALL.into_iter().filter(|&i| i != Icon::Brand) {
            let name = resource(icon, false);
            let svg = stkcraft_render::load_interface_svg(name).unwrap();
            for px in [16, 18, 24, 32, 48] {
                let im = raster(&svg, name, px).unwrap_or_else(|| panic!("{name} at {px}px"));
                assert!(im.pixels.iter().any(|p| p.a() > 100), "{name}");
            }
        }
    }

    #[test]
    fn refuse_foreign_svg_and_oversized_images() {
        let name = resource(Icon::Play, false);
        let svg = stkcraft_render::load_interface_svg(name).unwrap();
        for part in ["<image href='file:///test'/>", "<script/>", "<use/>", "<g/>", "<path style='fill:red'/>"] {
            assert!(raster(&svg.replace("</svg>", &format!("{part}</svg>")), name, 16).is_none());
        }
        assert!(raster(&svg, resource(Icon::Brand, false), 24).is_none());
        assert!(raster(&svg, name, 257).is_none());
        assert!(stkcraft_render::load_interface_svg("icons/../other.svg").is_err());
    }

    #[test]
    fn mixed_sizes_reuse_textures_across_tint_changes() {
        let ctx = egui::Context::default();
        assert!(texture(&ctx, Icon::Visible, f32::NAN).is_none());
        for color in [Color32::WHITE, Color32::BLACK] {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                for size in [15., 18., 15.] {
                    show(ui, Icon::Visible, size, color);
                }
            });
            if color == Color32::WHITE {
                assert!(out.textures_delta.set.len() >= 2);
            } else {
                assert!(out.textures_delta.set.is_empty());
            }
            out.textures_delta.clear();
        }
    }

    #[test]
    fn svg_caption_is_accessible_but_drawn_only_on_hover_or_focus() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.);
        let caption = "Zoom in";
        let mut tick = 0u32;
        let mut frame = |events, enabled, focus| {
            tick += 1;
            let mut pos = egui::Pos2::ZERO;
            let mut out = ctx.run_ui(egui::RawInput { time: Some(f64::from(tick)), events, ..Default::default() }, |ui| {
                let r = action(ui, Icon::ZoomIn, caption, enabled, false);
                if focus {
                    r.request_focus();
                }
                assert_eq!(r.enabled(), enabled);
                assert!(!r.clicked());
                pos = r.rect.center();
            });
            assert!(named_buttons(&out.platform_output).iter().any(|(s, _)| s == caption));
            let shown = out.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==caption));
            out.textures_delta.clear();
            (pos, shown)
        };
        let (pos, visible) = frame(vec![], true, false);
        assert!(!visible);
        frame(vec![egui::Event::PointerMoved(pos)], true, false);
        frame(vec![], true, false);
        assert!(frame(vec![], true, false).1);
        let pointer = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![pointer(true)], false, false);
        frame(vec![pointer(false)], false, false);
        frame(vec![egui::Event::PointerGone], true, true);
        frame(vec![], true, false);
        assert!(frame(vec![], true, false).1);
    }

    #[test]
    fn all_icons_paint_at_requested_size() {
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for icon in ALL {
                    let response = show(ui, icon, 20.0, Color32::WHITE);
                    assert_eq!(response.rect.width(), 20.0);
                    assert_eq!(response.rect.height(), 20.0);
                }
            });
        });
        output.textures_delta.clear();
    }

    #[test]
    fn icon_set_covers_objects_menus_tools_and_status() {
        assert!(ALL.len() >= 88);
        for icon in [
            Icon::Satellite,
            Icon::Facility,
            Icon::Target,
            Icon::Sensor,
            Icon::Planet,
            Icon::Moon,
            Icon::Galaxy,
            Icon::Sun,
            Icon::New,
            Icon::Open,
            Icon::Save,
            Icon::Undo,
            Icon::Redo,
            Icon::Settings,
            Icon::Help,
            Icon::Theme,
            Icon::Play,
            Icon::Pause,
            Icon::Time,
            Icon::ZoomIn,
            Icon::ZoomOut,
            Icon::View,
            Icon::Fullscreen,
            Icon::Export,
            Icon::Search,
            Icon::Visible,
            Icon::Hidden,
            Icon::Selected,
            Icon::Warning,
            Icon::Success,
        ] {
            assert!(ALL.contains(&icon));
        }
        assert_eq!(kind_icon(stkcraft_scenario::ObjectKind::Satellite), Icon::Satellite);
        assert_eq!(kind_icon(stkcraft_scenario::ObjectKind::Sensor), Icon::Sensor);
    }
}
