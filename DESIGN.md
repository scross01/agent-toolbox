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

<!-- impeccable:design-map -->
Name: Agent Toolbox
Colors: panel #121716, panel-raised #1a211f, panel-inset #0d1110, rule #27302d, rule-strong #39443f, ink #e7e3d9, ink-muted #9ca69f, ink-faint #828c87, heading #aec3b4, lamp-ok #56b79c, lamp-attention #dfa23c, lamp-broken #d5655c (+5 more in the frontmatter)
Fonts: Archivo (counter, page-title, section-title, body, table-cell, table-header, micro-label); Commit Mono (data, mono-table)
Type sizes: counter 34px, page-title 26px, section-title 15px, body 13.5px, table-cell 12.5px, table-header 10.5px, micro-label 10px, data 12px, mono-table 11.5px
Spacing: space-1 4px, space-2 8px, space-3 10px, space-4 12px, space-5 16px, space-6 20px, space-7 24px
Radius: sm 3px, md 6px
Components (12): Region, StateStrip, FindingRow, DataTable, Lamp, Stamp, MonoBlock, RedactionChip, DiffSheet, StreamConsole, CommandPalette, EmptyState
Map: docs/model-providers.md
Full: .impeccable/design-full.md (read a section when you need its detail)
