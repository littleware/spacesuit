use std::{
    collections::BTreeMap,
    env,
    io::{self, Read},
};

const MAX_INPUT_BYTES: u64 = 256 * 1024;
const MAX_JSON_DEPTH: usize = 32;
const MAX_SHELL_TOKENS: usize = 4096;
const TRAILER_KEY: &str = "Co-authored-by";

fn main() {
    let Some(expected) = expected_identity() else {
        return;
    };
    let mut input = Vec::new();
    if io::stdin()
        .take(MAX_INPUT_BYTES + 1)
        .read_to_end(&mut input)
        .is_err()
        || input.len() as u64 > MAX_INPUT_BYTES
    {
        return;
    }
    if should_deny(&input, &expected) {
        let reason = json_string(&format!(
            "Use the required commit trailer: {TRAILER_KEY}: {expected}"
        ));
        println!(
            "{{\"hookSpecificOutput\":{{\"hookEventName\":\"PreToolUse\",\"permissionDecision\":\"deny\",\"permissionDecisionReason\":{reason}}}}}"
        );
    }
}

fn expected_identity() -> Option<String> {
    let mut arguments = env::args_os();
    arguments.next()?;
    if arguments.next()?.to_str()? != "--expected-hex" {
        return None;
    }
    let identity = decode_hex(arguments.next()?.to_str()?)?;
    if arguments.next().is_some()
        || identity.trim().is_empty()
        || identity.chars().any(char::is_control)
    {
        return None;
    }
    Some(identity)
}

fn decode_hex(value: &str) -> Option<String> {
    if value.is_empty() || !value.len().is_multiple_of(2) {
        return None;
    }
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        decoded.push(
            hex_digit(pair[0])?
                .checked_mul(16)?
                .checked_add(hex_digit(pair[1])?)?,
        );
    }
    String::from_utf8(decoded).ok()
}

fn hex_digit(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        _ => None,
    }
}

fn should_deny(input: &[u8], expected: &str) -> bool {
    let Ok(text) = std::str::from_utf8(input) else {
        return false;
    };
    let Some(Json::Object(root)) = JsonParser::new(text).parse() else {
        return false;
    };
    if string_field(&root, "tool_name") != Some("Bash") {
        return false;
    }
    let Some(Json::Object(tool_input)) = root.get("tool_input") else {
        return false;
    };
    let Some(command) = string_field(tool_input, "command") else {
        return false;
    };
    let Some(segments) = shell_segments(command) else {
        return false;
    };
    let mut deny = false;
    for segment in segments {
        match inspect_segment(&segment, expected) {
            Inspection::Uncertain => return false,
            Inspection::Deny => deny = true,
            Inspection::NotCommit | Inspection::Allow => {}
        }
    }
    deny
}

fn string_field<'a>(object: &'a BTreeMap<String, Json>, name: &str) -> Option<&'a str> {
    match object.get(name)? {
        Json::String(value) => Some(value),
        _ => None,
    }
}

enum Inspection {
    NotCommit,
    Allow,
    Deny,
    Uncertain,
}

fn inspect_segment(arguments: &[String], expected: &str) -> Inspection {
    if arguments.first().map(String::as_str) != Some("git") {
        return Inspection::NotCommit;
    }
    let mut index = 1;
    while arguments.get(index).map(String::as_str) == Some("-C") {
        let Some(path) = arguments.get(index + 1) else {
            return Inspection::Uncertain;
        };
        if path.is_empty() {
            return Inspection::Uncertain;
        }
        index += 2;
    }
    if arguments.get(index).map(String::as_str) != Some("commit") {
        return Inspection::NotCommit;
    }
    index += 1;
    let mut visible = Vec::new();
    while index < arguments.len() {
        let argument = arguments[index].as_str();
        match argument {
            "-m" | "--message" | "--trailer" => {
                let Some(value) = arguments.get(index + 1) else {
                    return Inspection::Uncertain;
                };
                if argument == "--trailer" {
                    match trailer_argument(value, expected) {
                        Trailer::Match => visible.push(true),
                        Trailer::Mismatch => visible.push(false),
                        Trailer::Other => {}
                        Trailer::Uncertain => return Inspection::Uncertain,
                    }
                } else {
                    visible.extend(message_trailers(value, expected));
                }
                index += 2;
            }
            "-F" | "--file" | "-C" | "--reuse-message" | "-c" | "--reedit-message" | "-t"
            | "--template" => {
                return Inspection::Uncertain;
            }
            "--" => break,
            value if value.starts_with("--message=") => {
                visible.extend(message_trailers(&value[10..], expected));
                index += 1;
            }
            value if value.starts_with("--trailer=") => {
                match trailer_argument(&value[10..], expected) {
                    Trailer::Match => visible.push(true),
                    Trailer::Mismatch => visible.push(false),
                    Trailer::Other => {}
                    Trailer::Uncertain => return Inspection::Uncertain,
                }
                index += 1;
            }
            value if is_indirect_message_option(value) => return Inspection::Uncertain,
            value if option_takes_value(value) => {
                if arguments.get(index + 1).is_none() {
                    return Inspection::Uncertain;
                }
                index += 2;
            }
            value
                if option_has_value(value) || is_commit_flag(value) || !value.starts_with('-') =>
            {
                index += 1;
            }
            _ => return Inspection::Uncertain,
        }
    }
    if visible.iter().any(|matches| !matches) {
        Inspection::Deny
    } else {
        Inspection::Allow
    }
}

fn is_indirect_message_option(value: &str) -> bool {
    [
        "--file=",
        "--reuse-message=",
        "--reedit-message=",
        "--template=",
        "--fixup=",
        "--squash=",
    ]
    .iter()
    .any(|prefix| value.starts_with(prefix))
        || matches!(value, "--fixup" | "--squash")
}

fn option_takes_value(value: &str) -> bool {
    matches!(
        value,
        "--author"
            | "--date"
            | "--cleanup"
            | "--gpg-sign"
            | "-S"
            | "--untracked-files"
            | "-u"
            | "--pathspec-from-file"
    )
}

fn option_has_value(value: &str) -> bool {
    [
        "--author=",
        "--date=",
        "--cleanup=",
        "--gpg-sign=",
        "--untracked-files=",
        "--pathspec-from-file=",
    ]
    .iter()
    .any(|prefix| value.starts_with(prefix))
        || (value.starts_with("-S") && value.len() > 2)
}

fn is_commit_flag(value: &str) -> bool {
    matches!(
        value,
        "-a" | "--all"
            | "--amend"
            | "--no-edit"
            | "--allow-empty"
            | "--allow-empty-message"
            | "--signoff"
            | "-s"
            | "--verbose"
            | "-v"
            | "--quiet"
            | "-q"
            | "--dry-run"
            | "--status"
            | "--short"
            | "--branch"
            | "--porcelain"
            | "--long"
            | "--no-verify"
            | "-n"
            | "--no-post-rewrite"
            | "--include"
            | "-i"
            | "--only"
            | "-o"
            | "--reset-author"
            | "--pathspec-file-nul"
    )
}

fn message_trailers(message: &str, expected: &str) -> Vec<bool> {
    message
        .split('\n')
        .filter_map(|line| {
            let line = line
                .strip_suffix('\r')
                .unwrap_or(line)
                .trim_matches([' ', '\t']);
            let (key, value) = line.split_once(':')?;
            key.trim_matches([' ', '\t'])
                .eq_ignore_ascii_case(TRAILER_KEY)
                .then(|| value.trim_matches([' ', '\t']) == expected)
        })
        .collect()
}

enum Trailer {
    Match,
    Mismatch,
    Other,
    Uncertain,
}

fn trailer_argument(value: &str, expected: &str) -> Trailer {
    let value = value.trim_matches([' ', '\t']);
    let separator = value.find([':', '=']);
    let Some(separator) = separator else {
        return if value.eq_ignore_ascii_case(TRAILER_KEY) {
            Trailer::Uncertain
        } else {
            Trailer::Other
        };
    };
    let key = value[..separator].trim_matches([' ', '\t']);
    if !key.eq_ignore_ascii_case(TRAILER_KEY) {
        return Trailer::Other;
    }
    if value[separator + 1..].trim_matches([' ', '\t']) == expected {
        Trailer::Match
    } else {
        Trailer::Mismatch
    }
}

fn shell_segments(command: &str) -> Option<Vec<Vec<String>>> {
    let mut segments = Vec::new();
    let mut current = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut chars = command.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            ' ' | '\t' | '\r' => finish_word(&mut current, &mut word, &mut started)?,
            '\n' | ';' => finish_segment(&mut segments, &mut current, &mut word, &mut started)?,
            '&' => {
                if chars.next() != Some('&') {
                    return None;
                }
                finish_segment(&mut segments, &mut current, &mut word, &mut started)?;
            }
            '|' => {
                if chars.peek() == Some(&'|') {
                    chars.next();
                }
                finish_segment(&mut segments, &mut current, &mut word, &mut started)?;
            }
            '\'' => {
                started = true;
                loop {
                    match chars.next()? {
                        '\'' => break,
                        value => word.push(value),
                    }
                }
            }
            '"' => {
                started = true;
                loop {
                    match chars.next()? {
                        '"' => break,
                        '$' | '`' => return None,
                        '\\' => match chars.next()? {
                            '\n' => {}
                            value @ ('\\' | '"') => word.push(value),
                            '$' | '`' => return None,
                            value => {
                                word.push('\\');
                                word.push(value);
                            }
                        },
                        value if value.is_control() && value != '\n' => return None,
                        value => word.push(value),
                    }
                }
            }
            '\\' => {
                started = true;
                match chars.next()? {
                    '\n' => {}
                    value => word.push(value),
                }
            }
            '#' if !started => {
                for value in chars.by_ref() {
                    if value == '\n' {
                        break;
                    }
                }
                finish_segment(&mut segments, &mut current, &mut word, &mut started)?;
            }
            '$' | '`' | '<' | '>' | '(' | ')' | '{' | '}' => return None,
            '*' | '?' | '[' | ']' => return None,
            '~' if !started => return None,
            value if value.is_control() => return None,
            value => {
                started = true;
                word.push(value);
            }
        }
    }
    finish_segment(&mut segments, &mut current, &mut word, &mut started)?;
    Some(segments)
}

fn finish_word(current: &mut Vec<String>, word: &mut String, started: &mut bool) -> Option<()> {
    if *started {
        if current.len() >= MAX_SHELL_TOKENS {
            return None;
        }
        current.push(std::mem::take(word));
        *started = false;
    }
    Some(())
}

fn finish_segment(
    segments: &mut Vec<Vec<String>>,
    current: &mut Vec<String>,
    word: &mut String,
    started: &mut bool,
) -> Option<()> {
    finish_word(current, word, started)?;
    if !current.is_empty() {
        if segments.len() >= MAX_SHELL_TOKENS {
            return None;
        }
        segments.push(std::mem::take(current));
    }
    Some(())
}

#[derive(Debug)]
enum Json {
    Null,
    Bool,
    Number,
    String(String),
    Array,
    Object(BTreeMap<String, Json>),
}

struct JsonParser<'a> {
    source: &'a str,
    offset: usize,
}

impl<'a> JsonParser<'a> {
    fn new(source: &'a str) -> Self {
        Self { source, offset: 0 }
    }

    fn parse(mut self) -> Option<Json> {
        let value = self.value(0)?;
        self.whitespace();
        (self.offset == self.source.len()).then_some(value)
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > MAX_JSON_DEPTH {
            return None;
        }
        self.whitespace();
        match self.peek()? {
            b'n' => self.keyword("null", Json::Null),
            b't' => self.keyword("true", Json::Bool),
            b'f' => self.keyword("false", Json::Bool),
            b'"' => self.string().map(Json::String),
            b'[' => self.array(depth + 1),
            b'{' => self.object(depth + 1),
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }

    fn object(&mut self, depth: usize) -> Option<Json> {
        self.take(b'{')?;
        self.whitespace();
        let mut values = BTreeMap::new();
        if self.take(b'}').is_some() {
            return Some(Json::Object(values));
        }
        loop {
            self.whitespace();
            let key = self.string()?;
            self.whitespace();
            self.take(b':')?;
            if values.insert(key, self.value(depth)?).is_some() {
                return None;
            }
            self.whitespace();
            if self.take(b'}').is_some() {
                return Some(Json::Object(values));
            }
            self.take(b',')?;
        }
    }

    fn array(&mut self, depth: usize) -> Option<Json> {
        self.take(b'[')?;
        self.whitespace();
        if self.take(b']').is_some() {
            return Some(Json::Array);
        }
        loop {
            self.value(depth)?;
            self.whitespace();
            if self.take(b']').is_some() {
                return Some(Json::Array);
            }
            self.take(b',')?;
        }
    }

    fn string(&mut self) -> Option<String> {
        self.take(b'"')?;
        let mut value = String::new();
        loop {
            let byte = self.peek()?;
            match byte {
                b'"' => {
                    self.offset += 1;
                    return Some(value);
                }
                b'\\' => {
                    self.offset += 1;
                    match self.next()? {
                        b'"' => value.push('"'),
                        b'\\' => value.push('\\'),
                        b'/' => value.push('/'),
                        b'b' => value.push('\u{0008}'),
                        b'f' => value.push('\u{000c}'),
                        b'n' => value.push('\n'),
                        b'r' => value.push('\r'),
                        b't' => value.push('\t'),
                        b'u' => value.push(self.unicode_escape()?),
                        _ => return None,
                    }
                }
                0x00..=0x1f => return None,
                _ => {
                    let character = self.source[self.offset..].chars().next()?;
                    value.push(character);
                    self.offset += character.len_utf8();
                }
            }
        }
    }

    fn unicode_escape(&mut self) -> Option<char> {
        let first = self.hex_quad()?;
        let scalar = if (0xd800..=0xdbff).contains(&first) {
            self.take(b'\\')?;
            self.take(b'u')?;
            let second = self.hex_quad()?;
            if !(0xdc00..=0xdfff).contains(&second) {
                return None;
            }
            0x10000 + ((u32::from(first) - 0xd800) << 10) + (u32::from(second) - 0xdc00)
        } else if (0xdc00..=0xdfff).contains(&first) {
            return None;
        } else {
            u32::from(first)
        };
        char::from_u32(scalar)
    }

    fn hex_quad(&mut self) -> Option<u16> {
        let mut value = 0_u16;
        for _ in 0..4 {
            value = value
                .checked_mul(16)?
                .checked_add(u16::from(match self.next()? {
                    digit @ b'0'..=b'9' => digit - b'0',
                    digit @ b'a'..=b'f' => digit - b'a' + 10,
                    digit @ b'A'..=b'F' => digit - b'A' + 10,
                    _ => return None,
                }))?;
        }
        Some(value)
    }

    fn number(&mut self) -> Option<Json> {
        let start = self.offset;
        self.take(b'-');
        match self.peek()? {
            b'0' => self.offset += 1,
            b'1'..=b'9' => {
                self.offset += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.offset += 1;
                }
            }
            _ => return None,
        }
        if self.take(b'.').is_some() {
            let before = self.offset;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.offset += 1;
            }
            if self.offset == before {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.offset += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.offset += 1;
            }
            let before = self.offset;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.offset += 1;
            }
            if self.offset == before {
                return None;
            }
        }
        (self.offset > start).then_some(Json::Number)
    }

    fn keyword(&mut self, keyword: &str, value: Json) -> Option<Json> {
        self.source[self.offset..].starts_with(keyword).then(|| {
            self.offset += keyword.len();
            value
        })
    }

    fn whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.offset += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.offset).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let value = self.peek()?;
        self.offset += 1;
        Some(value)
    }

    fn take(&mut self, expected: u8) -> Option<u8> {
        (self.peek()? == expected).then(|| {
            self.offset += 1;
            expected
        })
    }
}

fn json_string(value: &str) -> String {
    let mut output = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            value if value.is_control() => {
                output.push_str(&format!("\\u{:04x}", u32::from(value)));
            }
            value => output.push(value),
        }
    }
    output.push('"');
    output
}

#[cfg(test)]
mod tests {
    use super::should_deny;

    const EXPECTED: &str = "Dev 🦀 <dev@example.com>";

    fn event(command: &str) -> Vec<u8> {
        serde_free_json(command).into_bytes()
    }

    fn serde_free_json(command: &str) -> String {
        let escaped = command
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n");
        format!(
            "{{\"tool_name\":\"Bash\",\"tool_input\":{{\"command\":\"{escaped}\"}},\"extra\":[true,null,1]}}"
        )
    }

    #[test]
    fn exact_case_varied_unicode_quoted_and_duplicate_trailers_are_allowed() {
        for command in [
            "git commit -m 'subject\n\nCo-authored-by: Dev 🦀 <dev@example.com>'",
            "git -C /workspace commit --message=\"subject\n\ncO-aUtHoReD-bY: Dev 🦀 <dev@example.com>\"",
            "git commit --trailer 'Co-authored-by=Dev 🦀 <dev@example.com>'",
            "git commit -m 'Co-authored-by: Dev 🦀 <dev@example.com>\nCo-authored-by: Dev 🦀 <dev@example.com>'",
        ] {
            assert!(!should_deny(&event(command), EXPECTED), "{command}");
        }
    }

    #[test]
    fn wrong_empty_and_mixed_visible_trailers_are_denied() {
        for command in [
            "git commit -m 'Co-authored-by: Other <other@example.com>'",
            "git commit --trailer 'Co-authored-by:'",
            "git commit -m 'Co-authored-by: Dev 🦀 <dev@example.com>' --trailer 'Co-authored-by: Other <other@example.com>'",
        ] {
            assert!(should_deny(&event(command), EXPECTED), "{command}");
        }
    }

    #[test]
    fn absent_indirect_uncertain_alias_search_and_unrelated_commands_fail_open() {
        for command in [
            "git commit -m subject",
            "git commit -F message.txt -m 'Co-authored-by: Other <other@example.com>'",
            "git commit -m \"Co-authored-by: $AUTHOR\"",
            "g commit -m 'Co-authored-by: Other <other@example.com>'",
            "git log --grep 'Co-authored-by: Other <other@example.com>'",
            "rg 'Co-authored-by: Other <other@example.com>' .",
            "echo 'Co-authored-by: Other <other@example.com>'",
        ] {
            assert!(!should_deny(&event(command), EXPECTED), "{command}");
        }
        assert!(!should_deny(b"not-json", EXPECTED));
    }

    #[test]
    fn direct_commits_in_static_command_sequences_are_checked() {
        let command = "cd /workspace && git -C repo commit --amend -m 'subject\n\nCo-authored-by: Other <other@example.com>'";
        assert!(should_deny(&event(command), EXPECTED));
    }
}
