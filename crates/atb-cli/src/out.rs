//! Rendering for the CLI: colours, table columns and the JSON envelope.
//!
//! Presentation only — every fact it prints is computed in `atb-core`.

use atb_core::model::{InstallState, Severity};

/// Data printed to a terminal must not carry control characters: a config
/// value can hold ESC and drive the terminal (OSC 52, title changes). Newline
/// and tab are kept for multi-line text; every other C0/C1 control is dropped.
pub(crate) fn sanitized(text: &str) -> String {
    text.chars()
        .filter(|ch| matches!(ch, '\n' | '\t') || !ch.is_control())
        .collect()
}

/// A single table cell: the same rule, with line structure flattened so one
/// value cannot forge extra rows.
pub(crate) fn one_line(text: &str) -> String {
    sanitized(text).replace(['\n', '\t'], " ")
}

pub(crate) struct Paint {
    pub(crate) on: bool,
}

impl Paint {
    /// Every painted string goes through here: the data is sanitized before the
    /// colour is added, so a value cannot close the colour and drive the
    /// terminal.
    fn wrap(&self, code: &str, s: &str) -> String {
        let s = sanitized(s);
        if self.on {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s
        }
    }
    pub(crate) fn dim(&self, s: &str) -> String {
        self.wrap("2", s)
    }
    pub(crate) fn red(&self, s: &str) -> String {
        self.wrap("31", s)
    }
    pub(crate) fn amber(&self, s: &str) -> String {
        self.wrap("33", s)
    }
    pub(crate) fn ok(&self, s: &str) -> String {
        self.wrap("36", s)
    }
    pub(crate) fn bold(&self, s: &str) -> String {
        self.wrap("1", s)
    }
    /// Dim a whole line, including cells that carry their own colour. A cell's
    /// reset clears every attribute, dim included, so the attribute is re-opened
    /// after each one; wrapping alone left the rest of the row undimmed.
    ///
    /// Deliberately not sanitized: the input is already painted (and therefore
    /// already sanitized) cells, and stripping it again would remove the colours
    /// this exists to preserve.
    pub(crate) fn dim_line(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[2m{}\x1b[0m", s.replace("\x1b[0m", "\x1b[0m\x1b[2m"))
        } else {
            s.to_string()
        }
    }
}

pub(crate) fn lamp_for_state(state: InstallState, p: &Paint) -> String {
    match state {
        InstallState::Installed => p.ok("●"),
        InstallState::ConfigOnly => p.amber("◐"),
        InstallState::NotFound => p.dim("○"),
    }
}

/// The executable a given surface runs — for a macOS app, its bundle — or a dash
/// when it is not installed. A vendor can have one of each: a CLI binary on
/// `PATH` and a separate executable inside its app bundle.
pub(crate) fn surface_binary(
    agent: &atb_core::model::Agent,
    want: &[atb_core::model::Surface],
) -> String {
    agent
        .surfaces
        .iter()
        .find(|s| want.contains(&s.surface) && s.state == InstallState::Installed)
        .and_then(|s| s.binary.as_deref())
        .map(short_binary)
        .unwrap_or_else(|| "—".to_string())
}

/// The core's bundle rule: a macOS app's executable shows as the bundle. The
/// Agents page's `shortBinary` keeps the same rule.
pub(crate) fn short_binary(path: &str) -> String {
    atb_core::paths::short_binary(path)
}

/// Which surfaces are actually installed: `cli`, `desktop`, `cli+desktop`.
pub(crate) fn surface_label(agent: &atb_core::model::Agent) -> String {
    let installed: Vec<&str> = agent
        .surfaces
        .iter()
        .filter(|s| s.state == InstallState::Installed)
        .map(|s| s.surface.label())
        .collect();
    if installed.is_empty() {
        let configured: Vec<&str> = agent
            .surfaces
            .iter()
            .filter(|s| s.state == InstallState::ConfigOnly)
            .map(|s| s.surface.label())
            .collect();
        return if configured.is_empty() {
            "—".to_string()
        } else {
            format!("{}+config", configured.join("+"))
        };
    }
    installed.join("+")
}

pub(crate) fn severity_mark(s: Severity, p: &Paint) -> String {
    match s {
        Severity::Blocker => p.red(s.glyph()),
        Severity::Attention => p.amber(s.glyph()),
        Severity::Note => p.dim(s.glyph()),
    }
}

/// `muted` marks rows that are evidence rather than a current install — a
/// discontinued product whose configuration is still on disk. The dim covers the
/// whole line, and the caller also carries the word, because dim is no signal in
/// a terminal without colour.
pub(crate) fn table(rows: &[Vec<String>], header: &[&str], p: &Paint, muted: &[bool]) {
    for line in render_table(rows, header, p, muted) {
        println!("{line}");
    }
}

/// The SGR codes `Paint` emits. A table cell keeps exactly these escape
/// sequences and drops every other control character: the colour is the CLI's
/// own, added after the data was sanitized, while anything else in a cell is
/// data and must not reach the terminal.
const PAINT_CODES: [&str; 6] = ["2", "31", "33", "36", "1", "0"];

/// One table cell, ready to print: line structure flattened, control characters
/// dropped, but the escape sequences `Paint` itself emitted survive. A plain
/// `one_line` here would strip a painted cell's colour along with the data's
/// escapes, so only the known paint codes are kept.
fn cell(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('\x1b') {
        out.push_str(&one_line(&rest[..index]));
        rest = &rest[index..];
        let paint = rest.find('m').map(|end| end + 1).filter(|end| {
            rest[..*end]
                .strip_prefix("\x1b[")
                .and_then(|code| code.strip_suffix('m'))
                .is_some_and(|code| PAINT_CODES.contains(&code))
        });
        match paint {
            Some(end) => {
                out.push_str(&rest[..end]);
                rest = &rest[end..];
            }
            // Not a code `Paint` emits: the ESC is data. Drop only it, so the
            // rest of the value stays readable.
            None => rest = &rest[1..],
        }
    }
    out.push_str(&one_line(rest));
    out
}

pub(crate) fn render_table(
    rows: &[Vec<String>],
    header: &[&str],
    p: &Paint,
    muted: &[bool],
) -> Vec<String> {
    // Sanitize once: the widths and the printed line must agree on what a cell
    // is, or a control character counted here would shift every column after it.
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|row| row.iter().map(|c| cell(c)).collect())
        .collect();
    // A row may carry more cells than the header (a widened evidence column), so
    // the widths cover the widest of both rather than the header alone.
    let columns = rows
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(header.len());
    let mut widths = vec![0usize; columns];
    for (i, h) in header.iter().enumerate() {
        widths[i] = h.chars().count();
    }
    for row in &rows {
        for (i, c) in row.iter().enumerate() {
            widths[i] = widths[i].max(width_of(c));
        }
    }
    let line = |cells: &[String]| {
        cells
            .iter()
            .enumerate()
            .map(|(i, c)| pad(c, widths[i]))
            .collect::<Vec<_>>()
            .join("  ")
    };
    let header_cells: Vec<String> = header.iter().map(|h| p.dim(h)).collect();
    let mut lines = vec![line(&header_cells)];
    for (index, row) in rows.iter().enumerate() {
        let text = line(row);
        lines.push(if muted.get(index).copied().unwrap_or(false) {
            p.dim_line(&text)
        } else {
            text
        });
    }
    lines
}

/// A string with its ANSI sequences removed. Colour codes take no columns on
/// screen but are characters in the string, and counting them made a painted
/// cell's column wider than its heading — so every column right of the first
/// painted cell drifted.
pub(crate) fn visible(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(index) = rest.find('\x1b') {
        out.push_str(&rest[..index]);
        rest = &rest[index..];
        let end = rest.find('m').map(|i| i + 1).unwrap_or(rest.len());
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

pub(crate) fn width_of(s: &str) -> usize {
    visible(s).chars().count()
}

pub(crate) fn pad(s: &str, width: usize) -> String {
    let len = width_of(s);
    if len >= width {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(width - len))
    }
}

pub(crate) fn emit_json<T: serde::Serialize>(value: &T) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_default()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A macOS app names its bundle in both the CLI and the Agents page; a CLI
    /// binary and a Linux AppImage are one file already.
    #[test]
    fn a_bundle_binary_names_the_app() {
        assert_eq!(
            short_binary("/Applications/Augure.app/Contents/MacOS/Augure"),
            "/Applications/Augure.app"
        );
        assert_eq!(short_binary("~/.local/bin/agy"), "~/.local/bin/agy");
        assert_eq!(
            short_binary("/home/u/Applications/OpenCode.AppImage"),
            "/home/u/Applications/OpenCode.AppImage"
        );
    }

    /// A row with more cells than the header renders every cell; sizing the
    /// widths from the header alone used to index past the end.
    #[test]
    fn a_row_wider_than_the_header_renders_its_last_cell() {
        let p = Paint { on: false };
        let rows = vec![vec!["a".into(), "b".into(), "c".into()]];
        let lines = render_table(&rows, &["one", "two"], &p, &[false]);
        assert!(lines[1].contains('c'), "{lines:?}");
    }

    #[test]
    fn colour_codes_do_not_widen_a_cell() {
        assert_eq!(width_of("\x1b[36m●\x1b[0m"), 1);
        assert_eq!(pad("\x1b[36m●\x1b[0m", 3), "\x1b[36m●\x1b[0m  ");
    }

    #[test]
    fn painted_rows_line_up_with_the_header() {
        let p = Paint { on: true };
        let rows = vec![
            vec![p.ok("●"), "Kilo".to_string(), p.amber("5 +12")],
            vec![
                p.dim("○"),
                "A much longer agent name".to_string(),
                "0".to_string(),
            ],
        ];
        let lines = render_table(&rows, &["", "agent", "skills"], &p, &[false, true]);
        let plain: Vec<String> = lines.iter().map(|line| visible(line)).collect();
        let width = plain[0].chars().count();
        assert!(
            plain.iter().all(|line| line.chars().count() == width),
            "lines differ in length: {plain:?}"
        );
        // Columns, not byte offsets: the lamp glyphs are multi-byte.
        let col = |line: &str, needle: &str| {
            line[..line.find(needle).expect("cell present")]
                .chars()
                .count()
        };
        let name = col(&plain[0], "agent");
        assert_eq!(col(&plain[1], "Kilo"), name);
        assert_eq!(col(&plain[2], "A much longer agent name"), name);
        let skills = col(&plain[0], "skills");
        assert_eq!(col(&plain[1], "5 +12"), skills);
        assert_eq!(col(&plain[2], "0"), skills);
    }

    /// A value from a config file must not drive the terminal from inside a
    /// table: ESC (OSC 52, title changes) and BEL are dropped, the printable
    /// text stays, and a newline cannot forge a second row.
    #[test]
    fn a_table_cell_cannot_drive_the_terminal() {
        let rows = vec![vec![
            "evil\x1b]52;c;Zm9v\x07name\nsecond".to_string(),
            "ok".to_string(),
        ]];
        let lines = render_table(&rows, &["a", "b"], &Paint { on: false }, &[]);
        let joined = lines.join("\n");
        assert!(!joined.contains('\x1b'), "{joined:?}");
        assert!(!joined.contains('\x07'), "{joined:?}");
        assert!(joined.contains("evil]52;c;Zm9vname second"), "{joined:?}");
    }

    /// The colour `Paint` adds is the CLI's own and survives; the escape a data
    /// value carries does not.
    #[test]
    fn paint_keeps_its_own_colour_but_not_the_data_controls() {
        let painted = Paint { on: true }.dim("a\x1b[31mb");
        assert!(painted.starts_with("\x1b[2m"));
        assert!(!painted.contains("a\x1b[31m"));
    }

    /// Sanitizing a table cell must not take the colour `Paint` added with it:
    /// a painted cell still carries its own ANSI after rendering.
    #[test]
    fn a_table_keeps_the_colour_paint_added() {
        let p = Paint { on: true };
        let rows = vec![vec![p.ok("●"), "name".to_string()]];
        let lines = render_table(&rows, &["", "name"], &p, &[]);
        assert!(lines[1].contains("\x1b[36m●\x1b[0m"), "{:?}", lines[1]);
    }

    /// ESC and OSC are dropped; line structure survives `sanitized` and is
    /// flattened by `one_line`.
    #[test]
    fn control_sequences_do_not_reach_the_terminal() {
        let hostile = "a\u{1b}]52;c;ZXZpbA==\u{7}b\nc";
        assert_eq!(sanitized(hostile), "a]52;c;ZXZpbA==b\nc");
        assert_eq!(one_line(hostile), "a]52;c;ZXZpbA==b c");
    }
}
