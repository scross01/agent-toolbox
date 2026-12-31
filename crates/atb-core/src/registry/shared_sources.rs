//! Sources shared by several tools, or by no single owner ("shared conventions").
//! Harness-owned sources live in the owning `Harness` entry in `agents.rs`.

use super::{HookSource, McpFormat, McpSource, PluginSource, ProviderSource, SkillSource};
use crate::platform::{common, unix, windows};

pub const SHARED_MCP: &[McpSource] = &[
    // Freebuff CLI and ZCode read this shared file directly; the others use the
    // adjacent `skills/` convention only.
    McpSource {
        path: common("~/.agents/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &[],
        label: "Shared .agents",
    },
    // A different file from the one above: Warp's provider table gives the
    // dot-prefixed `.agents/.mcp.json` as the "Other agents" cross-tool
    // convention (the same shape as Warp's own `.warp/.mcp.json`), and no single
    // product owns it, so its rows are reported as shared.
    McpSource {
        path: common("~/.agents/.mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &[],
        label: "Shared .agents",
    },
    // Devin for Terminal and Devin Desktop (the renamed Windsurf) both keep
    // their user servers in this file, so both own it. The older
    // ~/.codeium/windsurf file is still imported on every platform.
    McpSource {
        path: unix("~/.config/devin/mcp_config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["devin", "windsurf"],
        label: "Devin · Devin Desktop",
    },
    McpSource {
        path: windows("AppData/Roaming/devin/mcp_config.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["devin", "windsurf"],
        label: "Devin · Devin Desktop",
    },
    // Both LM Studio and Bionic initialise and sync this bridge file.
    // Bionic's own MCP connections live in apps/bionic/.internal/ng-mcp.json.
    McpSource {
        path: common("~/.lmstudio/mcp.json"),
        format: McpFormat::Json,
        key: "mcpServers",
        owners: &["lmstudio", "bionic"],
        label: "LM Studio · Bionic",
    },
];

pub const SHARED_SKILLS: &[SkillSource] = &[
    // The de-facto shared hub. Most tools read it without any extra setting;
    // Oh-My-Pi deliberately does not read another agent's home skills directory.
    SkillSource {
        path: common("~/.agents/skills"),
        owners: &[],
        label: "Shared .agents",
    },
    SkillSource {
        path: common("~/.config/agents/skills"),
        owners: &[],
        label: "Shared .config/agents",
    },
    // Devin for Terminal and Devin Desktop read the same library.
    SkillSource {
        path: unix("~/.config/devin/skills"),
        owners: &["devin", "windsurf"],
        label: "Devin · Devin Desktop",
    },
    SkillSource {
        path: windows("AppData/Roaming/devin/skills"),
        owners: &["devin", "windsurf"],
        label: "Devin · Devin Desktop",
    },
];

pub const SHARED_PROVIDERS: &[ProviderSource] = &[];

pub const SHARED_PLUGINS: &[PluginSource] = &[];

pub const SHARED_HOOKS: &[HookSource] = &[];
