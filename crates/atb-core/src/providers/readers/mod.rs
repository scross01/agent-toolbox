//! One module per way a source is read. A reader named here is
//! re-exported so the dispatch in `mod.rs` sees them all.

pub(in crate::providers) mod bionic;
pub(in crate::providers) mod db;
pub(in crate::providers) mod json_agents;
pub(in crate::providers) mod json_cli;
pub(in crate::providers) mod json_desktop;
pub(in crate::providers) mod toml;
pub(in crate::providers) mod yaml;
pub(in crate::providers) mod zero;

pub(in crate::providers) use bionic::*;
pub(in crate::providers) use db::*;
pub(in crate::providers) use json_agents::*;
pub(in crate::providers) use json_cli::*;
pub(in crate::providers) use json_desktop::*;
pub(in crate::providers) use toml::*;
pub(in crate::providers) use yaml::*;
pub(in crate::providers) use zero::*;
