//! Comment-preserving JSON / JSONC reading and editing.
//!
//! Rewriting a user's commented `opencode.json` through a plain parser is data
//! loss, so reads strip comments for parsing while edits are textual splices into
//! the original source. Every edit is re-parsed before it is offered.

#[derive(Debug)]
pub enum EditError {
    NotFound(String),
    Malformed(String),
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EditError::NotFound(k) => write!(f, "key not found: {k}"),
            EditError::Malformed(m) => write!(f, "malformed json: {m}"),
        }
    }
}

impl std::error::Error for EditError {}

/// Replace comments and trailing commas so `serde_json` accepts the document.
pub fn strip_comments(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let end = string_end(b, i).unwrap_or(b.len() - 1);
                out.push_str(&src[i..=end.min(b.len() - 1)]);
                i = end + 1;
            }
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < b.len() && b[i + 1] == b'*' => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(b.len());
                out.push(' ');
            }
            other => {
                out.push(other as char);
                i += 1;
            }
        }
    }
    out
}

/// Remove trailing commas before `}` and `]`, which JSONC permits.
pub fn strip_trailing_commas(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'"' {
            if let Some(end) = string_end(b, i) {
                out.push_str(&src[i..=end.min(b.len() - 1)]);
                i = end + 1;
                continue;
            }
        }
        if b[i] == b',' {
            let mut j = i + 1;
            while j < b.len() && matches!(b[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            }
            if j < b.len() && (b[j] == b'}' || b[j] == b']') {
                i += 1;
                continue;
            }
        }
        out.push(b[i] as char);
        i += 1;
    }
    out
}

fn string_end(b: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    let mut escaped = false;
    while i < b.len() {
        if escaped {
            escaped = false;
        } else if b[i] == b'\\' {
            escaped = true;
        } else if b[i] == b'"' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn skip_ws_comments(b: &[u8], mut i: usize) -> usize {
    // A UTF-8 BOM is not JSON, but editors write it; skip it only at offset 0
    // so every other offset stays on its original byte.
    if i == 0 && b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        i = 3;
    }
    loop {
        while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        }
        if i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'/' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
            continue;
        }
        return i;
    }
}

/// Span of the document's root object.
fn root_span(src: &str) -> Option<(usize, usize)> {
    let b = src.as_bytes();
    let start = skip_ws_comments(b, 0);
    if start >= b.len() || b[start] != b'{' {
        return None;
    }
    value_bounds(b, start)
}

/// Span of the value a key names, walking from the root object. The registry
/// gives nested keys as dotted paths (`mcp.servers`), the same form the readers
/// follow with `dotted_get`.
fn value_span(src: &str, key: &str) -> Option<(usize, usize)> {
    let mut parts = key.split('.');
    let (start, end) = root_span(src)?;
    let mut span = member_span(src, start, end, parts.next()?).map(|(_, s, e)| (s, e))?;
    for part in parts {
        let (_, start, end) = member_span(src, span.0, span.1, part)?;
        span = (start, end);
    }
    Some(span)
}

/// Byte bounds of a JSON value starting at `i` (inclusive start, exclusive end).
fn value_bounds(b: &[u8], i: usize) -> Option<(usize, usize)> {
    if i >= b.len() {
        return None;
    }
    match b[i] {
        b'{' | b'[' => {
            let close = if b[i] == b'{' { b'}' } else { b']' };
            let mut depth = 0usize;
            let mut j = i;
            while j < b.len() {
                match b[j] {
                    b'"' => {
                        j = string_end(b, j)?;
                    }
                    c if c == b[i] => depth += 1,
                    c if c == close => {
                        depth -= 1;
                        if depth == 0 {
                            return Some((i, j + 1));
                        }
                    }
                    _ => {
                        if j + 1 < b.len() && b[j] == b'/' && b[j + 1] == b'*' {
                            // A block comment is layout too: a `}` inside it
                            // does not close the object being spanned.
                            j += 2;
                            while j + 1 < b.len() && !(b[j] == b'*' && b[j + 1] == b'/') {
                                j += 1;
                            }
                            j = (j + 2).min(b.len());
                            continue;
                        }
                        if j + 1 < b.len() && b[j] == b'/' && b[j + 1] == b'/' {
                            while j < b.len() && b[j] != b'\n' {
                                j += 1;
                            }
                            continue;
                        }
                    }
                }
                j += 1;
            }
            None
        }
        b'"' => {
            let end = string_end(b, i)?;
            Some((i, end + 1))
        }
        _ => {
            let mut j = i;
            while j < b.len() && !matches!(b[j], b',' | b'}' | b']') {
                j += 1;
            }
            // The trailing space before the delimiter belongs to the layout,
            // not the scalar: a splice must leave it in place.
            while j > i && matches!(b[j - 1], b' ' | b'\t' | b'\r' | b'\n') {
                j -= 1;
            }
            Some((i, j))
        }
    }
}

/// Insert or replace `member` inside the object `name` that sits under the root
/// key `key`. Only that member's text changes: every other byte, comment and
/// line break stays as it was, so a toggle shows a one-line diff.
pub fn upsert_nested_member(
    src: &str,
    key: &str,
    name: &str,
    member: &str,
    value_json: &str,
) -> Result<String, EditError> {
    let (start, end) = value_span(src, key).ok_or_else(|| EditError::NotFound(key.into()))?;
    let (_, value_start, value_end) = member_span(src, start, end, name)
        .ok_or_else(|| EditError::NotFound(format!("{key}.{name}")))?;
    if !src[value_start..].starts_with('{') {
        return Err(EditError::Malformed(format!(
            "{key}.{name} is not an object"
        )));
    }

    let body = &src[value_start + 1..value_end - 1];
    // Follow the spacing the object already uses, so a compact entry stays
    // compact and a spaced one keeps its space after the colon.
    let colon = if body.trim().is_empty() || body.contains("\": ") {
        ": "
    } else {
        ":"
    };
    let text = format!(
        "{}{colon}{value_json}",
        serde_json::to_string(member).unwrap()
    );

    if let Some((ms, _, me)) = member_span(src, value_start, value_end, member) {
        let mut out = String::with_capacity(src.len() + text.len());
        out.push_str(&src[..ms]);
        out.push_str(&text);
        out.push_str(&src[me..]);
        reparse_jsonc(&out)?;
        return Ok(out);
    }

    // Add the member beside the last one, after any comma that is already
    // there. A comment after that member then keeps its own line instead of
    // swallowing the new comma.
    let last = last_value_end(src, value_start, value_end);
    let (splice, needs_comma) = match last {
        Some(ve) => {
            let b = src.as_bytes();
            let after = skip_ws_comments(b, ve);
            if after < value_end - 1 && b[after] == b',' {
                (after + 1, false)
            } else {
                (ve, true)
            }
        }
        None => (value_start + 1, false),
    };

    let mut insertion = String::with_capacity(text.len() + 16);
    if body.contains('\n') {
        let line = src[..splice].rfind('\n').map_or(0, |p| p + 1);
        let indent = if last.is_some() {
            leading_ws(src, line)
        } else {
            format!("{}  ", leading_ws(src, line))
        };
        if needs_comma {
            insertion.push(',');
        }
        insertion.push_str(if src.contains("\r\n") { "\r\n" } else { "\n" });
        insertion.push_str(&indent);
        insertion.push_str(&text);
    } else {
        if needs_comma {
            insertion.push_str(if body.contains(", ") { ", " } else { "," });
        } else if last.is_some() {
            insertion.push(' ');
        }
        insertion.push_str(&text);
    }

    let mut out = String::with_capacity(src.len() + insertion.len());
    out.push_str(&src[..splice]);
    out.push_str(&insertion);
    out.push_str(&src[splice..]);
    reparse_jsonc(&out)?;
    Ok(out)
}

/// Remove `name`'s member from the object under the root key `key`, with the
/// comma and line break that separated it. The other members, their comments
/// and their indentation stay byte for byte, so the diff is the removal alone.
pub fn remove_nested_member(src: &str, key: &str, name: &str) -> Result<String, EditError> {
    let (start, end) = value_span(src, key).ok_or_else(|| EditError::NotFound(key.into()))?;
    let (key_start, _, value_end) = member_span(src, start, end, name)
        .ok_or_else(|| EditError::NotFound(format!("{key}.{name}")))?;

    let b = src.as_bytes();
    let after = skip_ws(b, value_end);
    let comma = after < end - 1 && b[after] == b',';
    let next = if comma { skip_ws(b, after + 1) } else { after };
    let followed = comma && next < end - 1 && b[next] == b'"';
    let (splice_start, splice_end) = if followed {
        // Another member follows: drop the comma too, and let it take this
        // one's line and indentation.
        (key_start, skip_ws(b, after + 1))
    } else {
        // Nothing follows: the separator is the comma before this member, a
        // trailing comma after it, or neither.
        let before = src[..key_start].trim_end();
        let line = line_start(src, key_start);
        let start = match before.strip_suffix(',') {
            Some(rest) => rest.len(),
            // Alone on its line: take the line with it, so no blank line is
            // left behind.
            None if src[line..key_start].trim().is_empty() => line,
            None => key_start,
        };
        let end = if comma {
            line_break_end(src, after + 1)
        } else if start == line {
            line_break_end(src, value_end)
        } else {
            value_end
        };
        (start, end)
    };

    let mut out = String::with_capacity(src.len());
    out.push_str(&src[..splice_start]);
    out.push_str(&src[splice_end..]);
    reparse_jsonc(&out)?;
    Ok(out)
}

/// One member of the object `[start, end)` at or after `i`: key start, key
/// end, value start, value end, and the index the next member starts at (past
/// the comma, when one follows). `None` once the members run out.
fn member_at(src: &str, i: usize, end: usize) -> Option<(usize, usize, usize, usize, usize)> {
    let b = src.as_bytes();
    let key_start = skip_ws_comments(b, i);
    if key_start >= end.saturating_sub(1) || b[key_start] != b'"' {
        return None;
    }
    let key_end = string_end(b, key_start)?;
    let mut colon = skip_ws_comments(b, key_end + 1);
    if colon >= end || b[colon] != b':' {
        return None;
    }
    colon = skip_ws_comments(b, colon + 1);
    let (value_start, value_end) = value_bounds(b, colon)?;
    let next = skip_ws_comments(b, value_end);
    let next = if next < end && b[next] == b',' {
        next + 1
    } else {
        value_end
    };
    Some((key_start, key_end, value_start, value_end, next))
}

/// Spans of `name`'s member inside the object `[start, end)`: key start, value
/// start and value end.
fn member_span(src: &str, start: usize, end: usize, name: &str) -> Option<(usize, usize, usize)> {
    let mut i = start + 1;
    while let Some((key_start, key_end, value_start, value_end, next)) = member_at(src, i, end) {
        if &src[key_start + 1..key_end] == name {
            return Some((key_start, value_start, value_end));
        }
        i = next;
    }
    None
}

/// End of the last value in the object `[start, end)`, or `None` when empty.
fn last_value_end(src: &str, start: usize, end: usize) -> Option<usize> {
    let mut i = start + 1;
    let mut last = None;
    while let Some((_, _, _, value_end, next)) = member_at(src, i, end) {
        last = Some(value_end);
        i = next;
    }
    last
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && (b[i] as char).is_whitespace() {
        i += 1;
    }
    i
}

fn line_start(src: &str, offset: usize) -> usize {
    src[..offset].rfind('\n').map_or(0, |p| p + 1)
}

/// End of the line break after `i`, or `i` when the value shares its line with
/// what follows (a comment, another member).
fn line_break_end(src: &str, i: usize) -> usize {
    let b = src.as_bytes();
    let mut j = i;
    while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
        j += 1;
    }
    if b[j..].starts_with(b"\r\n") {
        j + 2
    } else if j < b.len() && b[j] == b'\n' {
        j + 1
    } else {
        i
    }
}

fn leading_ws(src: &str, line_start: usize) -> String {
    src[line_start..]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

/// A leading BOM is not JSON syntax, but editors write it. Stripped for
/// validation only, never from a spliced source (offsets are original bytes).
fn without_bom(src: &str) -> &str {
    src.strip_prefix('\u{feff}').unwrap_or(src)
}

fn reparse(text: &str) -> Result<(), EditError> {
    serde_json::from_str::<serde_json::Value>(without_bom(text))
        .map(|_| ())
        .map_err(|e| EditError::Malformed(e.to_string()))
}

/// Validate an edited JSONC document. The BOM goes first: the byte-wise comment
/// pass would otherwise mangle it into three characters.
fn reparse_jsonc(text: &str) -> Result<(), EditError> {
    reparse(&strip_trailing_commas(&strip_comments(without_bom(text))))
}

pub fn parse_jsonc(src: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(&strip_trailing_commas(&strip_comments(without_bom(src))))
        .map_err(|e| e.to_string())
}

/// Follow a dotted key into a parsed document. A missing key is `Ok(None)` —
/// the file has no opinion — while a hop through something that is not an
/// object is an error, so a malformed setting reads as unknown and never as
/// "nothing disabled". One walker for JSON, JSONC and YAML alike.
pub(crate) fn dotted_get<'a>(
    value: &'a serde_json::Value,
    key: &str,
) -> Result<Option<&'a serde_json::Value>, String> {
    let mut current = value;
    for part in key.split('.') {
        let Some(map) = current.as_object() else {
            return Err(format!("`{key}` is not under a mapping"));
        };
        match map.get(part) {
            Some(next) => current = next,
            None => return Ok(None),
        }
    }
    Ok(Some(current))
}

/// Approximate the line a byte offset falls on, for provenance.
pub fn line_of(src: &str, offset: usize) -> Option<u32> {
    if offset > src.len() {
        return None;
    }
    Some(src[..offset].bytes().filter(|b| *b == b'\n').count() as u32 + 1)
}

/// The offset of the shallowest key named `name` (its opening quote),
/// skipping strings that are values and text inside comments: a description
/// that mentions the name is not a key, and a nested `env` entry with the same
/// name cannot point a row at another server. The first key at the smallest
/// depth wins; `None` when no key has it.
pub fn key_offset(src: &str, name: &str) -> Option<usize> {
    let b = src.as_bytes();
    let mut depth = 0usize;
    // (depth, offset) of the best match so far: shallower always wins, a tie
    // keeps the earlier key.
    let mut best: Option<(usize, usize)> = None;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let end = string_end(b, i)?;
                let after = skip_ws_comments(b, end + 1);
                if &src[i + 1..end] == name
                    && b.get(after) == Some(&b':')
                    && best.is_none_or(|(best_depth, _)| depth < best_depth)
                {
                    best = Some((depth, i));
                }
                i = end + 1;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(b.len());
            }
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            _ => i += 1,
        }
    }
    best.map(|(_, offset)| offset)
}

/// The extent of the value whose key starts at `offset` (the key's opening
/// quote): from the key itself to the matching close of its value. A panel
/// quotes one declaration exactly with it instead of a window around its line.
/// `None` when the text there is not a key with a value.
pub fn value_span_at(src: &str, offset: usize) -> Option<std::ops::Range<usize>> {
    let b = src.as_bytes();
    if b.get(offset) != Some(&b'"') {
        return None;
    }
    let key_end = string_end(b, offset)?;
    let mut i = skip_ws_comments(b, key_end + 1);
    if b.get(i) != Some(&b':') {
        return None;
    }
    i = skip_ws_comments(b, i + 1);
    let (_, end) = value_bounds(b, i)?;
    Some(offset..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A trailing comma followed by a comment is valid JSONC: the comment is
    /// removed first, then the comma before the closing bracket.
    #[test]
    fn a_trailing_comma_before_a_comment_parses() {
        assert_eq!(
            parse_jsonc("{\"a\": 1, // note\n}").unwrap(),
            serde_json::json!({ "a": 1 })
        );
        assert_eq!(
            parse_jsonc("[1, /* note */ ]").unwrap(),
            serde_json::json!([1])
        );
    }

    /// A BOM is not JSON syntax, but editors write it; the parse ignores it and
    /// an edit keeps it (offsets stay on the original bytes).
    #[test]
    fn a_bom_before_a_config_is_ignored() {
        assert_eq!(
            parse_jsonc("\u{feff}{\"a\": 1}").unwrap(),
            serde_json::json!({ "a": 1 })
        );
        let edited = upsert_nested_member("\u{feff}{\"mcp\": {\"s\": {}}}", "mcp", "s", "url", "1")
            .expect("a BOM file is editable");
        assert!(edited.starts_with('\u{feff}'), "{edited}");
        assert!(edited.contains("\"url\": 1"), "{edited}");
    }

    /// Trimming only ASCII whitespace keeps every offset on a character
    /// boundary: a value ending in a multi-byte space is never sliced in half.
    #[test]
    fn a_value_ending_in_multibyte_space_is_not_split() {
        // The assertion is that this returns (Ok or a refusal) instead of
        // panicking on a byte inside a multi-byte character.
        let _ = remove_nested_member("{\"mcp\": {\"s\": {\"url\": 1\u{a0}}}}", "mcp", "s");
    }

    #[test]
    fn a_dotted_key_walks_objects() {
        let value = serde_json::json!({ "a": { "b": 1 } });
        assert_eq!(
            dotted_get(&value, "a.b").unwrap(),
            Some(&serde_json::json!(1))
        );
        assert_eq!(dotted_get(&value, "a.x").unwrap(), None);
        assert_eq!(dotted_get(&value, "x.b").unwrap(), None);
    }

    /// A hop through something that is not an object is unknown, not "nothing
    /// there": the same answer for every format that walks a dotted key.
    #[test]
    fn a_dotted_key_through_a_scalar_is_an_error() {
        let value = serde_json::json!({ "a": 5 });
        let error = dotted_get(&value, "a.b").unwrap_err();
        assert_eq!(error, "`a.b` is not under a mapping");
    }

    /// One declaration's extent: the key and its whole value, no window. A
    /// comment or a string that contains a brace must not end it early.
    #[test]
    fn a_value_span_covers_one_declaration() {
        let src =
            "{\n  // { not a brace\n  \"s\": { \"command\": \"x}\", \"n\": 1 },\n  \"t\": {}\n}\n";
        let at = src.find("\"s\"").unwrap();
        let span = value_span_at(src, at).unwrap();
        assert_eq!(&src[span], "\"s\": { \"command\": \"x}\", \"n\": 1 }");
    }

    #[test]
    fn a_value_span_needs_a_key_and_a_value() {
        let src = "{\"s\": 5}";
        let span = value_span_at(src, 1).unwrap();
        assert_eq!(&src[span], "\"s\": 5");
        assert_eq!(value_span_at(src, src.len()), None);
    }

    /// A name in a comment or in another key's value is not the key.
    #[test]
    fn a_key_offset_skips_mentions() {
        let src = "{\n  // \"s\": not this one\n  \"note\": \"s\",\n  \"s\": {}\n}\n";
        let at = key_offset(src, "s").unwrap();
        assert_eq!(&src[at..at + 3], "\"s\"");
        assert_eq!(key_offset(src, "missing"), None);
    }

    /// A server's own key is shallower than a same-named key inside another
    /// server's `env`, so the row quotes its own declaration.
    #[test]
    fn a_nested_same_name_key_cannot_win() {
        let src = r#"{"mcpServers":{"other":{"env":{"github":"x"}},"github":{"command":"gh"}}}"#;
        let offset = key_offset(src, "github").expect("found");
        let span = value_span_at(src, offset).expect("a value");
        let quoted = &src[span];
        assert!(quoted.contains("\"command\""), "{quoted}");
    }

    /// Two matches at the same depth keep the first one.
    #[test]
    fn an_equal_depth_match_keeps_the_first() {
        let src = r#"[{"github":{"command":"first"}},{"github":{"command":"second"}}]"#;
        let offset = key_offset(src, "github").expect("found");
        assert_eq!(offset, src.find("\"github\"").expect("the first key"));
    }

    const DOC: &str = r#"{
  // hand-maintained, keep this comment
  "theme": "dark",
  "mcp": {
    "context7": { "type": "remote", "url": "https://x" }
  }
}"#;

    #[test]
    fn stripping_keeps_urls() {
        let parsed = parse_jsonc(DOC).unwrap();
        assert_eq!(parsed["mcp"]["context7"]["url"], "https://x");
    }

    /// The shape `claude.json` uses: one server per pretty-printed block.
    const CLAUDE: &str = r#"{
  "mcpServers": {
    "solidcraft": {
      "args": [
        "mcp"
      ],
      "command": "/Applications/SolidCraft.app/Contents/MacOS/solidcraft-cli",
      "type": "stdio"
    },
    "other": {
      "command": "other-cli"
    }
  }
}"#;

    #[test]
    fn nested_insert_adds_one_line_and_keeps_the_block() {
        let out =
            upsert_nested_member(CLAUDE, "mcpServers", "solidcraft", "enabled", "false").unwrap();
        assert_eq!(
            out,
            CLAUDE.replace(
                "      \"type\": \"stdio\"\n",
                "      \"type\": \"stdio\",\n      \"enabled\": false\n"
            )
        );
    }

    #[test]
    fn nested_replace_changes_only_the_value() {
        let disabled = CLAUDE.replace(
            "\"type\": \"stdio\"",
            "\"type\": \"stdio\",\n      \"enabled\": true",
        );
        let out = upsert_nested_member(&disabled, "mcpServers", "solidcraft", "enabled", "false")
            .unwrap();
        assert_eq!(
            out,
            disabled.replace("\"enabled\": true", "\"enabled\": false")
        );
    }

    #[test]
    fn nested_insert_keeps_a_comment_and_a_compact_object_compact() {
        let out = upsert_nested_member(DOC, "mcp", "context7", "enabled", "false").unwrap();
        assert!(out.contains("// hand-maintained, keep this comment"));
        assert!(
            out.contains(r#""url": "https://x", "enabled": false"#),
            "{out}"
        );
        assert_eq!(
            parse_jsonc(&out).unwrap()["mcp"]["context7"]["enabled"],
            false
        );
    }

    #[test]
    fn nested_insert_does_not_double_a_trailing_comma() {
        let doc = "{\n  \"mcp\": {\n    \"a\": {\n      \"type\": \"stdio\",\n    },\n  },\n}";
        let out = upsert_nested_member(doc, "mcp", "a", "enabled", "false").unwrap();
        assert!(
            out.contains("\"type\": \"stdio\",\n      \"enabled\": false\n"),
            "{out}"
        );
        assert!(parse_jsonc(&out).is_ok());
    }

    #[test]
    fn a_missing_server_is_not_invented() {
        assert!(upsert_nested_member(CLAUDE, "mcpServers", "missing", "enabled", "false").is_err());
        assert!(upsert_nested_member(CLAUDE, "nope", "solidcraft", "enabled", "false").is_err());
        // A dotted path must reach an object at every hop.
        assert!(
            upsert_nested_member(CLAUDE, "mcp.servers", "solidcraft", "enabled", "false").is_err()
        );
        let flat = "{\n  \"mcp\": 5\n}";
        assert!(upsert_nested_member(flat, "mcp.servers", "a", "enabled", "false").is_err());
    }

    #[test]
    fn a_dotted_key_names_the_nested_object() {
        let doc = "{\n  \"mcp\": {\n    \"servers\": {\n      \"a\": {\n        \"command\": \"x\"\n      }\n    }\n  }\n}";
        let out = upsert_nested_member(doc, "mcp.servers", "a", "enabled", "false").unwrap();
        assert_eq!(
            out,
            doc.replace(
                "        \"command\": \"x\"\n",
                "        \"command\": \"x\",\n        \"enabled\": false\n"
            )
        );
    }

    #[test]
    fn a_comment_after_the_last_member_keeps_its_own_text() {
        let doc = "{\n  \"mcpServers\": {\n    \"a\": {\n      \"command\": \"x\" // keep me\n    }\n  }\n}";
        let out = upsert_nested_member(doc, "mcpServers", "a", "enabled", "false").unwrap();
        assert!(
            out.contains("\"command\": \"x\",\n      \"enabled\": false // keep me\n"),
            "{out}"
        );
        assert!(parse_jsonc(&out).is_ok());
    }

    #[test]
    fn a_block_comment_does_not_end_the_object() {
        let src = br#"{"a": 1 /* } */, "b": 2}"#;
        let (start, end) = value_bounds(src, 0).expect("the object spans the comment");
        assert_eq!(&src[start..end], src);
    }

    #[test]
    fn an_edit_inside_an_object_with_a_block_comment_still_lands() {
        let doc = "{\n  \"mcpServers\": {\n    \"a\": {\n      /* a } in here is layout */\n      \"command\": \"x\"\n    }\n  }\n}";
        let out = upsert_nested_member(doc, "mcpServers", "a", "enabled", "false").unwrap();
        assert!(out.contains("\"enabled\": false"), "{out}");
        assert!(parse_jsonc(&out).is_ok());
    }

    #[test]
    fn an_empty_object_takes_the_member_alone() {
        let doc = "{\n  \"mcpServers\": {\n    \"a\": {}\n  }\n}";
        let out = upsert_nested_member(doc, "mcpServers", "a", "enabled", "false").unwrap();
        assert_eq!(out, doc.replace("\"a\": {}", "\"a\": {\"enabled\": false}"));
    }

    #[test]
    fn removing_a_middle_member_keeps_the_rest_and_its_comment() {
        let doc = "{\n  // keep this comment\n  \"theme\": \"dark\",\n  \"mcp\": {\n    \"a\": { \"command\": \"x\" },\n    \"b\": { \"command\": \"y\" }\n  }\n}";
        let out = remove_nested_member(doc, "mcp", "a").unwrap();
        assert_eq!(
            out,
            "{\n  // keep this comment\n  \"theme\": \"dark\",\n  \"mcp\": {\n    \"b\": { \"command\": \"y\" }\n  }\n}"
        );
    }

    #[test]
    fn removing_the_last_member_takes_the_comma_before_it() {
        let out = remove_nested_member(CLAUDE, "mcpServers", "other").unwrap();
        assert_eq!(
            out,
            CLAUDE.replace(
                ",\n    \"other\": {\n      \"command\": \"other-cli\"\n    }",
                ""
            )
        );
        assert!(out.contains("\"solidcraft\""));
    }

    #[test]
    fn removing_the_only_member_leaves_an_empty_object() {
        let doc = "{\n  \"mcpServers\": {\n    \"a\": {\n      \"command\": \"x\"\n    }\n  }\n}";
        let out = remove_nested_member(doc, "mcpServers", "a").unwrap();
        assert_eq!(out, "{\n  \"mcpServers\": {\n  }\n}");
        assert!(parse_jsonc(&out).is_ok());
    }

    #[test]
    fn removing_a_dotted_key_member_reaches_the_nested_object() {
        let doc = "{\n  \"mcp\": {\n    \"servers\": {\n      \"a\": { \"command\": \"x\" },\n      \"b\": { \"command\": \"y\" }\n    }\n  }\n}";
        let out = remove_nested_member(doc, "mcp.servers", "a").unwrap();
        assert!(out.contains("      \"b\": { \"command\": \"y\" }"), "{out}");
        assert!(!out.contains("\"a\""));
    }

    #[test]
    fn removing_keeps_crlf_and_a_trailing_comma_valid() {
        let doc = "{\r\n  \"mcpServers\": {\r\n    \"a\": {\r\n      \"command\": \"x\"\r\n    },\r\n  }\r\n}";
        let out = remove_nested_member(doc, "mcpServers", "a").unwrap();
        assert_eq!(out, "{\r\n  \"mcpServers\": {\r\n  }\r\n}");
        assert!(parse_jsonc(&out).is_ok());
    }

    #[test]
    fn removing_the_first_of_two_keeps_the_trailing_comma_valid() {
        let doc = "{\n  \"mcpServers\": {\n    \"a\": { \"command\": \"x\" },\n    \"b\": { \"command\": \"y\" },\n  }\n}";
        let out = remove_nested_member(doc, "mcpServers", "a").unwrap();
        assert_eq!(
            out,
            "{\n  \"mcpServers\": {\n    \"b\": { \"command\": \"y\" },\n  }\n}"
        );
        assert!(parse_jsonc(&out).is_ok());
    }

    #[test]
    fn removing_a_missing_member_is_an_error() {
        assert!(remove_nested_member(CLAUDE, "mcpServers", "missing").is_err());
        assert!(remove_nested_member(CLAUDE, "nope", "solidcraft").is_err());
    }

    #[test]
    fn crlf_files_keep_their_line_endings() {
        let doc = "{\r\n  \"mcpServers\": {\r\n    \"a\": {\r\n      \"command\": \"x\"\r\n    }\r\n  }\r\n}";
        let out = upsert_nested_member(doc, "mcpServers", "a", "enabled", "false").unwrap();
        assert!(
            out.contains("\"command\": \"x\",\r\n      \"enabled\": false\r\n"),
            "{out}"
        );
        assert!(parse_jsonc(&out).is_ok());
    }
}
