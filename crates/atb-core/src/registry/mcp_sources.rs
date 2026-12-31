//! MCP sources: the files an agent declares its servers in, and the application
//! databases that hold them instead.

use super::{McpDbKind, McpDbSource, ScanPath};
use crate::platform::{common, linux, macos, unix, windows};

/// A global switch that turns every MCP server an agent declares off at once.
///
/// `layers` lists the vendor's user-config files from strongest to weakest; the
/// first layer that declares `key` decides, and when none does
/// `default_enabled` applies. Project-level files are out of scope.
pub struct McpGate {
    pub agent: &'static str,
    pub key: &'static str,
    pub layers: &'static [ScanPath],
    pub default_enabled: bool,
}

pub const MCP_GATES: &[McpGate] = &[
    // gptme's `[mcp] enabled` defaults to false (`MCPConfig.enabled`). Its user
    // files merge local over main over runtime defaults, and an explicit value
    // in a stronger file wins.
    McpGate {
        agent: "gptme",
        key: "mcp.enabled",
        layers: &[
            unix("~/.config/gptme/config.local.toml"),
            unix("~/.config/gptme/config.toml"),
            unix("~/.config/gptme/config.runtime.toml"),
        ],
        default_enabled: false,
    },
];

/// Servers stored in an application database rather than a config file.
pub const MCP_DB_SOURCES: &[McpDbSource] = &[
    McpDbSource {
        path: macos("~/Library/Application Support/CherryStudio/Data/cherrystudio.sqlite"),
        table: "mcp_server",
        kind: McpDbKind::Sqlite,
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    McpDbSource {
        path: linux("~/.config/CherryStudio/Data/cherrystudio.sqlite"),
        table: "mcp_server",
        kind: McpDbKind::Sqlite,
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    // The community Flatpak keeps its XDG directories under ~/.var/app.
    McpDbSource {
        path: linux(
            "~/.var/app/com.cherry_ai.CherryStudio/config/CherryStudio/Data/cherrystudio.sqlite",
        ),
        table: "mcp_server",
        kind: McpDbKind::Sqlite,
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    McpDbSource {
        path: windows("AppData/Roaming/CherryStudio/Data/cherrystudio.sqlite"),
        table: "mcp_server",
        kind: McpDbKind::Sqlite,
        owners: &["cherry"],
        label: "Cherry Studio",
    },
    // Nod keeps its MCP connections in the PostgreSQL database of its local
    // profile: one `discovered_connections` row per account, with `paths`
    // entries of `kind: "mcp"` holding the endpoint. The app's own server reads
    // the table, so this row is read-only. No profile is created here; the
    // reader queries the running server and starts nothing.
    //
    // Nod has one local profile, always named `local`; the id under
    // `~/.nod-desktop` names its private VM, not a second profile. A desktop app
    // connected to a self-hosted server keeps only the server address and an
    // encrypted token, and the connections stay on that server, so there is no
    // second local profile to declare. On Linux the app is a Flatpak, so the
    // profile sits under the sandbox path, not `~/.config`.
    McpDbSource {
        path: macos("~/Library/Application Support/nod/profiles/local/database/data"),
        table: "discovered_connections",
        kind: McpDbKind::Postgres,
        owners: &["nod"],
        label: "Nod",
    },
    McpDbSource {
        path: linux("~/.var/app/io.n8n.Nod/config/nod/profiles/local/database/data"),
        table: "discovered_connections",
        kind: McpDbKind::Postgres,
        owners: &["nod"],
        label: "Nod",
    },
    McpDbSource {
        path: windows("AppData/Roaming/nod/profiles/local/database/data"),
        table: "discovered_connections",
        kind: McpDbKind::Postgres,
        owners: &["nod"],
        label: "Nod",
    },
];

/// A store a vendor keeps its MCP servers in that this product cannot read: an
/// encrypted app database, never opened. The agent's MCP count is unknown, not
/// zero. The path is evidence for a probe where it is known; nothing reads it,
/// and the count is unknown on every platform even where the path is not.
pub struct OpaqueMcpSource {
    pub agent: &'static str,
    pub path: crate::platform::ScanPath,
    pub reason: &'static str,
}

pub const OPAQUE_MCP_SOURCES: &[OpaqueMcpSource] = &[
    // Raycast keeps MCP servers in SEE-encrypted SQLite under its support
    // directory (the Keychain holds the key). Only the macOS path is
    // verified; Raycast for Windows exists, so its count is unknown too.
    OpaqueMcpSource {
        agent: "raycast",
        path: macos("Library/Application Support/com.raycast.macos/main.db"),
        reason: "Raycast keeps MCP servers in an encrypted database Agent Toolbox does not read",
    },
    // Intent stores `mcp.servers` in the user's secrets file beside `~/intent`,
    // a 0600 flat JSON map that also holds tokens. It is a secret store, so it
    // is never opened; the count is unknown, never zero.
    OpaqueMcpSource {
        agent: "intent",
        path: common("intent/.secrets.json"),
        reason: "Intent keeps MCP servers in the secrets file ~/intent/.secrets.json, which Agent Toolbox does not read",
    },
];
