# The registry overlay

Agent Toolbox ships a built-in registry of agent harnesses and the files they
keep. You can add to it, or correct it, without waiting for a release:
`~/.config/agent-toolbox/registry.toml`.

The file is read after the built-in tables on every scan, so an edit lands on
Rescan without a restart. A file that cannot be read, and every entry that is
refused, leaves the built-ins in place and is reported as one Attention finding
naming the problem (and the line, when the parser can). Accept a finding you
cannot fix with `atb doctor --ignore <ID>`.

Three rules keep the overlay from inventing facts:

- A path is written `~/…` and must stay under `$HOME`. An absolute path, a `..`
  segment or an empty remainder is dropped, not guessed at.
- A new agent is a real row: its binary or root proves it, like any other.
- A source names only registered agents; one unknown owner refuses the whole
  source and is reported, because a server attached to nothing would still be
  reported.

## Agents

```toml
[[agents]]
id = "my-agent"         # required; lowercase letters, digits, - and _
name = "My Agent"       # required
kind = "cli"            # cli | desktop | ide; default cli
bins = ["my-agent"]     # a name on $PATH, or a ~/… file
roots = ["~/.my-agent"] # configuration directories under $HOME
app = "My Agent"        # optional macOS bundle name
linux_app = ""          # optional Linux desktop entry Name=
```

A repeated id is a correction, not a duplicate: the name is replaced and the
bins and roots are appended.

## MCP servers

```toml
[[mcp]]
path = "~/.my-agent/mcp.json"
format = "json"         # json | jsonc | toml | yaml | yaml_list
key = "mcpServers"      # empty when the file is the server map itself
owners = ["my-agent"]
label = "My Agent"      # optional; the first owner's name by default
```

## Skills

```toml
[[skills]]
path = "~/.my-agent/skills"
owners = ["my-agent"]
label = "My Agent"      # optional
```

## Plugins

```toml
[[plugins]]
path = "~/.my-agent/plugins.json"
format = "json_array"   # json_array | json_map | toml_table | toml_array |
                        # toml_allow_list | yaml_map | yaml_allow_list | directory |
                        # nested_directory | vscode_installed
keys = ["plugins"]
owners = ["my-agent"]
```

Optional plugin fields: `disabled_keys`, `ignore`, `manifest` and
`default_enabled` carry the same meaning as the built-in source table (the deny
list, directory children that are not plugins, a file a directory child must
contain, and the state of a child the config does not name).

## Hooks

```toml
[[hooks]]
path = "~/.my-agent/hooks.json"
format = "json_flat"    # json_nested | json_flat | json_hook_set |
                        # json_directory | toml_nested | toml_flat |
                        # toml_array | yaml_nested | yaml_event_directory
keys = ["hooks"]
owners = ["my-agent"]
```

## Where it shows up

The merged table drives every view. An added agent appears in Agents, and its
MCP servers, skills, plugins and hooks join those matrices with the same
provenance as a built-in row. A path the overlay declares outside `$HOME` never
enters the scan.
