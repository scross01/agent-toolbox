//! Reading the top-level switches of a property list. macOS keeps an app's
//! UserDefaults in a binary (or XML) plist; this reads the top-level dictionary
//! only and returns its values by key, so one agent's switches can be read
//! without a dependency and without exposing the rest of the file.

use std::collections::BTreeMap;

/// One value as this build understands it. Anything that is not a boolean or
/// an integer is `Other`: a caller that needed it sees a shape it cannot read
/// rather than a value this build invented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlistValue {
    Bool(bool),
    Int(i64),
    Other,
}

/// The top-level dictionary of a property list, by key. `Err` for a file that
/// is not a plist this build reads, or one that is malformed: the caller
/// reports an unknown setting, never "everything is on".
pub(crate) fn top_level(bytes: &[u8]) -> Result<BTreeMap<String, PlistValue>, String> {
    if bytes.starts_with(BINARY) {
        return binary_top(bytes);
    }
    if let Ok(text) = std::str::from_utf8(bytes)
        && text.contains("<plist")
    {
        return Ok(xml_top(text));
    }
    Err("not a property list this build reads".into())
}

const BINARY: &[u8] = b"bplist00";
/// The trailer macOS writes at the end of a binary plist.
const TRAILER: usize = 32;

fn binary_top(bytes: &[u8]) -> Result<BTreeMap<String, PlistValue>, String> {
    if bytes.len() < BINARY.len() + TRAILER {
        return Err("the property list is too short".into());
    }
    let trailer = &bytes[bytes.len() - TRAILER..];
    let offset_size = trailer[6] as usize;
    let ref_size = trailer[7] as usize;
    if !(1..=8).contains(&offset_size) || !(1..=8).contains(&ref_size) {
        return Err("the property list's trailer is malformed".into());
    }
    let reader = Reader {
        bytes,
        offset_size,
        ref_size,
        num_objects: be_uint(&trailer[8..16]),
        top: be_uint(&trailer[16..24]),
        offsets_at: be_uint(&trailer[24..32]),
    };
    let (keys, values) = reader
        .dict(reader.top)?
        .ok_or_else(|| "the property list is not a dictionary".to_string())?;
    let mut map = BTreeMap::new();
    for (key, value) in keys.iter().zip(values.iter()) {
        let Some(key) = reader.string(*key)? else {
            continue;
        };
        map.insert(key, reader.value(*value)?);
    }
    Ok(map)
}

/// One dictionary's key and value object numbers, in step.
type DictRefs = (Vec<u64>, Vec<u64>);

/// A binary plist read two levels deep: the top dictionary, then each value as
/// a scalar. Nested containers are reported as `Other` without being followed,
/// so a large or cyclic file cannot make this loop.
struct Reader<'a> {
    bytes: &'a [u8],
    offset_size: usize,
    ref_size: usize,
    num_objects: u64,
    top: u64,
    offsets_at: u64,
}

impl Reader<'_> {
    /// Where object `index` starts.
    fn offset(&self, index: u64) -> Result<usize, String> {
        if index >= self.num_objects {
            return Err("the property list names an object that is not there".into());
        }
        let step = u64::try_from(self.offset_size).map_err(|_| "bad offset size")?;
        let at = self
            .offsets_at
            .checked_add(index.checked_mul(step).ok_or("offset overflows")?)
            .ok_or("offset overflows")?;
        let at = usize::try_from(at).map_err(|_| "offset table runs past the end")?;
        let end = at
            .checked_add(self.offset_size)
            .ok_or("offset table runs past the end")?;
        let entry = self
            .bytes
            .get(at..end)
            .ok_or("the property list's offset table runs past the end")?;
        let offset = be_uint(entry);
        let offset = usize::try_from(offset).map_err(|_| "an object offset is too large")?;
        if offset >= self.bytes.len() {
            return Err("an object offset is past the end of the file".into());
        }
        Ok(offset)
    }

    /// The marker byte at `offset` and the first byte of its payload.
    fn marker(&self, offset: usize) -> Result<(u8, u8, usize), String> {
        let marker = *self
            .bytes
            .get(offset)
            .ok_or("an object starts past the end of the file")?;
        Ok((marker >> 4, marker & 0x0F, offset + 1))
    }

    /// A count: the marker's low nibble, or the integer object that follows
    /// when the nibble is 0xF. Returns the count and where the payload starts.
    fn count(&self, lo: u8, at: usize) -> Result<(u64, usize), String> {
        if lo != 0x0F {
            return Ok((u64::from(lo), at));
        }
        let (value, next) = self.int(at)?;
        let count = u64::try_from(value).map_err(|_| "a negative count")?;
        Ok((count, next))
    }

    /// An integer object at `offset`: its value and the byte after it.
    fn int(&self, offset: usize) -> Result<(i64, usize), String> {
        let (hi, lo, at) = self.marker(offset)?;
        if hi != 0x1 || lo > 3 {
            return Err("a length in the property list is not an integer".into());
        }
        let len = 1usize << lo;
        let end = at.checked_add(len).ok_or("an integer runs past the end")?;
        let slice = self
            .bytes
            .get(at..end)
            .ok_or("an integer runs past the end of the file")?;
        Ok((be_uint(slice) as i64, end))
    }

    /// The dictionary at `index`, as its key and value object numbers.
    fn dict(&self, index: u64) -> Result<Option<DictRefs>, String> {
        let offset = self.offset(index)?;
        let (hi, lo, at) = self.marker(offset)?;
        if hi != 0xD {
            return Ok(None);
        }
        let (count, mut at) = self.count(lo, at)?;
        let count = usize::try_from(count).map_err(|_| "the dictionary is too large")?;
        let refs = count.checked_mul(2).ok_or("the dictionary is too large")?;
        let mut numbers = Vec::with_capacity(refs);
        for _ in 0..refs {
            let end = at
                .checked_add(self.ref_size)
                .ok_or("the dictionary is too large")?;
            let slice = self
                .bytes
                .get(at..end)
                .ok_or("the dictionary runs past the end of the file")?;
            numbers.push(be_uint(slice));
            at = end;
        }
        let (keys, values) = numbers.split_at(count);
        Ok(Some((keys.to_vec(), values.to_vec())))
    }

    /// The string object at `index`, when it is one.
    fn string(&self, index: u64) -> Result<Option<String>, String> {
        let offset = self.offset(index)?;
        let (hi, lo, at) = self.marker(offset)?;
        match hi {
            // ASCII, UTF-8 and UTF-16BE strings share the length rule.
            0x5..=0x7 => {
                let (count, at) = self.count(lo, at)?;
                let chars = usize::try_from(count).map_err(|_| "the string is too large")?;
                if hi == 0x6 {
                    let end = at
                        .checked_add(chars.checked_mul(2).ok_or("the string is too large")?)
                        .ok_or("the string is too large")?;
                    let slice = self
                        .bytes
                        .get(at..end)
                        .ok_or("a string runs past the end of the file")?;
                    let units: Vec<u16> = slice
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| u16::from_be_bytes(*pair))
                        .collect();
                    let text = String::from_utf16(&units).map_err(|_| "a string is not UTF-16")?;
                    Ok(Some(text))
                } else {
                    let end = at.checked_add(chars).ok_or("the string is too large")?;
                    let slice = self
                        .bytes
                        .get(at..end)
                        .ok_or("a string runs past the end of the file")?;
                    let text =
                        String::from_utf8(slice.to_vec()).map_err(|_| "a string is not text")?;
                    Ok(Some(text))
                }
            }
            _ => Ok(None),
        }
    }

    /// The value object at `index`: a boolean or an integer when it is one,
    /// and `Other` for every type this build does not read.
    fn value(&self, index: u64) -> Result<PlistValue, String> {
        let offset = self.offset(index)?;
        let (hi, lo, _) = self.marker(offset)?;
        match (hi, lo) {
            (0x0, 0x8) => Ok(PlistValue::Bool(false)),
            (0x0, 0x9) => Ok(PlistValue::Bool(true)),
            (0x1, _) => {
                let (value, _) = self.int(offset)?;
                Ok(PlistValue::Int(value))
            }
            _ => Ok(PlistValue::Other),
        }
    }
}

fn be_uint(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte))
}

/// The same read for the XML form: each `<key>` and the tag that follows it.
fn xml_top(text: &str) -> BTreeMap<String, PlistValue> {
    let mut map = BTreeMap::new();
    let mut rest = text;
    while let Some(at) = rest.find("<key>") {
        let after = &rest[at + "<key>".len()..];
        let Some(end) = after.find("</key>") else {
            break;
        };
        let key = after[..end].to_string();
        let tail = after[end + "</key>".len()..].trim_start();
        let value = if tail.starts_with("<true/>") {
            PlistValue::Bool(true)
        } else if tail.starts_with("<false/>") {
            PlistValue::Bool(false)
        } else if let Some(number) = tail.strip_prefix("<integer>") {
            number
                .split('<')
                .next()
                .and_then(|number| number.trim().parse::<i64>().ok())
                .map_or(PlistValue::Other, PlistValue::Int)
        } else {
            PlistValue::Other
        };
        map.insert(key, value);
        rest = tail;
    }
    map
}

/// The binary form of a top-level dictionary, for tests. The real files are
/// written by macOS; this builds the same shape for a scratch home.
#[cfg(test)]
pub(crate) enum TestValue {
    Bool(bool),
    Int(i64),
    Array(u8),
}

#[cfg(test)]
pub(crate) fn test_plist(entries: &[(&str, TestValue)]) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(Vec::new()); // object 0 is the dictionary, filled in below
    let mut refs: Vec<u8> = Vec::new();
    for (key, value) in entries {
        let key_object = objects.len() as u8;
        let mut key_bytes = Vec::new();
        if key.len() <= 14 {
            key_bytes.push(0x50 | key.len() as u8);
        } else {
            // Longer than the low nibble holds: the length is an integer object.
            key_bytes.push(0x5F);
            key_bytes.push(0x10);
            key_bytes.push(key.len() as u8);
        }
        key_bytes.extend_from_slice(key.as_bytes());
        objects.push(key_bytes);
        let value_bytes = match value {
            TestValue::Bool(true) => vec![0x09],
            TestValue::Bool(false) => vec![0x08],
            TestValue::Int(number) => {
                let mut bytes = vec![0x13];
                bytes.extend_from_slice(&number.to_be_bytes());
                bytes
            }
            TestValue::Array(count) => vec![0xA0 | count],
        };
        objects.push(value_bytes);
        refs.push(key_object);
    }
    let count = entries.len();
    for index in 0..count {
        refs.push((2 + index * 2) as u8);
    }
    let mut dict = vec![0xD0 | count as u8];
    dict.extend_from_slice(&refs);
    objects[0] = dict;

    let mut file = BINARY.to_vec();
    let mut offsets: Vec<u32> = Vec::new();
    for object in &objects {
        offsets.push(file.len() as u32);
        file.extend_from_slice(object);
    }
    let table_at = file.len() as u32;
    for offset in &offsets {
        file.extend_from_slice(&offset.to_be_bytes());
    }
    let mut trailer = vec![0u8; TRAILER];
    trailer[6] = 4; // offset size
    trailer[7] = 1; // object reference size
    trailer[8..16].copy_from_slice(&(objects.len() as u64).to_be_bytes());
    trailer[16..24].copy_from_slice(&0u64.to_be_bytes());
    trailer[24..32].copy_from_slice(&(table_at as u64).to_be_bytes());
    file.extend_from_slice(&trailer);
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_binary_plist_reads_its_switches_by_key() {
        let bytes = test_plist(&[
            ("app.usesCodexSkills", TestValue::Bool(false)),
            ("app.usesClaudeSkills", TestValue::Bool(true)),
            ("app.retries", TestValue::Int(3)),
            ("app.list", TestValue::Array(0)),
        ]);
        let map = top_level(&bytes).expect("a binary plist");
        assert_eq!(
            map.get("app.usesCodexSkills"),
            Some(&PlistValue::Bool(false))
        );
        assert_eq!(
            map.get("app.usesClaudeSkills"),
            Some(&PlistValue::Bool(true))
        );
        assert_eq!(map.get("app.retries"), Some(&PlistValue::Int(3)));
        assert_eq!(map.get("app.list"), Some(&PlistValue::Other));
        assert_eq!(map.get("app.absent"), None);
        assert!(!format!("{map:?}").contains("app.absent"));
    }

    #[test]
    fn a_plist_that_is_not_one_is_an_error() {
        assert!(top_level(b"").is_err());
        assert!(top_level(b"not a plist at all").is_err());
        let good = test_plist(&[("app.switch", TestValue::Bool(false))]);
        // Shorter than a trailer: nothing to read.
        assert!(top_level(&good[..8 + 10]).is_err());
        // An offset table that starts far past the end of the file.
        let mut bad = good.clone();
        let len = bad.len();
        bad[len - 8..len].copy_from_slice(&(1u64 << 40).to_be_bytes());
        assert!(top_level(&bad).is_err());
        // The body replaced by a boolean: the top object is not a dictionary.
        let mut not_a_dict = good.clone();
        not_a_dict[BINARY.len()] = 0x09;
        assert!(top_level(&not_a_dict).is_err());
    }

    #[test]
    fn an_xml_plist_reads_the_same_keys() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
  <key>app.usesCodexSkills</key><false/>
  <key>app.usesClaudeSkills</key><true/>
  <key>app.retries</key><integer>3</integer>
  <key>app.name</key><string>FreeMilk</string>
</dict></plist>"#;
        let map = top_level(xml.as_bytes()).expect("an XML plist");
        assert_eq!(
            map.get("app.usesCodexSkills"),
            Some(&PlistValue::Bool(false))
        );
        assert_eq!(
            map.get("app.usesClaudeSkills"),
            Some(&PlistValue::Bool(true))
        );
        assert_eq!(map.get("app.retries"), Some(&PlistValue::Int(3)));
        assert_eq!(map.get("app.name"), Some(&PlistValue::Other));
    }
}
