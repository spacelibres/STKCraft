//! UI-local navigation commands; mission state is deliberately untouched.
pub const SOLAR_COMMANDS: &[(&str, &str, &str)] = &[
    ("view.explorer", "Universe explorer", "View"),
    ("view.explorer.back", "Back", "View"),
    ("view.explorer.reset_camera", "Reset camera", "View"),
    ("view.explorer.close_up", "Close-up", "View"),
    ("view.solar_system", "Solar System", "View"),
    ("view.solar_inner", "Inner Solar System", "View"),
    ("view.focus.sun", "Sun", "View/Focus"),
    ("view.focus.mercury", "Mercury", "View/Focus"),
    ("view.focus.venus", "Venus", "View/Focus"),
    ("view.focus.earth", "Earth", "View/Focus"),
    ("view.focus.mars", "Mars", "View/Focus"),
    ("view.focus.jupiter", "Jupiter", "View/Focus"),
    ("view.focus.saturn", "Saturn", "View/Focus"),
    ("view.focus.uranus", "Uranus", "View/Focus"),
    ("view.focus.neptune", "Neptune", "View/Focus"),
    ("view.focus.pluto", "Pluto", "View/Focus"),
];
