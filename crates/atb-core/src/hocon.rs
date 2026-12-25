//! HOCON (Human-Optimized Config Object Notation) reader for plaintext files
//! parsed by Typesafe Config, such as Sourcegraph Cody's `cody_settings.json`.
//! Returns a JSON value so the existing MCP and secret-redaction pipeline can
//! consume it without a second normalisation path.
//!
//! This is a deliberately small subset: JSON objects, comments, unquoted keys
//! and values, dotted-key expansion, object merge, `+=`, and whole-value
//! `${VAR}` / `${?VAR}` environment substitutions. `include` directives,
//! config-path substitutions and substitutions embedded in a string are errors,
//! never silent empty values.

use serde_json::{Map, Number, Value};

/// Parse HOCON, resolving `${VAR}` / `${?VAR}` from the process environment.
pub fn parse(raw: &str) -> Result<Value, String> {
    parse_with(raw, &|name| std::env::var(name).ok())
}

fn parse_with(raw: &str, resolve: &dyn Fn(&str) -> Option<String>) -> Result<Value, String> {
    let mut parser = Parser {
        src: raw,
        pos: 0,
        resolve,
    };
    parser.skip_trivia()?;
    if parser.eof() {
        return Ok(Value::Object(Map::new()));
    }
    let value = if parser.peek() == Some('{') {
        parser.parse_object()?
    } else {
        parser.parse_object_body(false, 0)?
    };
    parser.skip_trivia()?;
    if !parser.eof() {
        return Err(parser.error(parser.pos, "unexpected trailing characters"));
    }
    Ok(value)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    resolve: &'a dyn Fn(&str) -> Option<String>,
}

enum Op {
    Assign,
    Append,
}

impl Parser<'_> {
    fn error(&self, offset: usize, message: &str) -> String {
        format!("HOCON parse error at byte {offset}: {message}")
    }

    fn eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn starts_with(&self, text: &str) -> bool {
        self.src[self.pos..].starts_with(text)
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn skip_inline_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.pos += 1;
        }
    }

    fn skip_trivia(&mut self) -> Result<(), String> {
        loop {
            while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
                self.pos += 1;
            }
            if self.starts_with("//") {
                while let Some(ch) = self.peek() {
                    self.bump();
                    if ch == '\n' {
                        break;
                    }
                }
                continue;
            }
            if self.peek() == Some('#') {
                while let Some(ch) = self.peek() {
                    self.bump();
                    if ch == '\n' {
                        break;
                    }
                }
                continue;
            }
            if self.starts_with("/*") {
                let start = self.pos;
                self.pos += 2;
                if let Some(end) = self.src[self.pos..].find("*/") {
                    self.pos += end + 2;
                } else {
                    return Err(self.error(start, "unclosed block comment"));
                }
                continue;
            }
            break;
        }
        Ok(())
    }

    fn parse_object(&mut self) -> Result<Value, String> {
        let start = self.pos;
        if self.peek() != Some('{') {
            return Err(self.error(start, "expected `{`"));
        }
        self.bump();
        self.parse_object_body(true, start)
    }

    fn parse_object_body(&mut self, braced: bool, start: usize) -> Result<Value, String> {
        let mut object = Map::new();
        loop {
            self.skip_trivia()?;
            if self.eof() {
                if braced {
                    return Err(self.error(start, "unclosed object"));
                }
                break;
            }
            if self.peek() == Some('}') {
                if !braced {
                    return Err(self.error(self.pos, "unexpected `}`"));
                }
                self.bump();
                break;
            }

            let path = self.parse_key_segments()?;
            self.skip_inline_ws();
            if path.len() == 1
                && path[0] == "include"
                && !matches!(self.peek(), Some(':' | '=' | '+' | '{'))
            {
                return Err(self.error(self.pos, "`include` directives are not supported"));
            }
            let op = match self.peek() {
                Some(':') => {
                    self.bump();
                    Op::Assign
                }
                Some('=') => {
                    self.bump();
                    Op::Assign
                }
                Some('+') if self.starts_with("+=") => {
                    self.pos += 2;
                    Op::Append
                }
                Some('{') => Op::Assign,
                _ => return Err(self.error(self.pos, "expected `:` or `=` after key")),
            };
            let value = self.parse_value()?;
            insert_path(&mut object, &path, op, value)
                .map_err(|message| self.error(self.pos, &message))?;

            self.skip_inline_ws();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                None | Some('\n' | '\r' | '}') => {}
                Some('#') => {}
                Some('/') if self.starts_with("//") || self.starts_with("/*") => {}
                _ => return Err(self.error(self.pos, "expected `,` or newline between fields")),
            }
        }
        Ok(Value::Object(object))
    }

    fn parse_key_segments(&mut self) -> Result<Vec<String>, String> {
        let mut segments = Vec::new();
        loop {
            if self.peek() == Some('"') {
                segments.push(self.parse_quoted_string()?);
            } else {
                let start = self.pos;
                while let Some(ch) = self.peek() {
                    if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$' | '-') {
                        self.bump();
                    } else {
                        break;
                    }
                }
                if self.pos == start {
                    return Err(self.error(start, "expected a key"));
                }
                segments.push(self.src[start..self.pos].to_string());
            }
            self.skip_inline_ws();
            if self.peek() == Some('.') {
                self.bump();
                self.skip_inline_ws();
                continue;
            }
            break;
        }
        Ok(segments)
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        self.skip_trivia()?;
        let start = self.pos;
        match self.peek() {
            None => Err(self.error(start, "expected a value")),
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => {
                if self.starts_with("\"\"\"") {
                    Ok(Value::String(self.parse_triple_string()?))
                } else {
                    Ok(Value::String(self.parse_quoted_string()?))
                }
            }
            Some('}' | ']' | ',') => Err(self.error(start, "expected a value")),
            Some(_) => self.parse_unquoted_value(start),
        }
    }

    fn parse_unquoted_value(&mut self, start: usize) -> Result<Value, String> {
        while let Some(ch) = self.peek() {
            if self.starts_with("${") {
                self.pos += 2;
                while let Some(inner) = self.peek() {
                    self.bump();
                    if inner == '}' || matches!(inner, '\n' | '\r') {
                        break;
                    }
                }
                continue;
            }
            if matches!(ch, '\n' | '\r' | ',' | '}' | ']') {
                break;
            }
            if ch == '#' || self.starts_with("//") || self.starts_with("/*") {
                break;
            }
            self.bump();
        }
        let raw = &self.src[start..self.pos];
        let token = raw.trim_end_matches([' ', '\t']);
        if token.is_empty() {
            return Err(self.error(start, "expected a value"));
        }
        if token.contains("${") {
            return self.parse_substitution_value(token, start);
        }
        match token {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            "null" => Ok(Value::Null),
            _ => {
                if let Ok(number) = token.parse::<i64>() {
                    return Ok(Value::Number(number.into()));
                }
                if token
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_digit() || ch == '-')
                    && let Ok(number) = token.parse::<f64>()
                    && let Some(number) = Number::from_f64(number)
                {
                    return Ok(Value::Number(number));
                }
                Ok(Value::String(token.to_string()))
            }
        }
    }

    fn parse_substitution_value(&self, token: &str, start: usize) -> Result<Value, String> {
        let inner = token
            .strip_prefix("${")
            .and_then(|rest| rest.strip_suffix('}'))
            .filter(|inner| !inner.contains('}') && !inner.contains("${"))
            .ok_or_else(|| self.error(start, "unsupported substitution or concatenation"))?;
        let (optional, name) = match inner.strip_prefix('?') {
            Some(name) => (true, name),
            None => (false, inner),
        };
        if !is_env_name(name) {
            return Err(self.error(
                start,
                &format!(
                    "unsupported substitution `${{{inner}}}` (only ${{VAR}} and ${{?VAR}} are supported)"
                ),
            ));
        }
        match (self.resolve)(name) {
            Some(value) => Ok(Value::String(value)),
            None if optional => Ok(Value::Null),
            None => Err(self.error(start, &format!("unresolved substitution `${{{inner}}}`"))),
        }
    }

    fn parse_array(&mut self) -> Result<Value, String> {
        let start = self.pos;
        if self.peek() != Some('[') {
            return Err(self.error(start, "expected `[`"));
        }
        self.bump();
        let mut array = Vec::new();
        loop {
            self.skip_trivia()?;
            if self.eof() {
                return Err(self.error(start, "unclosed array"));
            }
            if self.peek() == Some(']') {
                self.bump();
                return Ok(Value::Array(array));
            }
            array.push(self.parse_value()?);
            self.skip_inline_ws();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                None | Some('\n' | '\r' | ']') => {}
                Some('#') => {}
                Some('/') if self.starts_with("//") || self.starts_with("/*") => {}
                _ => {
                    return Err(
                        self.error(self.pos, "expected `,` or newline between array elements")
                    );
                }
            }
        }
    }

    fn parse_quoted_string(&mut self) -> Result<String, String> {
        let start = self.pos;
        if self.peek() != Some('"') {
            return Err(self.error(start, "expected a quoted string"));
        }
        self.bump();
        let mut out = String::new();
        loop {
            let Some(ch) = self.peek() else {
                return Err(self.error(start, "unclosed quoted string"));
            };
            if ch == '"' {
                self.bump();
                return Ok(out);
            }
            if matches!(ch, '\n' | '\r') {
                return Err(self.error(start, "unclosed quoted string"));
            }
            if ch == '\\' {
                self.bump();
                out.push(self.parse_escape(start)?);
            } else {
                out.push(ch);
                self.bump();
            }
        }
    }

    fn parse_triple_string(&mut self) -> Result<String, String> {
        let start = self.pos;
        self.pos += 3;
        let mut out = String::new();
        loop {
            if self.eof() {
                return Err(self.error(start, "unclosed triple-quoted string"));
            }
            if self.starts_with("\"\"\"") {
                self.pos += 3;
                return Ok(out);
            }
            if self.starts_with("\\\"") {
                out.push('"');
                self.pos += 2;
                continue;
            }
            out.push(self.bump().expect("not eof"));
        }
    }

    fn parse_escape(&mut self, string_start: usize) -> Result<char, String> {
        let escape_at = self.pos.saturating_sub(1);
        let Some(ch) = self.bump() else {
            return Err(self.error(string_start, "invalid escape"));
        };
        match ch {
            '"' => Ok('"'),
            '\\' => Ok('\\'),
            '/' => Ok('/'),
            'b' => Ok('\u{0008}'),
            'f' => Ok('\u{000c}'),
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            't' => Ok('\t'),
            'u' => {
                let first = self.parse_hex4(escape_at)?;
                if (0xD800..=0xDBFF).contains(&first) {
                    if self.starts_with("\\u") {
                        self.pos += 2;
                        let second = self.parse_hex4(escape_at)?;
                        if (0xDC00..=0xDFFF).contains(&second) {
                            let code = 0x10000
                                + (((first as u32 - 0xD800) << 10) | (second as u32 - 0xDC00));
                            return char::from_u32(code)
                                .ok_or_else(|| self.error(escape_at, "invalid unicode escape"));
                        }
                    }
                    return Err(self.error(escape_at, "invalid surrogate pair"));
                }
                char::from_u32(first as u32)
                    .ok_or_else(|| self.error(escape_at, "invalid unicode escape"))
            }
            _ => Err(self.error(escape_at, "invalid escape")),
        }
    }

    fn parse_hex4(&mut self, escape_at: usize) -> Result<u16, String> {
        let mut hex = String::new();
        for _ in 0..4 {
            match self.bump() {
                Some(ch) if ch.is_ascii_hexdigit() => hex.push(ch),
                _ => return Err(self.error(escape_at, "invalid unicode escape")),
            }
        }
        u16::from_str_radix(&hex, 16).map_err(|_| self.error(escape_at, "invalid unicode escape"))
    }
}

fn is_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(ch) if ch.is_ascii_alphabetic() || ch == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn insert_path(
    object: &mut Map<String, Value>,
    path: &[String],
    op: Op,
    value: Value,
) -> Result<(), String> {
    let Some((head, rest)) = path.split_first() else {
        return Err("empty key".into());
    };
    if rest.is_empty() {
        match op {
            Op::Append => {
                if !object.contains_key(head) {
                    object.insert(head.clone(), Value::Array(Vec::new()));
                }
                let Some(Value::Array(array)) = object.get_mut(head) else {
                    return Err(format!("`+=` on non-array `{head}`"));
                };
                array.push(value);
            }
            Op::Assign => {
                if let (Some(Value::Object(existing)), Value::Object(incoming)) =
                    (object.get_mut(head), &value)
                {
                    merge_object(existing, incoming);
                } else {
                    object.insert(head.clone(), value);
                }
            }
        }
        return Ok(());
    }

    if !object.contains_key(head) {
        object.insert(head.clone(), Value::Object(Map::new()));
    }
    let Some(Value::Object(child)) = object.get_mut(head) else {
        return Err(format!("`{head}` is not an object"));
    };
    insert_path(child, rest, op, value)
}

fn merge_object(dst: &mut Map<String, Value>, src: &Map<String, Value>) {
    for (key, value) in src {
        match (dst.get_mut(key), value) {
            (Some(Value::Object(existing)), Value::Object(incoming)) => {
                merge_object(existing, incoming);
            }
            _ => {
                dst.insert(key.clone(), value.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_unset_env(raw: &str) -> Result<Value, String> {
        parse_with(raw, &|_| None)
    }

    #[test]
    fn a_json_object_parses_identically() {
        let raw = r#"{"a": 1, "b": [true, false, null, "x"], "c": {"d": 2}}"#;
        let expected: Value = serde_json::from_str(raw).unwrap();
        assert_eq!(parse(raw).unwrap(), expected);
    }

    #[test]
    fn comments_and_unquoted_values_parse() {
        let raw = r#"
            # leading comment
            a = hello world // trailing
            b = 42
            c = 1.5
            d = true
            /* block
               comment */
            e = "https://example.com/mcp"
        "#;
        let parsed = parse(raw).unwrap();
        assert_eq!(parsed["a"], "hello world");
        assert_eq!(parsed["b"], 42);
        assert_eq!(parsed["c"], 1.5);
        assert_eq!(parsed["d"], true);
        assert_eq!(parsed["e"], "https://example.com/mcp");
    }

    #[test]
    fn dotted_keys_expand_and_quoted_dotted_keys_stay_literal() {
        let parsed = parse("cody.mcpServers { demo { command = run } }\n\"a.b\" = 2\n").unwrap();
        assert_eq!(parsed["cody"]["mcpServers"]["demo"]["command"], "run");
        assert_eq!(parsed["a.b"], 2);
        assert!(parsed.get("a").is_none());
    }

    #[test]
    fn a_root_object_may_omit_braces() {
        let parsed = parse("a = 1\nb = 2\n").unwrap();
        assert_eq!(parsed, serde_json::json!({"a": 1, "b": 2}));
    }

    #[test]
    fn trailing_commas_and_object_merge_are_supported() {
        let parsed = parse(
            r#"
            a { x = 1, y = 2, }
            a { y = 3, z = 4, }
            scalar = 1
            scalar = 2
            "#,
        )
        .unwrap();
        assert_eq!(parsed["a"], serde_json::json!({"x": 1, "y": 3, "z": 4}));
        assert_eq!(parsed["scalar"], 2);
    }

    #[test]
    fn append_operator_builds_and_extends_an_array() {
        let parsed = parse("list += 1\nlist += 2\n").unwrap();
        assert_eq!(parsed["list"], serde_json::json!([1, 2]));
        assert!(parse("x = 1\nx += 2\n").is_err());
    }

    #[test]
    fn substitutions_resolve_through_the_test_seam() {
        let resolve = |name: &str| match name {
            "TOKEN" => Some("resolved-value".to_string()),
            _ => None,
        };
        assert_eq!(
            parse_with("a = ${TOKEN}", &resolve).unwrap()["a"],
            "resolved-value"
        );
        assert!(parse_with("a = ${?MISSING}", &resolve).unwrap()["a"].is_null());
        assert!(parse_with("a = ${MISSING}", &resolve).is_err());
        assert!(parse_with("a = ${thing.value}", &resolve).is_err());
        assert!(parse_with("a = prefix-${TOKEN}", &resolve).is_err());
        assert_eq!(
            parse_with("a = \"${TOKEN}\"", &resolve).unwrap()["a"],
            "${TOKEN}"
        );
    }

    #[test]
    fn triple_quoted_strings_keep_newlines_and_unescape_quotes() {
        let raw = "s = \"\"\"line1\nline2 \"q\"\n\"\"\"\nt = \"\"\"a\\\"b\"\"\"";
        let parsed = parse(raw).unwrap();
        assert_eq!(parsed["s"], "line1\nline2 \"q\"\n");
        assert_eq!(parsed["t"], "a\"b");
    }

    #[test]
    fn malformed_input_is_an_error() {
        for raw in [
            "{",
            "a =",
            "include \"other.conf\"",
            "a = ${DEFINITELY_UNSET_CODY_TEST}",
            "a = \"\\q\"",
            "a = { b = 1",
            "a = [1, 2",
            "a = 1 /* unclosed",
            "a = \"x\" b = 2",
        ] {
            assert!(parse_unset_env(raw).is_err(), "{raw:?} should fail");
        }
    }
}
