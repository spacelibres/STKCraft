//! `StkApp` methods grouped by panel. Each module sees the crate root through `use crate::*`;
//! types, construction, `show` and core state methods stay in `lib.rs`.

mod access;
mod assistant;
mod canvas;
mod dialogs;
mod editing;
mod files;
mod kernels;
mod menubar;
mod palette;
mod report;
mod sidebar;

#[cfg(test)]
pub(crate) use canvas::{MAP_NOTE_LIMIT, paint_map_notes};
