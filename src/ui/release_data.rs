//! Parse the small, bounded GitHub response without trusting release URLs.

use crate::release_version::Version;

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn whitespace(&mut self) {
        while self
            .input
            .as_bytes()
            .get(self.pos)
            .is_some_and(|b| matches!(b, b' ' | b'\n' | b'\r' | b'\t'))
        {
            self.pos += 1;
        }
    }

    fn take(&mut self, byte: u8) -> bool {
        self.whitespace();
        if self.input.as_bytes().get(self.pos) == Some(&byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn literal(&mut self, value: &str) -> bool {
        self.whitespace();
        if self.input[self.pos..].starts_with(value) {
            self.pos += value.len();
            true
        } else {
            false
        }
    }

    fn string(&mut self) -> Option<String> {
        if !self.take(b'"') {
            return None;
        }
        let mut output = String::new();
        loop {
            let ch = self.input[self.pos..].chars().next()?;
            self.pos += ch.len_utf8();
            match ch {
                '"' => return Some(output),
                '\\' => {
                    let escape = self.input[self.pos..].chars().next()?;
                    self.pos += escape.len_utf8();
                    match escape {
                        '"' | '\\' | '/' => output.push(escape),
                        'b' => output.push('\u{8}'),
                        'f' => output.push('\u{c}'),
                        'n' => output.push('\n'),
                        'r' => output.push('\r'),
                        't' => output.push('\t'),
                        'u' => {
                            let high = self.hex4()?;
                            let scalar = if (0xd800..=0xdbff).contains(&high) {
                                if !self.input[self.pos..].starts_with("\\u") {
                                    return None;
                                }
                                self.pos += 2;
                                let low = self.hex4()?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return None;
                                }
                                0x10000 + ((high - 0xd800) << 10) + low - 0xdc00
                            } else {
                                high
                            };
                            output.push(char::from_u32(scalar)?);
                        }
                        _ => return None,
                    }
                }
                '\u{0}'..='\u{1f}' => return None,
                _ => output.push(ch),
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let mut value = 0;
        for _ in 0..4 {
            let byte = *self.input.as_bytes().get(self.pos)?;
            value = value * 16 + (byte as char).to_digit(16)?;
            self.pos += 1;
        }
        Some(value)
    }

    fn skip(&mut self, depth: u8) -> Option<()> {
        if depth > 32 {
            return None;
        }
        self.whitespace();
        match self.input.as_bytes().get(self.pos)? {
            b'"' => {
                self.string()?;
            }
            b'{' => {
                self.pos += 1;
                if !self.take(b'}') {
                    loop {
                        self.string()?;
                        self.take(b':').then_some(())?;
                        self.skip(depth + 1)?;
                        if self.take(b'}') {
                            break;
                        }
                        self.take(b',').then_some(())?;
                    }
                }
            }
            b'[' => {
                self.pos += 1;
                if !self.take(b']') {
                    loop {
                        self.skip(depth + 1)?;
                        if self.take(b']') {
                            break;
                        }
                        self.take(b',').then_some(())?;
                    }
                }
            }
            b't' => {
                self.literal("true").then_some(())?;
            }
            b'f' => {
                self.literal("false").then_some(())?;
            }
            b'n' => {
                self.literal("null").then_some(())?;
            }
            b'-' | b'0'..=b'9' => self.number()?,
            _ => return None,
        }
        Some(())
    }

    fn number(&mut self) -> Option<()> {
        if self.input.as_bytes().get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        if self.input.as_bytes().get(self.pos) == Some(&b'0') {
            self.pos += 1;
        } else {
            let start = self.pos;
            while self
                .input
                .as_bytes()
                .get(self.pos)
                .is_some_and(u8::is_ascii_digit)
            {
                self.pos += 1;
            }
            (self.pos > start).then_some(())?;
        }
        if self.input.as_bytes().get(self.pos) == Some(&b'.') {
            self.pos += 1;
            let start = self.pos;
            while self
                .input
                .as_bytes()
                .get(self.pos)
                .is_some_and(u8::is_ascii_digit)
            {
                self.pos += 1;
            }
            (self.pos > start).then_some(())?;
        }
        if matches!(self.input.as_bytes().get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.input.as_bytes().get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let start = self.pos;
            while self
                .input
                .as_bytes()
                .get(self.pos)
                .is_some_and(u8::is_ascii_digit)
            {
                self.pos += 1;
            }
            (self.pos > start).then_some(())?;
        }
        Some(())
    }

    fn boolean(&mut self) -> Option<bool> {
        if self.literal("true") {
            Some(true)
        } else if self.literal("false") {
            Some(false)
        } else {
            None
        }
    }

    fn release(&mut self) -> Option<Option<(String, bool)>> {
        self.take(b'{').then_some(())?;
        let (mut tag, mut draft, mut prerelease, mut published) = (None, None, None, None);
        if !self.take(b'}') {
            loop {
                let key = self.string()?;
                self.take(b':').then_some(())?;
                match key.as_str() {
                    "tag_name" if tag.is_none() => tag = Some(self.string()?),
                    "draft" if draft.is_none() => draft = Some(self.boolean()?),
                    "prerelease" if prerelease.is_none() => prerelease = Some(self.boolean()?),
                    "published_at" if published.is_none() => {
                        published = Some(if self.literal("null") {
                            false
                        } else {
                            !self.string()?.is_empty()
                        });
                    }
                    "tag_name" | "draft" | "prerelease" | "published_at" => return None,
                    _ => self.skip(0)?,
                }
                if self.take(b'}') {
                    break;
                }
                self.take(b',').then_some(())?;
            }
        }
        let tag = tag?;
        let (draft, prerelease, published) = (draft?, prerelease?, published?);
        Some((!draft && published).then_some((tag, prerelease)))
    }
}

/// Returns a strictly newer, validated tag, or `None`. Invalid responses fail
/// separately so a transport or parse error is never presented as up-to-date.
pub fn newest(response: &str, installed: &str) -> Result<Option<String>, ()> {
    let current = Version::parse(installed).ok_or(())?;
    let mut parser = Parser {
        input: response,
        pos: 0,
    };
    if !parser.take(b'[') {
        return Err(());
    }
    let mut best: Option<String> = None;
    if !parser.take(b']') {
        loop {
            let tag = parser.release().ok_or(())?;
            if let Some((tag, prerelease)) = tag
                && let Some(version) = Version::parse(&tag)
                && (!(version.is_prerelease() || prerelease) || current.is_prerelease())
                && version > current
                && best
                    .as_ref()
                    .and_then(|b| Version::parse(b))
                    .is_none_or(|b| version > b)
            {
                best = Some(tag);
            }
            if parser.take(b']') {
                break;
            }
            if !parser.take(b',') {
                return Err(());
            }
        }
    }
    parser.whitespace();
    if parser.pos != response.len() {
        return Err(());
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_only_published_valid_newer_tags() {
        let json = r#"[{"tag_name":"v1.3.0","draft":false,"prerelease":false,"published_at":"2026","html_url":"https://evil"},
            {"tag_name":"v9.0.0","draft":true,"prerelease":false,"published_at":null},
            {"tag_name":"v2.0.0/path","draft":false,"prerelease":false,"published_at":"2026"}]"#;
        assert_eq!(newest(json, "1.2.0"), Ok(Some("v1.3.0".into())));
        assert_eq!(newest(json, "1.3.0"), Ok(None));
    }

    #[test]
    fn rejects_invalid_responses_and_conflicting_fields() {
        for json in [
            "[",
            "{} ",
            "[{}]",
            r#"[{"tag_name":"v1","tag_name":"v2"}]"#,
            "[] trailing",
        ] {
            assert!(newest(json, "1.0.0").is_err(), "{json}");
        }
    }

    #[test]
    fn prereleases_are_allowed_only_when_installed_version_is_a_prerelease() {
        let json =
            r#"[{"tag_name":"v2.0.0-rc.2","draft":false,"prerelease":true,"published_at":"2026"}]"#;
        assert_eq!(newest(json, "1.0.0"), Ok(None));
        assert_eq!(newest(json, "2.0.0-rc.1"), Ok(Some("v2.0.0-rc.2".into())));
        let mislabelled = json.replace("\"prerelease\":true", "\"prerelease\":false");
        assert_eq!(newest(&mislabelled, "1.0.0"), Ok(None));
    }

    #[test]
    fn malformed_embedded_values_reject_the_response() {
        for value in ["01", "1 . 2", "- 2", "1e", r#""\uD800""#, "[1,]"] {
            let json = format!(
                r#"[{{"ignored":{value},"tag_name":"v2.0.0","draft":false,"prerelease":false,"published_at":"2026"}}]"#
            );
            assert!(newest(&json, "1.0.0").is_err(), "{value}");
        }
    }
}
