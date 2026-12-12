//! One module per subcommand. Each owns its flags, its table and its exit code;
//! `main` only dispatches.

pub mod agents;
pub mod config;
pub mod doctor;
pub mod hooks;
pub mod mcp;
pub mod misc;
pub mod plugins;
pub mod providers;
pub mod scan;
pub mod skills;
pub mod usage;
