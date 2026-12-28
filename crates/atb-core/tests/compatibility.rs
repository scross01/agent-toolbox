//! The compatibility matrix contract: `docs/compatibility.md` lists every
//! built-in agent exactly once, inside its delimiters.
//!
//! Only the bounded table is parsed, so an overlay example or other Markdown
//! table outside the delimiters cannot change the registry comparison.

use atb_core::registry::HARNESSES;
use std::collections::{BTreeMap, BTreeSet};

const START: &str = "<!-- agents:start -->";
const END: &str = "<!-- agents:end -->";
const HEADER: [&str; 9] = [
    "ID",
    "Platforms",
    "MCP",
    "Skills",
    "Providers",
    "Plugins",
    "Hooks",
    "Editability",
    "Evidence",
];

#[derive(Debug)]
struct Row {
    id: String,
    cells: Vec<String>,
}

fn doc_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/compatibility.md")
}

fn doc_text() -> String {
    std::fs::read_to_string(doc_path()).expect("docs/compatibility.md")
}

fn cells(line: &str) -> Result<Vec<String>, String> {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') || !trimmed.ends_with('|') {
        return Err(format!(
            "table row must start and end with a pipe: {trimmed}"
        ));
    }
    let parsed: Vec<String> = trimmed[1..trimmed.len() - 1]
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect();
    if parsed.len() != HEADER.len() {
        return Err(format!(
            "expected {} cells, found {} in row: {trimmed}",
            HEADER.len(),
            parsed.len()
        ));
    }
    if let Some(empty) = parsed.iter().find(|cell| cell.is_empty()) {
        let index = parsed
            .iter()
            .position(|cell| cell == empty)
            .unwrap_or_default();
        return Err(format!(
            "empty cell in column {} of row: {trimmed}",
            HEADER.get(index).copied().unwrap_or("?")
        ));
    }
    Ok(parsed)
}

fn parse_bounded_table(markdown: &str) -> Result<Vec<Row>, String> {
    let lines: Vec<&str> = markdown.lines().collect();
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.trim() == START)
        .map(|(index, _)| index)
        .collect();
    let ends: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.trim() == END)
        .map(|(index, _)| index)
        .collect();
    if starts.len() != 1 {
        return Err(format!("expected one {START}, found {}", starts.len()));
    }
    if ends.len() != 1 {
        return Err(format!("expected one {END}, found {}", ends.len()));
    }
    if starts[0] >= ends[0] {
        return Err(format!("{START} must come before {END}"));
    }

    let bounded: Vec<&str> = lines[starts[0] + 1..ends[0]]
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect();
    if bounded.len() < 3 {
        return Err("bounded table needs a header, separator and at least one row".into());
    }
    let header = cells(bounded[0])?;
    if header.iter().map(String::as_str).ne(HEADER) {
        return Err(format!(
            "unexpected header {:?}, expected {:?}",
            header, HEADER
        ));
    }
    let separator = cells(bounded[1])?;
    for cell in &separator {
        if !cell.chars().all(|c| matches!(c, '-' | ':' | ' ')) || !cell.contains('-') {
            return Err(format!("malformed table separator cell `{cell}`"));
        }
    }

    let mut ids = BTreeSet::new();
    let mut rows = Vec::new();
    for line in bounded.iter().skip(2) {
        if !line.starts_with('|') {
            return Err(format!("unexpected text inside the bounded table: {line}"));
        }
        let values = cells(line)?;
        let id = values[0].clone();
        if !ids.insert(id.clone()) {
            return Err(format!("duplicate agent id `{id}`"));
        }
        rows.push(Row { id, cells: values });
    }
    Ok(rows)
}

fn verify_against_registry(markdown: &str) -> Result<Vec<Row>, String> {
    let rows = parse_bounded_table(markdown)?;
    let actual: BTreeSet<&str> = rows.iter().map(|row| row.id.as_str()).collect();
    let expected: BTreeSet<&str> = HARNESSES.iter().map(|agent| agent.id).collect();
    let missing: Vec<&str> = expected.difference(&actual).copied().collect();
    if !missing.is_empty() {
        return Err(format!("missing agent id(s): {missing:?}"));
    }
    let extra: Vec<&str> = actual.difference(&expected).copied().collect();
    if !extra.is_empty() {
        return Err(format!("extra agent id(s) not in HARNESSES: {extra:?}"));
    }
    Ok(rows)
}

fn row_line<'a>(markdown: &'a str, id: &str) -> &'a str {
    markdown
        .lines()
        .find(|line| {
            line.trim_start()
                .strip_prefix('|')
                .map(|rest| rest.trim_start().starts_with(&format!("{id} |")))
                .unwrap_or(false)
        })
        .unwrap_or_else(|| panic!("row for {id}"))
}

#[test]
fn the_documented_table_matches_the_registry() {
    let markdown = doc_text();
    assert_eq!(
        markdown.lines().filter(|line| line.trim() == START).count(),
        1,
        "the document must contain exactly one start delimiter"
    );
    assert_eq!(
        markdown.lines().filter(|line| line.trim() == END).count(),
        1,
        "the document must contain exactly one end delimiter"
    );
    let rows = verify_against_registry(&markdown).expect("documented table matches HARNESSES");
    assert_eq!(rows.len(), HARNESSES.len());
    assert!(
        rows.iter()
            .all(|row| row.cells.len() == HEADER.len() && row.cells.iter().all(|c| !c.is_empty()))
    );
}

#[test]
fn a_missing_row_is_rejected() {
    let real = doc_text();
    let id = HARNESSES[0].id;
    let missing = real
        .lines()
        .filter(|line| *line != row_line(&real, id))
        .collect::<Vec<_>>()
        .join("\n");
    let error = verify_against_registry(&missing).expect_err("missing row must fail");
    assert!(error.contains("missing agent id"), "{error}");
    assert!(error.contains(id), "{error}");
}

#[test]
fn a_duplicate_row_is_rejected() {
    let real = doc_text();
    let id = HARNESSES[0].id;
    let duplicate = real.replace(
        "<!-- agents:end -->",
        &format!("{}\n<!-- agents:end -->", row_line(&real, id)),
    );
    let error = verify_against_registry(&duplicate).expect_err("duplicate row must fail");
    assert!(error.contains("duplicate agent id"), "{error}");
    assert!(error.contains(id), "{error}");
}

#[test]
fn an_extra_row_is_rejected() {
    let real = doc_text();
    let extra = real.replace(
        "<!-- agents:end -->",
        "| overlay-agent | macOS, Linux, Windows | none | none | none | none | none | none | [mcps](mcps.md) |\n<!-- agents:end -->",
    );
    let error = verify_against_registry(&extra).expect_err("extra row must fail");
    assert!(error.contains("extra agent id"), "{error}");
    assert!(error.contains("overlay-agent"), "{error}");
}

#[test]
fn a_malformed_row_is_rejected() {
    let real = doc_text();
    let id = HARNESSES[0].id;
    let original = row_line(&real, id);
    let malformed =
        format!("| {id} | macOS, Linux, Windows | none | none | none | none | none | none |");
    let text = real.replace(original, &malformed);
    let error = verify_against_registry(&text).expect_err("malformed row must fail");
    assert!(error.contains("expected 9 cells"), "{error}");
}

#[test]
fn an_overlay_example_outside_the_delimiters_is_ignored() {
    let real = doc_text();
    let outside = format!(
        "{real}\n\n| overlay-agent | macOS | none | none | none | none | none | none | example |\n"
    );
    let rows = verify_against_registry(&outside).expect("outside tables are ignored");
    assert_eq!(rows.len(), HARNESSES.len());
    assert!(rows.iter().all(|row| row.id != "overlay-agent"));
}

#[test]
fn relative_link_targets_exist() {
    let docs_dir = doc_path().parent().expect("docs dir").to_path_buf();
    let markdown = doc_text();
    let mut checked = 0;
    for (index, _) in markdown.match_indices("](") {
        let rest = &markdown[index + 2..];
        let Some(close) = rest.find(')') else {
            continue;
        };
        let target = &rest[..close];
        if target.starts_with("http://")
            || target.starts_with("https://")
            || target.starts_with('#')
            || target.starts_with("mailto:")
        {
            continue;
        }
        let without_fragment = target.split('#').next().unwrap_or(target);
        let path = docs_dir.join(without_fragment);
        assert!(
            path.exists(),
            "relative link target `{target}` does not exist at {}",
            path.display()
        );
        checked += 1;
    }
    assert!(
        checked >= 5,
        "expected relative evidence links, checked {checked}"
    );
}

#[test]
fn samples_agree_with_the_named_sources() {
    let rows = parse_bounded_table(&doc_text()).expect("table parses");
    let by_id: BTreeMap<&str, &Row> = rows.iter().map(|row| (row.id.as_str(), row)).collect();

    let shared_hub = by_id.get("zed").expect("zed row");
    assert_eq!(shared_hub.cells[3], "supported");
    let skills_doc = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/skills.md"),
    )
    .expect("docs/skills.md");
    assert!(skills_doc.contains("~/.agents/skills"));

    let database = by_id.get("cherry").expect("cherry row");
    assert_eq!(database.cells[2], "supported");
    assert_eq!(database.cells[7], "read-only");
    let mcps_doc = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/mcps.md"),
    )
    .expect("docs/mcps.md");
    assert!(mcps_doc.contains("cherrystudio.sqlite"));

    let opaque = by_id.get("raycast").expect("raycast row");
    assert_eq!(opaque.cells[2], "opaque");
    assert_eq!(opaque.cells[7], "read-only");
    assert!(mcps_doc.contains("main.db"));

    let poolside = by_id.get("poolside").expect("poolside row");
    assert_eq!(poolside.cells[2], "supported");
    assert_eq!(poolside.cells[7], "read-only");
}
