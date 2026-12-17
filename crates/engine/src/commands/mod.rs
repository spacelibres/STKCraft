//! Command handlers grouped by domain. Each module sees the crate root through `use crate::*`;
//! types, `impl Engine` blocks and the registry stay in `lib.rs`.

mod access;
mod ai;
mod kernel;
mod object;
mod oem;
mod report;
mod scenario;
mod settings;
mod standards;

pub(crate) use access::*;
pub(crate) use ai::*;
pub(crate) use kernel::*;
pub(crate) use object::*;
pub(crate) use oem::*;
pub(crate) use report::*;
pub(crate) use scenario::*;
pub(crate) use settings::*;
pub(crate) use standards::*;
