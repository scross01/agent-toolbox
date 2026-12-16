---
name: Agent Toolbox
description: "The machine's agent setup as a patchbay: a bench instrument panel for AI agent configuration."
colors:
  panel: "#121716"
  panel-raised: "#1a211f"
  panel-inset: "#0d1110"
  rule: "#27302d"
  rule-strong: "#39443f"
  ink: "#e7e3d9"
  ink-muted: "#9ca69f"
  ink-faint: "#828c87"
  heading: "#aec3b4"
  lamp-ok: "#56b79c"
  lamp-attention: "#dfa23c"
  lamp-broken: "#d5655c"
  lamp-disabled: "#7fa9c9"
  lamp-builtin: "#a795dc"
  selection: "#1f2a27"
  grid-ink: "rgba(231, 227, 217, 0.04)"
  scrim: "rgba(0, 0, 0, 0.35)"
typography:
  counter:
    fontFamily: "Archivo, Helvetica Neue, Helvetica, Arial, sans-serif"
    fontSize: "34px"
    fontWeight: 600
    lineHeight: 36
    letterSpacing: "-0.02em"
  page-title:
    fontFamily: "Archivo, Helvetica Neue, Helvetica, Arial, sans-serif"
    fontSize: "26px"
    fontWeight: 550
    lineHeight: 30
    letterSpacing: "-0.01em"
  section-title:
    fontFamily: "Archivo, Helvetica Neue, Helvetica, Arial, sans-serif"
    fontSize: "15px"
    fontWeight: 600
    lineHeight: 20
    letterSpacing: "-0.005em"
  body:
    fontFamily: "Archivo, Helvetica Neue, Helvetica, Arial, sans-serif"
    fontSize: "13.5px"
    fontWeight: 400
    lineHeight: 21
    letterSpacing: "0em"
  table-cell:
    fontFamily: "Archivo, Helvetica Neue, Helvetica, Arial, sans-serif"
    fontSize: "12.5px"
    fontWeight: 400
    lineHeight: 18
    letterSpacing: "0em"
  table-header:
    fontFamily: "Archivo, Helvetica Neue, Helvetica, Arial, sans-serif"
    fontSize: "10.5px"
    fontWeight: 600
    lineHeight: 14
    letterSpacing: "0.09em"
  micro-label:
    fontFamily: "Archivo, Helvetica Neue, Helvetica, Arial, sans-serif"
    fontSize: "10px"
    fontWeight: 600
    lineHeight: 14
    letterSpacing: "0.09em"
  data:
    fontFamily: "Commit Mono, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 18
    letterSpacing: "0em"
  mono-table:
    fontFamily: "Commit Mono, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "11.5px"
    fontWeight: 400
    lineHeight: 16
    letterSpacing: "0em"
rounded:
  sm: "3px"
  md: "6px"
spacing:
  space-1: "4px"
  space-2: "8px"
  space-3: "10px"
  space-4: "12px"
  space-5: "16px"
  space-6: "20px"
  space-7: "24px"
components:
  button:
    textColor: "{colors.ink}"
    rounded: "{rounded.sm}"
    padding: "0 10px"
    height: "28px"
    typography: "{typography.table-cell}"
  button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.panel}"
    rounded: "{rounded.sm}"
    padding: "0 10px"
    height: "28px"
    typography: "{typography.table-cell}"
  button-danger:
    textColor: "{colors.lamp-broken}"
    rounded: "{rounded.sm}"
    padding: "0 10px"
    height: "28px"
  stamp:
    textColor: "{colors.ink-muted}"
    rounded: "{rounded.sm}"
    padding: "0 6px"
    height: "18px"
    typography: "{typography.micro-label}"
  chip:
    textColor: "{colors.ink-muted}"
    rounded: "{rounded.sm}"
    padding: "0 9px"
    height: "28px"
    typography: "{typography.mono-table}"
  chip-on:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.panel}"
    rounded: "{rounded.sm}"
    padding: "0 9px"
    height: "28px"
  state-strip:
    backgroundColor: "{colors.panel-raised}"
    rounded: "{rounded.md}"
  mono-block:
    backgroundColor: "{colors.panel-inset}"
    rounded: "{rounded.sm}"
    padding: "8px 10px"
    typography: "{typography.mono-table}"
  table-row:
    height: "28px"
---

# Design System

Agent Toolbox is an **Operate** surface: people complete tasks in it, repeatedly,
beside a terminal. Ambition shows as precision and restraint, not expression.
The visual world is a bench instrument panel — a machined surface with engraved
labels, indicator lamps and a jack field. It is code-led: there are no comps,
and this document is the contract the build is audited against.

## Direction contract

**THESIS.** The machine's agent setup is a patchbay, and this is its panel. The
one idea this surface owns: *configuration is wiring, and you can see it.* It
refuses the category default arrangement — a SaaS dashboard of tinted summary
cards over a decorative hero, with one pastel hue per "integration". Here there
are no cards floating on a background: there is a panel, engraved rules, lamps
that mean one thing each, and a grid of ports where a connection either exists
or it does not.

**OWN-WORLD.** Graphite-green panel ground with warm bone ink at low glare;
engraved hairline rules instead of shadows; three lamp colours (teal, amber,
seal-red) that only ever mean healthy, attention, broken; tabular numerals
everywhere a value can change; a fine 8px dot grid engraved at 4% into the
panel; squared 3px edges on controls and ports, 6px on regions. The interactive
colour is ink itself — there is no accent-blue primary button anywhere.

**STORY.** Glancing at the panel, a developer sees how many agents exist, what
is wired into them, what is drifting, and what is exposed — then can drill into
any row and either fix it or copy the vendor command. They leave believing the
tool read the files rather than guessing, because every row carries its path.

**FIRST VIEWPORT.** Full-window panel. A 40px top strip with the breadcrumb and
search. A 212px left rail of engraved nav items, each with a tabular count. In
the canvas: a four-counter state strip divided by vertical rules, one sentence of
scan provenance beneath it, then the findings list — the exposed bearer token in
`~/.codex/config.toml` sits first, in seal-red, with its path in mono. Below it,
the agent grid: one mark per agent, tinted by install state, then the
model-provider grid. A 336px inspector on
the right shows the selected row's source file and line. No hero, no large
illustration, no empty decorative space.

**FORM.** An instrument panel / patchbay. Position 1 of the structures
considered: it is the only one where the MCP matrix *is* the metaphor rather
than a table that needs a legend to be understood. Chosen over (2) an accession
ledger, (3) a wiring schematic, (4) a filesystem tree, (5) a two-pane
mail-client shell, (6) a terminal emulator with chrome. `seed: none (pinned)` —
the direction was pinned by this brief and no roll was run.

**FINISH.** Unreviewed and undocumented is unfinished; this build ends with the
finish review, the verdict, DESIGN.md, and every shipping raster carrying its
provenance.

## Physical scene

*A developer at a desk at 11pm, terminal on the left half of the screen, this
window on the right, one cool task lamp and no other light.* That forces a dark
ground at low luminance — it must not outshine the terminal — with warm ink so
eight hours of glancing does not feel clinical, and lamps bright enough to read
at a glance but never glowing. A light theme exists for daylight and for
screenshots in documentation; it is the same panel under daylight, not a
different product.

## Colors

Strategy: **Restrained** — tinted neutrals, three signal lamps and one inert
steel lamp for a declared-but-switched-off server. Colour is
functional. It is never used to identify an agent or a vendor; identity is carried by name,
glyph and position, so fifteen vendors cannot turn the panel into a colour wheel.
Two surfaces state provenance rather than status — the skills reach strip, which
tints each agent mark by how that agent reaches the skill, and the copy mark,
which says file or link in one quiet ink — and neither says who the agent is.

### Tokens (dark — default)

| Token | Value | Role |
|---|---|---|
| `--panel` | `#121716` | application ground |
| `--panel-raised` | `#1A211F` | inspector, console, popovers |
| `--panel-inset` | `#0D1110` | code blocks, matrix gutters, inputs |
| `--rule` | `#27302D` | hairline separators at 1px |
| `--rule-strong` | `#39443F` | table header underline, region edges |
| `--ink` | `#E7E3D9` | primary text, and the focus ring |
| `--ink-muted` | `#9CA69F` | secondary text, table headers, labels |
| `--ink-faint` | `#828C87` | disabled text, empty-state prose (still AA on `--panel`) |
| `--heading` | `#AEC3B4` | inspector panel section headings: brighter than muted ink, tinted slightly toward the healthy lamp (hierarchy only, never status) |
| `--lamp-ok` | `#56B79C` | installed, wired, healthy |
| `--lamp-attention` | `#DFA23C` | drift, config-only, stale, divergent definitions |
| `--lamp-broken` | `#D5655C` | secret exposed, broken link, parse failure |
| `--lamp-disabled` | `#7FA9C9` | declared but disabled: present in config, not running |
| `--lamp-builtin` | `#A795DC` | shipped with the agent, not installed by you |
| `--selection` | `#1F2A27` | selected table row fill |
| `--grid-ink` | `rgba(231,227,217,0.04)` | engraved dot grid |
| `--scrim` | `rgba(0,0,0,0.35)` | overlay scrim behind the palette and diff sheet |

### Tokens (light — daylight)

| Token | Value |
|---|---|
| `--panel` | `#EDEEE9` |
| `--panel-raised` | `#F6F7F2` |
| `--panel-inset` | `#E2E4DE` |
| `--rule` | `#C9CDC5` |
| `--rule-strong` | `#A8AFA5` |
| `--ink` | `#171C1A` |
| `--ink-muted` | `#4E5753` |
| `--ink-faint` | `#5C6561` |
| `--heading` | `#33523F` |
| `--lamp-ok` | `#1B6E5A` |
| `--lamp-attention` | `#8A5A10` |
| `--lamp-broken` | `#A3342C` |
| `--lamp-disabled` | `#33587A` |
| `--lamp-builtin` | `#5B3FA0` |
| `--selection` | `#DDE1D9` |
| `--grid-ink` | `rgba(23,28,26,0.05)` |
| `--scrim` | `rgba(20,24,22,0.25)` |

### Colour rules

1. **Lamps carry status, never identity.** A vendor gets one glyph, never a hue.
2. **Status is always lamp + icon + word.** `● Installed`, `◐ Config only`,
   `○ Not found`, `⚠ Drift`, `✕ Broken`. Colour is the third signal, not the
   first, and the interface is readable in greyscale.
3. **Focus ring is `--ink`**, 2px, 2px offset, plus a 1px `--panel-inset` inner
   line so it survives on raised and inset surfaces. It is deliberately not a
   lamp colour, so focus never reads as a status.
4. **No gradients, no glass, no coloured glows, no tinted shadows.** Elevation
   exists only for true overlays (command palette, diff sheet) and is a 1px
   `--rule-strong` edge plus a flat `rgba(0,0,0,0.35)` scrim.
5. **Primary action is ink.** A filled `--ink` button with `--panel` text. There
   is no accent-coloured primary button in this product.
6. Charts and the usage sparkline use `--ink-muted` strokes with `--lamp-ok`
   only for the current period; no categorical palettes.

## Typography

- **UI: Archivo** (400 / 500 / 550 / 600). A slightly narrow, engineered grotesque
  with excellent figures, a real 500 weight, and none of the display-serif or
  geometric-startup signals. Set tighter at display sizes.
- **Data: Commit Mono** (400). Paths, filenames, commands, JSON/TOML
  snippets, session ids, versions, hashes. Quiet and legible at 11–12px, and not
  the default developer mono.
- **Engraved labels are Archivo, not mono.** Mono labels are the reflex this
  panel refuses; micro-labels are uppercase Archivo 600 with tracking.

| Role | Face | Size / line | Weight | Tracking |
|---|---|---|---|---|
| Counter numeral | Archivo, tabular | 34 / 36 | 600 | −0.02em |
| Page title | Archivo | 26 / 30 | 550 | −0.01em |
| Section title | Archivo | 15 / 20 | 600 | −0.005em |
| Body | Archivo | 13.5 / 21 | 400 | 0 |
| Table cell | Archivo | 12.5 / 18 | 400 | 0 |
| Table header | Archivo caps | 10.5 / 14 | 600 | +0.09em |
| Micro label | Archivo caps | 10 / 14 | 600 | +0.09em |
| Data / mono | Commit Mono | 12 / 18 | 400 | 0 |
| Mono in table | Commit Mono | 11.5 / 16 | 400 | 0 |

All numerals are `font-variant-numeric: tabular-nums`, everywhere, including
counts in the left rail and durations. A column of numbers that shifts width on
rescan is a defect.

## Space, grid, edges

- Base unit 4px. Scale: 4 · 8 · 10 · 12 · 16 · 20 · 24 (`--space-1` … `--space-7`);
  10 and 20 are optical half-steps kept deliberately until a rendered check
  justifies renumbering. Region padding 24px, table cell padding 8px × 12px,
  rail padding 16px.
- Row heights: **compact 28px (default)**, comfortable 36px. A density toggle
  lives in the top strip; compact is the default because the audit moment is
  comparison across many rows.
- Radii: **3px** controls and ports, **6px** regions, **0** on tables, rules and
  the matrix. No pills, no 12px+ radii, no rounded avatars.
- Borders do the work shadows would do elsewhere. Regions are separated by 1px
  `--rule`; the only filled separations are `--panel-inset` insets.
- Engraved grid: 8px dot grid at `--grid-ink`, drawn only on the canvas
  background, never inside tables or the matrix (there it creates moiré).
- Minimum canvas width 640px for tables; below 1100px the inspector collapses to
  an overlay sheet rather than shrinking the table.

## Layout shell

```
┌──────────────────────────────────────────────────────────────────────┐
│ top strip 40px  ←→ breadcrumb · search ⌘K · density · theme · rescan │
├──────────┬────────────────────────────────────────┬──────────────────┤
│ rail     │ canvas                                 │ inspector 336px  │
│ 212px    │ fluid, min 640                         │ ⌘I toggles       │
│          │                                        │                  │
│ nav +    │  state strip                           │  provenance      │
│ counts   │  findings                              │  native snippet  │
│ findings │  table / matrix / graphs               │  actions         │
│ footer:  │                                        │                  │
│ last scan│                                        │                  │
└──────────┴────────────────────────────────────────┴──────────────────┘
```

**Rail.** Nav items are Agents, MCP, Providers, Skills, Usage, Findings — each with a
right-aligned tabular count in `--ink-muted`. Active item is marked by a 2px
`--ink` left edge and `--ink` text, not a filled block. Footer holds scan
provenance: `Scanned 14 locations · 3 min ago` plus a `Rescan` action.
The Overview landing canvas is not a seventh destination: the rail masthead and
the breadcrumb's `Agent Toolbox` both return to it, underlined on hover, so no
destination is a dead end.

Counts are **unfiltered totals** (see *Severity and state*, below): narrowing a
table or the matrix never moves a rail count, so the badge can always be trusted
as the size of the problem. Two counts can be genuinely unknown: Usage, when
Agents View cannot answer, and an agent's MCP count, when one of its sources
cannot be read (Nod's database while the app is closed). Each renders as `—`,
never `0`.

**History.** The top strip's `←` and `→` walk the session's navigation
blocks: one block records the whole state (destination, selection, inspector
open, Escape return point), so a step that changed the canvas and the
inspector is undone as one, and a step that changed only the inspector
reverses only it. A block that names a row opens the inspector, so a jump
never selects something invisible. `⌘[` / `⌘]` and `Alt+←` / `Alt+→` do the
same. The ends are disabled, not silently ignored. History is in memory: a
reload starts over. Per-view state (a table's filter, scroll position, an open
sheet) is not part of a block.

**Inspector.** Not a metadata drawer — the evidence plane. For any selected row:
source file path in mono, line number, the native snippet as the core read it
from the file, the normalised form beside it, and the actions available for that
exact target: the file-manager action (*Reveal in Finder* on macOS, *Show in
Explorer* on Windows, *Show in folder* on Linux) and *Edit in file*, plus a copy
button beside each path. The interface renders the snippet the core read and
redacted; it never rebuilds one from the normalised row.
A name in the panel is a way through the app: a skill, a server or an agent name
opens that row's own panel and the view that holds it, so a reader can follow a
target without going back to the rail. The name keeps the row's type and gains
an underline on hover, never a button frame. The view it opens scrolls to the
selected row, focus moves to the panel title rather than the page, and Escape
returns to the view the click left.
When nothing is selected it shows the scan's own provenance: which registry
entries were probed and which paths were absent.

**Overview.** The landing canvas does not repeat the inventory tables. After the
state strip, provenance and the first findings, it shows two mark grids. The
Agents grid has one tile per present agent — the agent's own mark above its name
— tinted by install state and nothing else: `--lamp-ok` installed,
`--lamp-attention` config only, with a legend giving each count, and tiles
ordered installed then config only. An agent that is not installed gets no tile:
there is no row to open, and its count stays in the legend. The Model providers grid
follows, one tile per normalised endpoint, in the mark's own ink: a provider has
no install state. Selecting a tile opens the destination that holds the row
(Agents or Providers), selects that row so it scrolls into view, and opens the
inspector — a tile promises details, so it reopens a panel closed with `⌘I`.

**Navigation is flat.** Six destinations, no nesting, no tabs inside pages.
Detail lives in the inspector, so the table never loses its place.

## Signature element: the jack field

The MCP matrix is the product's memorable object and must be built as a port
field, not a table with ticks.

- Rows are servers (sticky first column, 240px, mono name). Columns are agents
  (sticky header, agent glyph + short name, 40px per port).
- A port is a 12px circle in a 40px cell:
  - **Wired** — filled `--lamp-ok`, 1px `--rule-strong` ring.
  - **Disabled** — half-filled `--lamp-disabled`: declared, but not switched on.
  - **Absent** — 1px `--rule` ring, no fill, and no text (absence is the field's
    negative space, not a "0").
  - **Divergent** — filled `--lamp-attention` with an inner notch: the server
    exists but with a different command, args, URL, env or headers than its
    siblings. Divergence is decided on normalised config values, never on the
    file's text or its format. Credential slots are auth, not config, and are
    left out: agents hold the same key under different names or different
    variables, and that is not a difference to fix.
- Hovering a port previews the snippet the core read for that port — its
  normalised form when the source has no line — in a tooltip raised 6px above the
  canvas and anchored beside the port; clicking selects and drives the
  inspector.
- Keyboard: arrow keys move focus to the next declared port, skipping a cell
  with no server; `Enter` opens the inspector.
- A server name one agent declares in two files stays one row and one port: the
  port's preview names every file, and the inspector names the file its selection
  holds, so two declarations are never read as one.
- A legend sits under the matrix as four inline items in micro-label type — it is
  a key, not a card row.

The same port vocabulary appears at smaller scale in the skills **reach strip**:
agent marks tinted by how that agent reaches the skill — `--lamp-ok` through the
global shared directory, `--lamp-attention` read from another agent's directory,
`--lamp-disabled` through a local symlink, `--ink` through a local copy, and
`--lamp-builtin` for a skill the agent ships with its own installation. An owned
entry wins over one the agent merely reads, and a shared directory wins over a
borrowed vendor directory the agent also reads — the same copy the agent panel's
"Also reads" rows name, since both read the one rule. The inherited tint
therefore means a skill reachable *only* through another agent's directory. A
mark's tooltip names the agent, the kind and the copy, adding "invalid copy"
where the frontmatter does not parse, and "broken link" where the link does not
resolve.

A skill a vendor ships with its agent is a row of the same table, never a
section below it: one table answers "what does this machine have" without the
reader checking a second list. Every agent a row involves is a mark in its
reach strip, so a shipped skill has one there too.

- **Shipped only** — a mark in `--lamp-builtin`, and a `Built in` lamp in the
  state column in place of the four installed states. The copies and install
  columns read `—`, never `0`: there is no installed copy and no install
  record. The skill total and the state chips do not include it.
- **Shipped and switched off** — the same mark in a muted built-in tint. The
  skill still ships; the vendor's own settings skip it.
- **Shipped and installed** — one agent mark, widened: the built-in copy sits
  behind and slightly to the right of the installed one, like two sheets of one
  page. It is one glyph on one row, not two marks, because the row is one skill
  seen once per agent. Each layer keeps its own tint, and an off built-in mutes
  only the layer behind. The tooltip names both directories.

The table opens on the installed inventory alone: the `Built in` chip beside the
state chips brings the shipped rows in, and `Disabled` hides rows with nothing
left switched on. Both are presentation — no count moves — and the shipped chip
off is the default, so it is not a narrowing and shows no filter line. Rows sort
by name on open; every column heading re-sorts by click, with unknowns last in
either direction. Selecting a shipped row opens its own panel: the vendors that
carry it, each directory with its copy and file actions, and whether that agent
has it switched off. `Show` reads the `SKILL.md` from that directory; the sheet
says `Ships with <agent>` where an installed skill shows its record, because a
shipped skill has no record to show.

The agent panel has three skill sections, each titled with its own count and
with no summary line above them: `Skills` (what the agent installed in its own
directories), `Shared skills` (what it reads from somewhere else — the old
`Also reads` sub-label, which told a different story and needed its own fold),
and `Built in skills` (what its installation ships, closed until opened, since
they are reference rather than the agent's wiring). Each built-in row is drawn like
the panel's own skill rows: a leading mark, the name, the `off` stamp where the
vendor's settings skip it, and the directory beneath. The mark is the page a
real directory copy wears — a shipped skill is a directory too, and the
section's label already says where it came from — so no agent mark is repeated
down a list of one agent's skills. A name there opens the built-in panel in
place: the Skills table hides that class by default, so there is no row to
travel to.

After its skill lists the agent panel lists the agent's plugins and hooks, each
in its own folded section titled with its count. Entries are grouped under the
file that declared them, so an agent whose entries all live in one config file
reads that file once, and one that spreads them over several still shows each
file once; the heading carries the path and its copy control. A plugin row is
the name, its marketplace in muted text, and an `Off` stamp when the
configuration says the plugin is switched off. A hook row is the vendor's event
name and an `Off` stamp when the source declares it disabled. Both are
read-only: a hook command runs on the user's machine, so editing one needs its
own safety design. A source that could not be read shows `unknown` in the
section title, never `0`.

Skill rows group under the directory that holds their copies, and MCP server
rows group under the file that declares them, for the same reason. A skill's
copy control sits on the skill line and copies that skill's own directory; a
disabled MCP server keeps its row and wears an `Off` stamp instead of moving to
a separate section.

Marks sit in agent-name order. Most agents read the `~/.agents` hub, so that
group is not drawn mark by mark: one **capsule** stands for it at the end of the
strip — an oblong wider than one mark but far narrower than the run it replaces,
the same width whether three agents or thirty sit behind it. It carries the
count as `+36` — the plus says "and the rest of the group" — in mono type, takes
the hub's `--lamp-ok` tint and border, and its tooltip names the hub directory
and every agent in the group, so the count still has an answer. An agent an app
switched off in its own settings is drawn as an individual muted mark rather
than folded into the capsule, because the capsule means "loads this skill".

### Copy marks

A skill copy carries one mark naming what sits at its path — a page for a real
directory (`File`), a link for a symlink (`Symlink`). The mark leads the row,
before the skill's name, in the same quiet `--ink-faint` the skills panel gives
its icons: the shape says the kind, and one ink keeps a list of twelve rows calm.
The core classifies where the content sits from the registry's declared roots, so
the CLI, the desktop app and the browser read one answer; the interface only
picks the mark. The tooltip and the screen-reader label keep the word and the
place — the shared `~/.agents` hub, the agent's own configuration, or outside
both, with a link that does not resolve named as such — and the inspector repeats
the place in words, so colour is never the only signal.

- "The agent's own configuration" means any root the registry declares for that
  agent, not only its skills directory: a link into the harness's own data
  directory stays grey. A registry that omits that directory misreports the link
  as outside, so the roots are part of the finding's correctness, not a UI detail;
  a registry test enforces that every scanned skill source sits under one of its
  owner's roots.
- A broken link is still a copy. The scanner reports it with no content, so the
  row states the link itself in red rather than leaving it to the finding alone;
  the inspector shows `does not resolve`. Having no content, it takes no part in
  drift or duplicate comparison, and the broken-symlink finding remains a
  blocker.
- A `⚠ Drift` or `◐ Duplicate` stamp can sit on the same row; that stamp keeps an
  ink word and an amber glyph (see *Severity and state*), so it is never read as
  the copy's own kind.
- The mark is a copy's only claim on its row. A row an agent owns ends in that
  row's own action icons: unlink a symlink, delete a real directory and every
  link that points at it. The plans are the ones the skills panel runs, so the
  diff sheet, the backup and the undo are the same.
- An MCP server the agent owns takes two action icons on its row: a power switch
  that plans an enable or a disable, and a bin. The core says whether the file
  can be edited at all (`writable`), so a row it cannot write carries neither.

A skill an app has switched off in its own settings is shown in the Reach
column, not on the state: that agent's mark turns muted grey, and its title
reads `switched off in the app`. That app's own panel also stamps the skill's
row `OFF` beside its copy stamp, so its skill list does not read as "all of
these load". The copy is installed, still counted, and may
still be loaded by another agent, so nothing is added to the row's lamp, its
copy count or its size. The core reads the setting from the app's own file —
Augure Desktop and Hermes list names, Antigravity, Qwen, Copilot and Crush list names
in JSON, Claude Code maps a name to `off`, Codex names a skill or the path of
its `SKILL.md`, and Mistral Vibe lists exact, glob or `re:` patterns — and
applies it to the app, not only to a copy it owns: a skill the app reads from
the shared hub is off for that app, while another app's copy keeps its mark.
Vibe's default agent can override both lists in its own file, so that file is
read too. The per-agent fact is `disabled_in` on the skill; the copy stamp stays
with the owning app.

Grey is never the only signal: the mark's title and accessible name say the
fact, the inspector's copy line names the app (`switched off in Antigravity CLI`),
and `atb skills` appends `· off in Augure Desktop` to the state word. Off is not a sixth lamp and
not a severity: a switched-off skill keeps whatever state its copies earn.

### Install record marks

`npx skills add` writes an install record with one entry per installed name. The
installer puts it in `$XDG_STATE_HOME/skills/.skill-lock.json` when that variable
is set, and in `~/.agents/.skill-lock.json` otherwise. The record names the
source and, when it can, a hash of the folder it wrote. Two marks say what that
record proves about the files on disk. Neither is a lamp and neither is a state:
a skill keeps whatever state its copies earn.

| Mark | Tint | Means |
|---|---|---|
| `CHANGED` | `--lamp-attention` | The folder no longer hashes to the record's `computedHash`: something changed the files after install. |
| `UNVERIFIED` | `--ink-muted` marker | The record holds no hash this build can reproduce: a v3 lock stores the source folder's git tree hash, which names a tree upstream, not these files. |

- `CHANGED` repeats the `skill_changed` attention finding, so it takes the
  attention tint. It carries no glyph: the word is the signal, and it stays
  readable in greyscale. It is not a sixth lamp and never replaces the state
  lamp beside it.
- `UNVERIFIED` is a marker in the `NAME ≠ DIR` family, not a warning. It states a
  limit of the record, not a change to the files, and it raises no finding:
  nothing is known to be wrong, so there is nothing to fix. The words are chosen
  so the two cannot be read as one: `unverified` is never drawn as `changed`.
- A record with no hash, no shared-hub copy to compare, or files that cannot be
  read is `unverified`. It never reads as a match.
- When the record is `unverified` or `changed`, the panel and the SKILL.md
  sheet offer `Check upstream`: it fetches that tree from GitHub, compares every
  file, and shows `match`, `changed` with the paths, or the reason it could not
  check. A `changed` record is offered the check too, because its folder hash can
  say the files differ but cannot name the files that moved. It runs only on that
  click — no scan calls the network — and it writes nothing. It is the one
  control in the skills views that uses the network.
- Both records are read, the XDG file first and the home file after it: an
  entry in both takes the XDG one, the file the installer would have just
  written, and either file alone is enough to know where a skill came from.
- Both sit beside the skill name in the Skills table, after `NAME ≠ DIR`; the
  inspector shows the mark next to the source in *Installed from*, and the
  SKILL.md sheet shows it after the source with one sentence in the same words.
- Neither is drawn when there is no install record: a hand copy or a plugin
  install has nothing to check, and is not called unverified.
- The CLI appends the same words to the state cell — `shared · changed`,
  `shared · unverified` — so a terminal teaches the same vocabulary. `--json`
  carries the fact as `install_check` (`match`, `changed`, `unverified`), absent
  when there is no record.

### Edit states on an MCP row

The `edit` column answers one question: can this row be toggled from here? The
core decides and the surfaces only read the answer.

| Word | Tint | Means |
|---|---|---|
| `file` | muted ink | this agent's own config file, in a format the editor writes (JSON, JSONC, TOML): editable here |
| `shared` | muted ink | read in from another agent's file: only that owner can toggle it |
| `read` | `--lamp-attention` | a file Agent Toolbox reads but cannot edit: YAML, or a server map at the root or under a nested key |
| `app` | `--lamp-attention` | stored in the application's own database (Cherry Studio, Nod): change it inside the app |
| `managed` | `--lamp-attention` | installed by the app as a bundle (Freebuff Desktop): the app launches it, so it is read-only here |

Double-click toggles only a `file` row. The inspector shows the toggle for those
and states the reason for the others. `read` is not `app`: the first is a limit
of this editor that may close, the second is a write another product owns.
`managed` is not `app` either: the row points at a file, but the app owns the
launch. A row that is not writable here is still listed in full — with its port
state, provenance and secret marks — because the inventory is the fact, not the
affordance.

Nod is the one source that comes and goes: its database listens only while Nod
runs, so the scan queries it then and starts nothing. With Nod closed no rows are
listed and the agent's MCP count is `—`, not `0`. A table this build does not
understand is the same: unknown, and never a finding, because Nod owns its schema
and promises no compatibility. Cherry Studio's database follows one rule with
Nod: an unknown table or column leaves the count unknown and raises no finding. A
database file that cannot be opened still raises one, because the user can act
on it.

### Model providers

The Providers view is a table, not a second matrix: one row per provider,
identified by its normalised endpoint in mono (operation suffix and
trailing API version stripped, so `…:11434/v1` and `…:11434` are one row,
while Z.ai's coding-plan and regular APIs keep their different prefixes) —
the endpoint is the unique identifier, so the same provider configured in
two agents is one row. A
provider with no declared endpoint (a built-in named without one, where no
canonical endpoint is known) shows `—` under Endpoint and groups under its
declared name; unknown is never dressed as an address.

- Names are consistent everywhere: the core canonicalises each provider's
  display name (`Ollama`, `Poolside`, `OpenAI`, `llama.cpp`, `Z.ai`, …)
  whatever spelling the declaring file used, and an id-like custom name is
  title-cased (`cherry-gateway` → `Cherry Gateway`). A multi-word proper
  name as declared (`Z.ai GLM Coding Plan`) is kept; the raw spelling
  remains visible in the snippet.
- Columns: name, endpoint, the agents configured with it (agent marks plus
  names; a mark opens that agent), and the auth words the declarations carry
  (`OAuth`, `API key`, `Env key`, `Command`, `No auth`, `Unknown`).
  Endpoint and Name headers sort (click to flip direction; endpoint-less
  rows sort last either way); the search field matches endpoint, name and
  agent, and auth chips narrow by credential kind. Both are pure
  presentation: neither moves the rail count or any counter.
- A provider carries its own monochrome mark beside its name — the vendor's
  glyph where one exists in the same CC0/MIT sets the agent marks come from
  (OpenAI, Anthropic, Google, Ollama, Zai, llama.cpp, Groq, DeepSeek,
  OpenRouter, Mistral, Kimi, MiniMax, Xiaomi MiMo, and the rest), resolved
  by endpoint host first and declared name second, never by colour. A
  provider with no known mark gets the generated grid, seeded by its
  endpoint so the same gateway wears the same face everywhere. Marks
  appear in this table, in the provider panel, and in the agent panel.
- The agent panel lists the providers that agent itself configures above
  its sections, before its MCP servers: mark, name (opens the provider
  here, in this view), a `Default` stamp for the selected provider, an `Off`
  stamp when the app's own switch is off, the auth word and
  env-var name, then the endpoint. An agent whose configuration
  cannot be queried says so in words instead of showing an empty list.
- Selecting a row opens the inspector with every agent's own declaration:
  its file and line, how its credential is supplied (an env-var name is
  shown; a value never is), the redacted native snippet the
  core read, and the file-manager action for that exact file.
- The Agents table carries a Providers count per agent: declarations the
  agent itself makes, or `—` when its configuration cannot be queried from
  a local file (cloud-side connections, encrypted state) — never `0` for
  "not asked". `docs/model-providers.md` records, agent by agent, which
  side of that line each harness falls on.
- A provider row is read-only here. Changing an endpoint or a key belongs
  to the agent's own configuration or sign-in flow, so the panel states the
  file and line and offers no edit.

### Writes and undo

A write is previewed as a diff and applies only from *Apply diff*. The backup
folder is `0700` and the backup file is `0600`. The edited file keeps its own
mode: a `0600` config stays `0600`, so the edit never widens who can read a
credential.

A bare `atb undo` restores one plan, the newest, and consumes its journal lines;
a second undo goes one plan further back. `atb undo --id` restores the plan it
names. Nothing is lost and nothing is replayed twice.

## Components

A deliberately small vocabulary; nothing is styled ad hoc.

- **Region** — 1px rule, 6px radius, `--panel-raised` when it must lift above
  the canvas. No shadow.
- **StateStrip** — counter + label pairs divided by vertical rules; the numeral
  is the only 34px type in the product.
- **FindingRow** — severity glyph, one-line title in `--ink` followed by the
  marks of the agents the finding is about (six at most, the rest counted
  `+N`; each mark names its agent), evidence path in mono `--ink-muted`, and a
  single inline action. The path line leads with the surface's category word in
  `--ink-faint` (`MCP · ~/.cursor/mcp.json:12`); a row that merged several
  surfaces appends `+N`, whose title names them, and the inspector spells them
  as `also in …`. Ordered blocker → attention →
  note, and grouped under a micro-label header that carries the word and count
  (`Blockers · 2`, `Attention · 3`, `Notes · 5`), so the rank is never
  colour-only and never repeated on every row. In a flat, filtered list the
  row's `aria-label` opens with the severity word instead.
- **DataTable** — sticky header with 1px `--rule-strong` underline, 28px rows,
  zebra-free, selected row `--selection`, sortable columns, resizable where a
  column can genuinely vary (paths, names). A discontinued product's row appears
  only while configuration for it still exists: dimmed ink and `DISCONTINUED`
  after the name, so the word carries the meaning and not the dim alone. The
  Sessions column is a count when Agents View reports one, a muted `×` when none of its
  providers parses that product, and `—` when it parses the product
  but reports no count. The mark means *unwatched*, the dash *unknown*, and
  neither is a zero. When Agents View is unavailable the Sessions and Last
  used columns are absent: with no API to ask, every cell would say the same
  unknown.
- **Matrix / JackField** — as specified above.
- **Lamp** — glyph + word; the only status primitive.
- **Stamp** — a compact engraved block in two roles: the three install states
  (`INSTALLED`, `CONFIG ONLY`, `NOT FOUND`) in the agent table and agent detail
  header, and the install-record marks (`CHANGED`, `UNVERIFIED`); see *Install
  record marks*. The copy kind is not a stamp: it is the page or link mark in
  *Copy marks*.
- **MonoBlock** — `--panel-inset`, 1px `--rule`, copy button top-right, line
  numbers only for file excerpts (never for commands).
- **RedactionChip** — `⟨redacted⟩` in mono on `--panel-inset`; a `Reveal` control
  appears only on explicit user action and is never available in a screenshot
  or export path.
- **DiffSheet** — full-height overlay, unified diff, additions in `--lamp-ok` at
  12% background, removals in `--lamp-broken` at 12%, with the target path in the
  header and `Apply` as an ink-filled button disabled until the diff finishes
  computing.
- **StreamConsole** — `--panel-inset`, mono at 11.5px, labelled with the exact
  command in the header, streaming lines, `Stop` as a secondary ink-outline
  button. Failure keeps stderr verbatim and does not auto-dismiss.
- **CommandPalette** — one search over destinations, agents, servers, skills and
  actions; grouped by kind; keyboard only.
- **EmptyState** — a rule-bounded block with a title, one sentence of what was
  looked for and where, and the next action. Never an illustration.

## Severity and state

Three severities rank findings; five lamps name states. The two vocabularies are
related but not interchangeable, and collapsing them is how a design drifts into
colour-only status.

| Severity | Colour family it owns | Set by |
|---|---|---|
| `blocker` | seal-red, `✕` | core only |
| `attention` | amber, `⚠` and `◐` | core only |
| `note` | muted ink, `○` | core only |

- `●` is **not** a severity. It is the healthy state and appears only on rows
  that carry no finding at all.
- The glyph is chosen by the finding kind (`⚠` for drift, `◐` for an inactive
  server); the colour family is chosen by severity. A row therefore cannot be
  simultaneously amber `⚠ Drift` and a `note`.
- On a skill row a state stamp (`⚠ Drift`, `◐ Duplicate`) sits beside the copy
  mark, so its word is ink and only the glyph carries amber, while the mark stays
  one quiet ink. A state therefore never reads as a copy's kind, and a mark never
  as a state.
- A key that is there in a shape the reader does not understand is its own kind,
  `shape`, and a blocker with `✕`: the contents are unknown, not empty. The
  evidence is the file and the detail names the key (`mcp_servers` is present but
  not a table of servers). A source that still yielded some rows keeps its probe
  `found` and names the parts it could not read; one that yielded none reads
  `unreadable` with the same detail, so a broken file cannot look like a clean
  one with no entries.
- Severity is assigned where the finding is created, in the core, and is
  read-only in the interface. The GUI may filter but can neither escalate nor
  suppress: matrix-status filters, table search and severity chips change what
  is listed, and never the rail badge, the StateStrip counters, the Findings
  total, or any exit code. Hiding a blocker leaves the badge reading what it
  read before.
- Ignoring is the one persisted exception, and it is not a filter: a finding
  the user marks ignored keeps its severity glyph and its row, and leaves the
  active counters, the rail badge and the exit code. The row carries a muted
  `IGNORED` stamp; the Findings head reads `N active · M ignored`; the Ignored
  view lists it (and any entry whose finding is gone) with `Un-ignore`. Filters
  still change none of the numbers.
- A filter is always visible as such — an active-filter bar naming the filter
  and its result count sits above the content it narrowed, and is the only place
  a narrowed number may appear. On Findings the controls are a search field
  over title, detail, category, path, agent and remediation, single-select
  category chips (`All`, `Skill`, `MCP`, `Provider`, `Plugin`, `Hook`, `Agent`)
  and severity chips; a category matches `also_in` too, so a merged row stays
  on every surface that raised it. Any active filter drops the severity groups
  into one flat list and repeats the severity word in each row's `aria-label`;
  clearing them restores the groups. The page-head total, the rail badge and
  the StateStrip counters keep the unfiltered numbers.
- Usage and Agents View counts are exempt from filtering entirely; they belong to
  another product's truth. The one exception is the usage page's own period
  selector (All time / Last year / Last 30 days / Last 7 days): it re-windows
  the table's tokens and cost from the daily breakdowns the scan already
  carried, computed once in the core, and drops agents with no activity in
  the period. Sessions stay archive totals (the API exposes no per-period
  session count, and the panel says so), and no counter, rail count or exit
  code moves.

## State language

| State | Presentation |
|---|---|
| First run | Panel with the rail present and the canvas showing what will be scanned; `Rescan` is the single ink button. |
| Scanning | A 2px indeterminate `--ink` line at the top of the canvas plus counters filling in place. Never a full-panel spinner, never skeleton shimmer on a table that already has old data — keep the old data and mark it `Scanning…` in the footer. |
| No agents found | Treated as a real finding, not an empty state: list the registry paths that were probed and offer *Add a harness*. |
| Unreadable / malformed file | Row stays visible with a `✕ Broken` lamp; inspector shows the parse error and byte offset. The rest of the matrix still renders. |
| Skill name ≠ directory | The row keeps its real state (`● Single` / `● Shared`) with a muted `NAME ≠ DIR` marker beside the name, and the finding stays attention. The spec forbids the name, but clients load the skill and warn, so it is not broken. |
| Skill files changed after install | The row keeps its state and adds an amber `CHANGED` mark beside the name. The `skill_changed` finding stays attention, with the folder as evidence and a reinstall command as remediation. The inspector and the SKILL.md sheet name the same fact. |
| Install record cannot verify the files | The row keeps its state and adds a muted `UNVERIFIED` marker: the record holds only the source folder's git tree hash, so the build cannot compare it with the files on disk. No finding is raised and the exit code does not move; the marker says what is unknown, not that the files changed. |
| Secret detected | RedactionChip in the value, blocker finding at the top with the file path, and the row's lamp flips to broken. |
| Drift | `⚠ Drift` lamp plus the two file paths and a byte-level diff affordance. |
| Skill switched off in an app | The row keeps its state lamp; that agent's mark in Reach turns muted grey and its title says `switched off in the app` (a hub agent keeps its own mark instead of joining the capsule). The app's agent panel stamps the skill's row `OFF`, and the inspector's copy line names the app. The copy stays in the inventory, in the counts and in the size totals — only that app skips it. |
| Config key in an unknown shape | The row's source reports `unreadable` when nothing could be read, or `found` with the same detail when some entries were read; a `shape` blocker names the file and key. The table never shows `0 servers` for it. |
| Session counts unknown | The usage summary answered but the agents list failed on both attempts (one retry). Tokens, cost and last used still render; every session cell and the Sessions total show `—`, and the reason — e.g. `Agents View answered HTTP 503` — is named under the counters. |
| Delegated command running | StreamConsole replaces the inspector's action area, not the page. |
| Delegated failure | StreamConsole stays open with stderr, exit code and a copyable report. |
| Usage unavailable | The Usage destination names which of four causes applies — Agents View not installed, its daemon not running, its token rejected, or an API version this build does not understand — with the path probed and the endpoint called, then the one matching action. Every other destination stays intact. See *Usage unavailable*, below. |

### Usage unavailable

Agents View is the only optional provider, so this state is designed rather than
improvised. It has exactly four causes and each one names itself:

| Cause | Detection | Copy | Action |
|---|---|---|---|
| **Not installed** | no `agentsview` on `PATH` and no runtime record under `~/.agentsview` | "Agents View is not installed. Usage is read from its API, so nothing else on this panel is affected." | `Copy install command` |
| **Daemon not running** | `~/.agentsview` exists, no live runtime record, `/api/ping` unreachable | "Agents View is installed but its daemon isn't running. Usage comes from its API, not its database." | `Start Agents View`, `Copy command` |
| **Token rejected** | the first request returns 401 or 403 | "Agents View rejected the token. Its `auth_token` may have changed, or a token saved in the endpoint control may be stale." | `Recheck`, `Copy command` |
| **API version not understood** | ping succeeds but the advertised version falls outside the supported range, or a required field is missing | "Agents View answered with an API version this build does not understand (found X, supports Y)." | `Recheck`, `Copy command` |

- **No placeholder zeros.** Unreachable renders `—` and "unknown", never
  `0 sessions` or `0 tokens`. An unknown written as a zero is a lie the product
  cannot afford (Principle 4).
- **`Start Agents View` is always a deliberate click.** It is the only control
  in the product that launches another process on the user's behalf, it never
  fires from navigation or a scan, and its copy states that it starts a
  background service. The passive probe is `/api/ping` only.
- **The endpoint is editable in place.** A daemon can move ports, so the panel
  carries an *Agents View endpoint* control: one input (blank with the default as
  placeholder), an optional token field, `Save endpoint`, and `Clear override`.
  It writes only `agentsview_url` in `~/.config/agent-toolbox/config.toml`, shows
  that path, and states whether the address currently comes from the file or from
  auto-detection. The token is write-only: the core stores it in a private file
  beside the config, the panel says only whether one is set, and `Clear token`
  deletes it. A refused value (non-loopback, a path, `https://`) is reported
  inline and leaves the file untouched. The control is present in the unavailable
  states too — "daemon not running" is exactly when pointing at another port
  matters — and it is absent in demo/static mode, where nothing can write.
- **Four causes are never merged into one message.** "Usage unavailable" alone is
  not a design; the user's next action differs completely between an install and
  a rejected token.
- **A half answer still names itself.** The agents list can fail while the
  summary answers; the retry happens inside the same load — never a new process,
  never a click — and the panel keeps every token it already has.

### Usage comes with the scan

The browser and desktop snapshot read usage once, with the scan. Rows, fleet
totals and usage-dependent findings therefore come from one answer, and opening
the window makes no second probe. The probe is bounded, so an unreachable daemon
delays the window once and then reports its own cause. `atb scan` stays a
filesystem read; `atb doctor` calls the same scan, and `atb usage` reads only
usage. Harnesses Agents View names that match no registry row are listed as
unmapped rather than silently dropped. The table sorts by agent, sessions,
output tokens, cost and last used (unknowns last in either direction), and
its period selector (all time, last year, last 30 days, last 7 days)
re-windows tokens and cost from the same daily breakdowns; sessions remain
archive totals throughout, because the API exposes no per-period count.

`registry::USAGE_ALIASES` maps Agents View's harness names onto registry ids and
is matched before an id, so an alias can redirect a harness that shares one; a
test pins the single alias that does (Agents View's `freebuff` is the CLI, the
registry id `freebuff` is Freebuff Desktop).

## Motion

Operate mode earns motion only where it explains a change of state.

- Ports seat on toggle: 90ms `cubic-bezier(0.2, 0, 0, 1)` scale 0.92 → 1.
- Inspector and palette: 120ms opacity + 4px translate. Nothing slides across
  the canvas.
- Row selection is instant — a 60ms background transition at most.
- Counters do not tick or count up; they change.
- `prefers-reduced-motion: reduce` sets every duration to 0ms and removes the
  port scale, with no functionality lost.

## CLI output design

The CLI is an equal peer, so its output is designed, not printed.

- Fixed column model, left to right: lamp glyph, agent, state, MCP count, skills
  count, path. Columns align by the widest value; mono for path and counts.
- Lamps in the terminal are `●` `◐` `○` `⚠` `✕` — the same five states as the
  GUI, so the two surfaces teach each other.
- Colour only when stdout is a TTY and `NO_COLOR` is unset; `--json` and
  `--no-color` emit plain text. Piped output is always machine-parseable.
- `atb doctor` groups by severity and prints one finding per block: title, path,
  and a copyable remediation command. Exit codes: `0` clean, `1` findings at
  attention, `2` blockers, `3` scan failure. No flag can change a finding's
  severity, and no filter can change the exit code. `--ignored` lists the
  ignored set, `--ignore <ID>`/`--unignore <ID>` change the persisted store,
  and ignored findings are left out of the exit code; `--json` still emits
  every finding with its `ignored` flag and a summary carrying `active` and
  `ignored`.
- `--json` always emits the **unfiltered** finding set — the same set the exit
  code is computed from — and adds `"filtered": true` only when a filter did
  narrow a human-facing view. A script must never read a narrowed list as a
  clean machine.
- The MCP table's `edit` column uses the same five words as the inspector —
  `file`, `shared`, `read`, `app`, `managed` — and prints the legend beneath the
  table, so a terminal never has to guess which rows a toggle would reach.
- An `atb skills` row switched off in an app keeps its state word and appends
  `· off in Augure Desktop`; `--json` carries `disabled` on the copy and
  `disabled_in` on the skill, so a script sees the same fact without parsing the
  suffix.
- `atb skills --verify <path>` is the one skills path that uses the network, and
  it never writes: it fetches the upstream folder tree the install record names,
  compares each file's git blob id and executable bit with the shared-hub copy,
  and prints `match`, `changed` (with the paths) or `not checked` (with the
  reason). A lost or added executable bit reads `executable bit differs`; a
  platform with no such bit (Windows) does not compare it. A file that differs
  in more than one way names each way in the same run, for example `content
  differs, executable bit differs`.
  Exit codes: `0` match, `1` changed, `3` not checked. A file that differs only
  in its line endings is named but not counted as a change, because the
  installer's own hash ignores CRLF. `--json` emits the same answer, with
  `state`, `changed`, `missing`, `extra` and the `reason` when there is one.
  `--verify-all` runs the same check for every install record, prints one line
  per skill and then `N records · N match · N changed · N not checked`; a record
  with no installed copy reads `not checked` instead of vanishing. It exits `1`
  if any skill changed, else `3` if any could not be checked, else `0`; changed
  outranks not-checked because a difference is a fact and an unreachable GitHub
  is a limit. Like `--verify`, it never writes.
- `atb providers` lists one row per provider: normalised endpoint, name,
  the agents configured with it and its auth words, with the
  counts beneath (`29 providers · 34 declarations`). `--agent` narrows the
  human view; `--json` emits the unfiltered provider set plus
  `"filtered": true`. Like the other inventory listings it exits `0`;
  findings and their exit codes belong to `atb doctor`.
- `atb usage` reports an unreachable daemon; it starts one only with
  `--start-daemon`, mirroring the panel's explicit control. Nothing else in the
  CLI has a flag that launches a background service.
- Progress goes to stderr; results go to stdout. Piping `atb agents | jq` must
  never require a flag to be clean.

## Copy rules

- Sentence case for headings, labels and buttons. Never title case.
- Buttons are verbs: `Rescan`, `Apply diff`, `Copy command`, `Undo`.
- Numbers carry units: `4 agents`, `2.3 MB`, `3 min ago`.
- Paths, commands and identifiers are mono and always shown in full first, with
  `~` abbreviated only after the user has seen the absolute form once.
- Never say "seamless", "powerful", "AI-powered", "effortless", "unlock".
- Agents are software: "Claude Code is installed", never "Claude Code thinks".
- A finding states the fact, then the evidence: "Bearer token in plaintext —
  ~/.codex/config.toml, line 84".

## Refusals

These are absolute in this product, and the finish review audits them:

- No SaaS-dashboard grammar: no tinted metric cards in a 4-up row, no rounded
  pastel chips, no hero band, no "welcome back".
- No per-vendor colour identity, no vendor logos recoloured, no emoji.
- No glassmorphism, gradients, neon glow, or decorative mesh backgrounds.
- No sparkle/AI iconography, no robot imagery, no mascot.
- No gamification: no streaks, scores, confetti or progress celebrations.
- No destructive action without a DiffSheet and an undo entry.
- No tooltip-only affordance, and no icon without a label in a primary flow.
- No global loading spinner that hides data already on screen.
- No placeholder zero where the truthful answer is unknown; unreachable is `—`.
- No background service started, and no daemon launched, to make a panel look
  complete.

## Accessibility specifics

- Every interactive target ≥ 28 × 28px; ports get a 32px hit area inside a 40px
  cell.
- Focus order follows the visual shell: rail → canvas → inspector.
- The matrix is a grid with proper row/column semantics and announced
  coordinates ("context7, Claude Code, wired").
- Redaction is never the only affordance: screen readers hear "redacted value"
  plus the finding that explains why.
- Zoom to 200% keeps the rail and inspector usable by collapsing the inspector
  into the palette-driven sheet at 1100px.
- Table headers are real headers with `scope`; a data table that is visually
  dense is still semantically a table.
