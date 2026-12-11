//! Rendering for the CLI: colours, table columns and the JSON envelope.
//!
//! Presentation only — every fact it prints is computed in `atb-core`.

use atb_core::model::{InstallState, Severity};

pub(crate) struct Paint {
    pub(crate) on: bool,
}

impl Paint {
    pub(crate) fn dim(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[2m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    pub(crate) fn red(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[31m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    pub(crate) fn amber(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[33m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    pub(crate) fn ok(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[36m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    pub(crate) fn bold(&self, s: &str) -> String {
        if self.on {
            format!("\x1b[1m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    /// Dim a whole line, including cells that carry their own colour. A cell's
    /// reset clears every attribute, dim included, so the attribute is re-opened
    /// after each one; wrapping alone left the rest of the row undimmed.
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

/// A binary inside a macOS app bundle is the app: the executable within it is
/// an implementation detail, and the bundle is what was installed. The Agents
/// page's `shortBinary` keeps the same rule.
pub(crate) fn short_binary(path: &str) -> String {
    match path.split_once(".app/") {
        Some((bundle, _)) => format!("{bundle}.app"),
        None => path.to_string(),
    }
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

pub(crate) fn state_word(state: InstallState) -> &'static str {
    match state {
        InstallState::Installed => "installed",
        InstallState::ConfigOnly => "config only",
        InstallState::NotFound => "not found",
    }
}

pub(crate) fn severity_mark(s: Severity, p: &Paint) -> String {
    match s {
        Severity::Blocker => p.red("✕"),
        Severity::Attention => p.amber("⚠"),
        Severity::Note => p.dim("○"),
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

pub(crate) fn render_table(
    rows: &[Vec<String>],
    header: &[&str],
    p: &Paint,
    muted: &[bool],
) -> Vec<String> {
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
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(width_of(cell));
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
}
