//! Credential masking for persisted text, matching Java `PersistenceSanitizer`.
//!
//! Patterns run in source order, before each structural-escape canonicalization pass.
//! Percent decoding is only a bounded view of names and delimiters: decoded secret
//! bytes are never copied to the result. Exhausted scan/canonicalization bounds or
//! regex matching errors fail closed rather than returning partially sanitized text.
//!
//! Unlike Java, canonicalization only rewrites the result when it exposes a credential
//! the text as written hid behind escapes. Otherwise the first pass's result is kept,
//! so `\\server\share`, `\u0041` and `\"` stay as typed instead of being decoded.
//!
//! Also unlike Java, a value written between escaped quotes (`password=\"a b\"`,
//! `-pw \"a b\"`) is masked up to the closing escaped quote, an unquoted value goes on
//! through quoted text joined to it the way a launch argument does (`password=a"b c"`,
//! `password=a\" b, c\"`, `password%3Da"b c"`), and `\u0025` decodes to `%` so a
//! percent-encoded assignment hidden behind it is found. Java masked only the text before
//! the first escape, quote or space and left the rest of the value visible. A setting in a
//! comma-separated list (`maxVisits=5,password=a b,rules=chinese`) is masked up to the next
//! setting, but not past an escaped quote that closes it or, outside quoted text, past the
//! space that ends its launch argument (`password=a -model x,y.bin`), where Java masked on to
//! the next comma.

use std::borrow::Cow;
use std::sync::LazyLock;

use fancy_regex::Regex;

pub const FAILURE_MARKER: &str = "[redaction-failed]";
const REDACTED: &str = "<redacted>";
// Masking passes write this Unicode noncharacter in place of a value and `sanitize` turns it into
// `REDACTED` once all passes ran, so a pass can tell a value an earlier pass masked from raw text
// that reads `<redacted>`.
const MASK: &str = "\u{FDD0}";
// The percent scan writes this noncharacter for a masked value that quoted text may be joined to;
// `redact_joinable_values` turns it into `MASK` once the other rules ran. Input holding either
// noncharacter has it replaced by U+FFFD first.
const JOINABLE: &str = "\u{FDD1}";
const MARKERS: [char; 2] = ['\u{FDD0}', '\u{FDD1}'];
const MAX_CANONICALIZATION_PASSES: usize = 16;
const MAX_PERCENT_ENCODING_LAYERS: usize = 4;
const MAX_PERCENT_ENCODING_SCAN_LAYERS: usize = 64;
const MAX_CREDENTIAL_NAME_CHARS: usize = 64;
const CREDENTIAL_NAME: &str = r"(?:pw|password|passwd|token|secret|connectPassword|zhizi-account-token|zz-socketio-token|machine[-_]?key|(?:x[-_]?)?api[-_]?key|(?:x[-_]?)?access[-_]?token|refresh[-_]?token|client[-_]?secret)";
const HEADER_NAME: &str = r"(?:proxy-authorization|authorization|set-cookie|cookie)";
// Query keys whose value is a credential (`?api_key=…&`).
const QUERY_KEY: &str = r"(?:token|key|secret|password|(?:x[-_]?)?api[-_]?key|(?:x[-_]?)?access[-_]?token|refresh[-_]?token|client[-_]?secret)";
// A value between escaped quotes, read the way canonicalization would decode it: a run of n
// backslashes before a quote decodes to n/2 backslashes and a quote, so the value ends where
// n is 1, 5, 9, … (the decoded quote is not itself escaped) and goes on through `\\\"` (an
// escaped quote inside it) and an unescaped quote. It never ends before the quote
// canonicalization ends it at, and not after it for text written with one level of escapes.
const ESCAPED_DOUBLE_CHARS: &str = r#"(?>\\\\\\\\|\\\\\\["']|\\\\|(?!\\")[\s\S])*"#;
const ESCAPED_SINGLE_CHARS: &str = r#"(?>\\\\\\\\|\\\\\\["']|\\\\|(?!\\')[\s\S])*"#;

struct Rule {
    pattern: Regex,
    replacement: String,
}

impl Rule {
    fn new(pattern: &str, replacement: &str) -> Self {
        Self {
            pattern: compile(pattern),
            replacement: replacement.replace("{MASK}", MASK),
        }
    }

    fn apply(&self, safe: &mut Cow<'_, str>) -> Result<(), ()> {
        // Unlike replace_all, try_replacen reports backtracking-limit failures.
        // Capture expansion preserves literal replacement metacharacters in input.
        match self.pattern.try_replacen(safe.as_ref(), 0, self.replacement.as_str()) {
            Ok(Cow::Owned(replaced)) => *safe = Cow::Owned(replaced),
            Ok(Cow::Borrowed(_)) => {}
            Err(_) => return Err(()),
        }
        Ok(())
    }
}

struct Patterns {
    command: Rule,
    before_joined: [Rule; 4],
    joined_value: Regex,
    comma_setting: Regex,
    setting_through_escapes: Regex,
    closing_follows: Regex,
    query_argument: Regex,
    after_settings: [Rule; 6],
    escaped_value: Regex,
    credential_name: Regex,
    header_name: Regex,
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| Patterns {
    command: Rule::new(
        r#"(?i)((?<![A-Za-z0-9_-])["']?(?:--?|/){NAME}["']?\s+)(?>(?:"(?>(?:\\[\s\S])|[^"\\])*(?:"|$))|(?:'(?>(?:\\[\s\S])|[^'\\])*(?:'|$))|{ESCAPED_QUOTED}|\\[\s\S]|[^ "'\\])+"#,
        "${1}{MASK}",
    ),
    before_joined: [
        Rule::new(
            r#"(?i)(?<![A-Za-z0-9_-])(["']?{HEADER}["']?\s*(?:[:=]\s*|\s+))[^\r\n]*"#,
            "${1}{MASK}",
        ),
        // A whole assignment inside quotes. A value between escaped quotes that close before the
        // outer quote is left to the next rule, which keeps a comma inside them; one that does
        // not close there runs to the outer quote. An empty value is one only where the outer
        // quote ends the word: in `"password="` and a masked value, that quote opens the value.
        Rule::new(
            r#"(?i)(?<![A-Za-z0-9_\\-])(["'])((?:--?|/)?{NAME}(?>\s*=\s*))(?!\\"(?>\\\\\\\\|\\\\\\["']|\\\\|(?!\\"|\1)[\s\S])*\\"|\\'(?>\\\\\\\\|\\\\\\["']|\\\\|(?!\\'|\1)[\s\S])*\\')(?:\\["'](?>(?:\\[\s\S])|(?!\1)[^\r\n])*|(?>(?:\\[\s\S])|(?!\1)[^,\r\n])+|(?=\1(?:[\s,]|$)))(\1|,|$)"#,
            "${1}${2}{MASK}${3}",
        ),
        // A whole assignment inside escaped quotes (`\"password=two words\" -model m`), up to the
        // next setting or the closing escaped quote where that ends the argument, also as the
        // last argument of a JSON string (`\"password=x\""`). A value holding quotes, or text
        // joined to the closing quote, leaves the value's end unclear, so such a value is masked
        // through the end of the text, as the plain quoted-assignment rule reads an unclosed one.
        Rule::new(
            r#"(?i)(?<!\\)(\\["'])((?:--?|/)?{NAME}(?>\s*=\s*))(?:(?>(?:\\(?!["'])[\s\S]|[^"'\\,\r\n])+)(?=\1{CLOSING_FOLLOWS}|,|$)|[\s\S]+)"#,
            "${1}${2}{MASK}",
        ),
        // Before the rules that read `\"` as one escaped character of a longer value: they would
        // end it at a comma or a space inside the quotes. They leave values opened by `\"` or
        // `\'` to this one, also once it has masked them.
        Rule::new(
            r#"(?i)((?<![A-Za-z0-9_-])(?:--?|/)?["']?{NAME}["']?(?![A-Za-z0-9_-])\s*(?:[=:]\s*|\s+))(?:(\\"){ESCAPED_DOUBLE}|(\\'){ESCAPED_SINGLE})"#,
            "${1}${2}${3}{MASK}${2}${3}",
        ),
    ],
    // An unquoted value directly followed by a quote, where `redact_joined_values` decides
    // whether that quote opens text joined to the value.
    joined_value: compile(
        r#"(?i)((?<![A-Za-z0-9_-])(?:--?|/)?["']?{NAME}["']?(?![A-Za-z0-9_-])\s*(?:[=:]\s*|\s+))(?>(?:\\(?!["'])|[^"'\s,;}&\\])+)(?=\\?["'])"#,
    ),
    // A credential setting in a comma-separated list, up to the next setting or, after a comma,
    // also a quote or the end; `redact_comma_settings` decides where its argument ends. A setting
    // after a comma is read first and stops at an escaped quote, which closes the list around it
    // (`\"maxVisits=5,password=x\" -model m`). The assignment prefix is atomic: giving back a
    // space after `=` would let the value start before an escaped quote the escaped-value rule
    // already masked. A value an earlier pass masked ended at its argument boundary, so it is not
    // extended to a comma in a later argument.
    comma_setting: compile(
        r#"(?i)(?:(?<=,)((?:--?|/)?{NAME}(?>\s*=\s*))(?!\\["']|{MASK})(?>\\(?!["'])[\s\S]|(?!\\["'])[^"',\r\n])+(?=[,"']|\\["']|$)|(?<![A-Za-z0-9_-])((?:--?|/)?{NAME}(?>\s*=\s*))(?!\\["']|{MASK})(?>(?:\\[\s\S])|[^"',\r\n])+(?=,))"#,
    ),
    // The first setting's value grammar, for a setting after a comma whose escaped quote does not
    // close the list: it goes on through escaped characters to the comma, a quote or the end.
    setting_through_escapes: compile(r#"^(?>(?:\\[\s\S])|[^"',\r\n])+(?=[,"']|$)"#),
    closing_follows: compile(r"^{CLOSING_FOLLOWS}"),
    query_argument: compile(r"(?i)^[?&]{QUERY_KEY}=[^&\s]*$"),
    after_settings: [
        Rule::new(
            r#"(?i)((?<![A-Za-z0-9_-])(?:--?|/)?["']?{NAME}["']?(?![A-Za-z0-9_-])\s*(?:[=:]\s*|\s+))(["'])(?>(?:\\[\s\S])|(?!\2)[\s\S])*(?:\2|$)"#,
            "${1}${2}{MASK}${2}",
        ),
        Rule::new(
            r#"(?i)((?<![A-Za-z0-9_-])(?:--?|/)?["']?{NAME}["']?(?![A-Za-z0-9_-])\s*(?:[=:]\s*|\s+))(?!\\["'])((?>\\(?!["'])|[^"'\s,;}&\\])+)"#,
            "${1}{MASK}",
        ),
        // The query value stops before the percent scan's marker, which `redact_joinable_values`
        // resolves.
        Rule::new(r"(?i)([?&]{QUERY_KEY}=)[^&\s{JOINABLE}]+", "${1}{MASK}"),
        Rule::new(r"(?i)(\b[a-z][a-z0-9+.-]*://)[^/@\s]+@", "${1}{MASK}@"),
        Rule::new(r#"(?i)(?<![A-Za-z0-9_-])(bearer\s+)[^\s,;"'<>}\]]+"#, "${1}{MASK}"),
        Rule::new(r"(?i)(?<![A-Za-z0-9_-])(basic\s+)[A-Za-z0-9+/=_-]+", "${1}{MASK}"),
    ],
    escaped_value: compile(r"^{ESCAPED_QUOTED}"),
    credential_name: compile(r"(?i)^{NAME}$"),
    header_name: compile(r"(?i)^{HEADER}$"),
});

fn compile(pattern: &str) -> Regex {
    let pattern = pattern
        // What may follow a closing escaped quote that ends an argument: a space, a comma, the
        // end, or the closing quote of a JSON string.
        .replace("{CLOSING_FOLLOWS}", r#"(?:[\s,]|"(?:[\s,:}\]]|$)|$)"#)
        .replace("{ESCAPED_QUOTED}", r#"(?:\\"{ESCAPED_DOUBLE}|\\'{ESCAPED_SINGLE})"#)
        .replace("{ESCAPED_DOUBLE}", r#"{ESCAPED_DOUBLE_CHARS}(?:\\"|$)"#)
        .replace("{ESCAPED_SINGLE}", r#"{ESCAPED_SINGLE_CHARS}(?:\\'|$)"#)
        .replace("{ESCAPED_DOUBLE_CHARS}", ESCAPED_DOUBLE_CHARS)
        .replace("{ESCAPED_SINGLE_CHARS}", ESCAPED_SINGLE_CHARS)
        .replace("{NAME}", CREDENTIAL_NAME)
        .replace("{HEADER}", HEADER_NAME)
        .replace("{QUERY_KEY}", QUERY_KEY)
        .replace("{MASK}", MASK)
        .replace("{JOINABLE}", JOINABLE)
        .replace(r"[\s\S]", "(?s:.)");
    // Java Pattern's default \s is ASCII, whereas Rust's default is Unicode.
    // Expand it differently inside/outside character classes, without changing
    // the any-character [\s\S] alternatives or the patterns' capture numbers.
    let mut expanded = String::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    let mut in_class = false;
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('s') if in_class => expanded.push_str(r"\x20\t\n\x0B\f\r"),
                Some('s') => expanded.push_str(r"[\x20\t\n\x0B\f\r]"),
                Some(escaped) => {
                    expanded.push('\\');
                    expanded.push(escaped);
                }
                None => expanded.push('\\'),
            }
        } else {
            if ch == '[' {
                in_class = true;
            } else if ch == ']' {
                in_class = false;
            }
            expanded.push(ch);
        }
    }
    Regex::new(&expanded).expect("static Java credential pattern must compile")
}

/// Masks credentials before text is persisted, retaining non-secret context as written.
///
/// Empty input remains empty. Encoded structural syntax is canonicalized only
/// after masking, and the canonical form is returned only when masking it found a
/// credential the written form hid; unsafe scan depth or regex evaluation returns
/// [`FAILURE_MARKER`]. The noncharacters U+FDD0 and U+FDD1, which the sanitizer uses
/// internally, are returned as U+FFFD.
pub fn sanitize(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let text = if text.contains(MARKERS) {
        Cow::Owned(text.replace(MARKERS, "\u{FFFD}"))
    } else {
        Cow::Borrowed(text)
    };
    let mut written = Cow::Borrowed(text.as_ref());
    if sanitize_canonical(&mut written).is_err() {
        return FAILURE_MARKER.to_owned();
    }
    let mut safe = Cow::Borrowed(written.as_ref());
    let mut hidden_credential = false;
    let mut passes = 1;
    while contains_encoded_syntax(&safe) {
        let canonical = canonicalize_encoded_syntax(&safe);
        if canonical == safe {
            break;
        }
        if passes == MAX_CANONICALIZATION_PASSES {
            return FAILURE_MARKER.to_owned();
        }
        passes += 1;
        let mut masked = Cow::Borrowed(canonical.as_str());
        if sanitize_canonical(&mut masked).is_err() {
            return FAILURE_MARKER.to_owned();
        }
        safe = match masked {
            Cow::Owned(masked) => {
                hidden_credential |= masked != canonical;
                Cow::Owned(masked)
            }
            Cow::Borrowed(_) => Cow::Owned(canonical),
        };
    }
    // Without a hidden credential the canonical text holds the same secrets as the
    // written one, so the written form, already masked, is as safe.
    let safe = if hidden_credential {
        safe.into_owned()
    } else {
        written.into_owned()
    };
    if safe.contains(MASK) {
        safe.replace(MASK, REDACTED)
    } else {
        safe
    }
}

fn sanitize_canonical(safe: &mut Cow<'_, str>) -> Result<(), ()> {
    PATTERNS.command.apply(safe)?;
    if let Some(redacted) = redact_percent_encoded_credentials(safe)? {
        *safe = Cow::Owned(redacted);
    }
    for rule in &PATTERNS.before_joined {
        rule.apply(safe)?;
    }
    if let Some(redacted) = redact_joined_values(safe)? {
        *safe = Cow::Owned(redacted);
    }
    if let Some(redacted) = redact_comma_settings(safe)? {
        *safe = Cow::Owned(redacted);
    }
    for rule in &PATTERNS.after_settings {
        rule.apply(safe)?;
    }
    if let Some(redacted) = redact_joinable_values(safe)? {
        *safe = Cow::Owned(redacted);
    }
    Ok(())
}

/// Masks the quoted text joined to a percent-encoded assignment's value (`password%3Dabc"x y"`),
/// which the percent scan left marked [`JOINABLE`]. It runs after every other rule, so text a
/// joined part holds (another credential name, or a quote an earlier assignment's value goes on
/// through) is still read by them first.
fn redact_joinable_values(text: &str) -> Result<Option<String>, ()> {
    if !text.contains(JOINABLE) {
        return Ok(None);
    }
    let mut output = String::with_capacity(text.len());
    let mut copied_through = 0;
    while let Some(offset) = text[copied_through..].find(JOINABLE) {
        let marker = copied_through + offset;
        output.push_str(&text[copied_through..marker]);
        // A later rule may have masked the text before the marker already (`?key=…`).
        if !output.ends_with(MASK) {
            output.push_str(MASK);
        }
        copied_through = joined_value_end(text, marker + JOINABLE.len(), FirstQuote::ByStructure)?;
    }
    output.push_str(&text[copied_through..]);
    Ok(Some(output))
}

/// Masks an unquoted value and the quoted text joined to it (`password=PRE"two words"`,
/// `password=PRE\" a, b\"`) as one launch argument, through its last joined part.
fn redact_joined_values(text: &str) -> Result<Option<String>, ()> {
    let mut redacted: Option<String> = None;
    let mut copied_through = 0;
    for captures in PATTERNS.joined_value.captures_iter(text) {
        let captures = captures.map_err(|_| ())?;
        let prefix = captures.get(0).expect("whole match");
        if prefix.start() < copied_through {
            continue;
        }
        let value_start = captures.get(1).expect("assignment").end();
        let first = if &text[value_start..prefix.end()] == MASK {
            FirstQuote::AfterMasked
        } else {
            FirstQuote::ByStructure
        };
        let value_end = joined_value_end(text, prefix.end(), first)?;
        if value_end == prefix.end() {
            continue;
        }
        let output = redacted.get_or_insert_with(|| String::with_capacity(text.len()));
        output.push_str(&text[copied_through..value_start]);
        output.push_str(MASK);
        copied_through = value_end;
    }
    if let Some(output) = &mut redacted {
        output.push_str(&text[copied_through..]);
    }
    Ok(redacted)
}

/// How `joined_value_end` reads the quote right after a value.
#[derive(Clone, Copy, PartialEq)]
enum FirstQuote {
    /// Opens a joined part unless it closes the quoted text around the assignment.
    ByStructure,
    /// Follows a value a rule above already masked, which ended where that rule decided.
    AfterMasked,
    /// Opens the value of an assignment that has nothing else after its `=`.
    Opens,
}

/// Where a value joined through quoted parts from `index` ends: at the first argument boundary
/// outside quotes, or before a quote that closes text around the assignment.
///
/// A quote followed by more of the word opens a joined part. One followed by a boundary or the
/// end opens one only outside quoted text, read the way a launch command groups it: otherwise it
/// closes the text around the assignment (`"a=1,password=x" -model m`). `first` overrides that
/// reading for the quote at `index`.
fn joined_value_end(text: &str, mut index: usize, first: FirstQuote) -> Result<usize, ()> {
    let bytes = text.as_bytes();
    let mut quote = first;
    loop {
        let escaped = bytes.get(index) == Some(&b'\\');
        let after = index + usize::from(escaped) + 1;
        if !matches!(bytes.get(after - 1), Some(b'"' | b'\'')) {
            return Ok(index);
        }
        let ends_word = match bytes.get(after) {
            None => true,
            Some(b'\\') => matches!(bytes.get(after + 1), Some(b'"' | b'\'')),
            Some(&next) => is_argument_boundary(next),
        };
        let closes = ends_word
            && match quote {
                FirstQuote::ByStructure => open_quotes(text, index)[usize::from(escaped)].is_some(),
                FirstQuote::AfterMasked => true,
                FirstQuote::Opens => false,
            };
        if closes {
            return Ok(index);
        }
        quote = FirstQuote::ByStructure;
        index += if escaped {
            PATTERNS
                .escaped_value
                .find(&text[index..])
                .map_err(|_| ())?
                .ok_or(())?
                .end()
        } else {
            quoted_part_len(&bytes[index..])
        };
        while let Some(&next) = bytes.get(index) {
            let unquoted = if next == b'\\' {
                !matches!(bytes.get(index + 1), Some(b'"' | b'\''))
            } else {
                !is_argument_boundary(next)
            };
            if !unquoted {
                break;
            }
            index += 1;
        }
    }
}

/// Quotes, the whitespace Java's `\s` matches, and the separators that end an unquoted value.
fn is_argument_boundary(byte: u8) -> bool {
    matches!(
        byte,
        b'"' | b'\'' | b',' | b';' | b'}' | b'&' | b' ' | b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r'
    )
}

/// The length of `"…"` or `'…'` at the start of `bytes`, through its closing quote or the end.
fn quoted_part_len(bytes: &[u8]) -> usize {
    let mut index = 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            current if current == bytes[0] => return index + 1,
            _ => index += 1,
        }
    }
    bytes.len()
}

/// Which quotes are open at `at` on its line: `[plain, escaped once]`.
fn open_quotes(text: &str, at: usize) -> [Option<u8>; 2] {
    let mut quotes = QuoteScan {
        open: [None; 2],
        at: text[..at].rfind(['\r', '\n']).map_or(0, |line| line + 1),
    };
    quotes.advance(text.as_bytes(), at);
    quotes.open
}

/// The quotes open at a position, `[plain, escaped once]`, read the way a launch command groups
/// text: a quote of the other kind inside an open one is literal, quotes escaped once (`\"`) pair
/// separately from plain ones, and a line break closes them all.
#[derive(Clone, Copy, Default)]
struct QuoteScan {
    open: [Option<u8>; 2],
    at: usize,
}

impl QuoteScan {
    /// Moves the scan forward to `to`.
    fn advance(&mut self, bytes: &[u8], to: usize) {
        let mut index = self.at;
        while index < to {
            let level = match bytes[index] {
                b'\r' | b'\n' => {
                    self.open = [None; 2];
                    index += 1;
                    continue;
                }
                b'\\' => {
                    let run = bytes[index..to].iter().take_while(|&&byte| byte == b'\\').count();
                    index += run;
                    if run % 2 == 0 || index == to || !matches!(bytes[index], b'"' | b'\'') {
                        continue;
                    }
                    1
                }
                b'"' | b'\'' => 0,
                _ => {
                    index += 1;
                    continue;
                }
            };
            let quote = bytes[index];
            self.open[level] = match self.open[level] {
                None => Some(quote),
                Some(opened) if opened == quote => None,
                other => other,
            };
            index += 1;
        }
        self.at = self.at.max(to);
    }
}

/// Masks a credential setting in a comma-separated list (`maxVisits=5,password=x,rules=chinese`)
/// through the end of its launch argument.
fn redact_comma_settings(text: &str) -> Result<Option<String>, ()> {
    let bytes = text.as_bytes();
    let mut redacted: Option<String> = None;
    let mut copied_through = 0;
    let mut quotes = QuoteScan::default();
    while let Some(captures) = PATTERNS
        .comma_setting
        .captures_from_pos(text, copied_through)
        .map_err(|_| ())?
    {
        let after_comma = captures.get(1);
        let value_start = after_comma.or_else(|| captures.get(2)).expect("assignment").end();
        let mut end = captures.get(0).expect("whole match").end();
        quotes.advance(bytes, value_start);
        if after_comma.is_some() && bytes.get(end) == Some(&b'\\') {
            // Only an escaped quote that closes the escaped quote around the list and ends its
            // argument ends the value (`\"maxVisits=5,password=x\" -model m`); inside other quoting
            // or with text joined to it, it belongs to the value, which then goes on through
            // escaped characters as the first setting's does.
            let mut at_end = quotes;
            at_end.advance(bytes, end);
            let closes_list = at_end.open[1] == bytes.get(end + 1).copied()
                && PATTERNS.closing_follows.is_match(&text[end + 2..]).map_err(|_| ())?;
            if !closes_list {
                if let Some(through) = PATTERNS
                    .setting_through_escapes
                    .find(&text[value_start..])
                    .map_err(|_| ())?
                {
                    end = value_start + through.end();
                }
            }
        }
        let value_end = setting_value_end(text, value_start, end, quotes)?;
        let output = redacted.get_or_insert_with(|| String::with_capacity(text.len()));
        output.push_str(&text[copied_through..value_start]);
        output.push_str(MASK);
        copied_through = value_end;
    }
    if let Some(output) = &mut redacted {
        output.push_str(&text[copied_through..]);
    }
    Ok(redacted)
}

/// The whitespace Java's `\s` matches within a line.
const SPACES: [char; 4] = [' ', '\t', '\x0B', '\x0C'];

/// Where a setting's value matched from `start` up to `end` ends, given the quotes open at
/// `start`. The launcher splits unquoted arguments at ASCII spaces, so the value ends at such a
/// space outside quotes when a launch option and its argument follow on the same line, before a
/// comma that ends the match (`password=abc -model a,b.bin`, `password=abc -model "m b.bin"`),
/// unless the value runs on to the next setting or the end of the text the way one argument's
/// settings do. Any other space stays in the value (`password=two words,maxVisits=5`,
/// `password=abc def,ghi`).
///
/// An argument of the value that ends in `=` or `:` (`?key=`, `token:`) is an assignment whose own
/// value follows: the value is not ended before it, and when the match stopped at a quote, the
/// quoted text joined there is masked with it, then the value goes on as before. A value holding
/// text an earlier pass masked is not ended at a space, as that text may have held a quote. A last
/// argument that is a query credential (`?api_key=…`) is left to the query rule, whose value goes
/// on past the comma.
fn setting_value_end(text: &str, mut start: usize, mut end: usize, mut quotes: QuoteScan) -> Result<usize, ()> {
    let bytes = text.as_bytes();
    loop {
        let rest = &text[end..];
        if rest.is_empty() || rest.strip_prefix(',').is_some_and(starts_setting) {
            return Ok(end);
        }
        let line_end = text[start..end].find(['\r', '\n']).map_or(end, |offset| start + offset);
        let masked_at = text[start..line_end]
            .find(MASK)
            .map_or(line_end, |offset| start + offset);
        // An argument may begin at the quote that ended the match, not after a comma or line
        // break; `starts_launch_option` reads no further than that argument's first character.
        let argument_limit = if line_end < end || rest.starts_with(',') {
            line_end
        } else {
            text.len()
        };
        let mut last_space = None;
        let mut index = start;
        while let Some(offset) = text[index..line_end].find(' ') {
            let space = index + offset;
            let awaits_value = text[index..space].ends_with(['=', ':']);
            index = space + bytes[space..line_end].iter().take_while(|&&byte| byte == b' ').count();
            quotes.advance(bytes, space);
            last_space = Some(space);
            if quotes.open == [None; 2]
                && masked_at > space
                && !awaits_value
                && starts_launch_option(&text[index..argument_limit])
            {
                return Ok(space);
            }
        }
        // Ending the value before a query credential masks no less: the query rule masks its
        // value through the comma.
        if let Some(space) = last_space.filter(|_| rest.starts_with(',') && line_end == end) {
            if PATTERNS.query_argument.is_match(&text[index..end]).map_err(|_| ())? {
                return Ok(space);
            }
        }
        if !(rest.starts_with(['"', '\'']) && text[start..end].trim_end_matches(' ').ends_with(['=', ':'])) {
            return Ok(end);
        }
        let joined_end = joined_value_end(text, end, FirstQuote::Opens)?;
        let Some(through) = PATTERNS
            .setting_through_escapes
            .find(&text[joined_end..])
            .map_err(|_| ())?
        else {
            return Ok(joined_end);
        };
        quotes.advance(bytes, joined_end);
        start = joined_end;
        end = joined_end + through.end();
    }
}

/// Whether `text` starts with a launch option (`-model`, `--config`), an ASCII space and the
/// option's argument, which is neither another option nor a value a rule already masked.
fn starts_launch_option(text: &str) -> bool {
    let Some(name) = text.strip_prefix("--").or_else(|| text.strip_prefix('-')) else {
        return false;
    };
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return false;
    }
    let after_name = name.trim_start_matches(is_name_character);
    let Some(argument) = after_name.strip_prefix(' ') else {
        return false;
    };
    argument
        .trim_start_matches(' ')
        .starts_with(|c: char| c != '-' && !c.is_whitespace() && !MASK.starts_with(c))
}

/// Whether `text` starts with a setting's name and `=`, after optional spaces.
fn starts_setting(text: &str) -> bool {
    let text = text.trim_start_matches(SPACES);
    let name_len = text.len() - text.trim_start_matches(is_name_character).len();
    name_len > 0 && text[name_len..].trim_start_matches(SPACES).starts_with('=')
}

#[derive(Clone, Copy)]
struct DecodedCharacter {
    value: char,
    end: usize,
    encoded: bool,
    // Java records this threshold but still scans/masks deeper prefixes until
    // the absolute scan bound. Exceeding four layers alone must not fail open.
    _over_depth: bool,
}

const END: DecodedCharacter = DecodedCharacter {
    value: '\0',
    end: 0,
    encoded: false,
    _over_depth: false,
};

fn decoded_character_at(text: &str, index: usize) -> Result<DecodedCharacter, ()> {
    let Some(value) = text.get(index..).and_then(|rest| rest.chars().next()) else {
        return Ok(END);
    };
    if value != '%' {
        return Ok(DecodedCharacter {
            value,
            end: index + value.len_utf8(),
            ..END
        });
    }
    let mut digits = index + 1;
    let mut layers = 1;
    while digits + 3 < text.len() && hex_byte(text, digits) == Some(b'%') {
        if layers >= MAX_PERCENT_ENCODING_SCAN_LAYERS {
            return Err(());
        }
        digits += 2;
        layers += 1;
    }
    match hex_byte(text, digits) {
        Some(decoded) if decoded.is_ascii() => Ok(DecodedCharacter {
            value: char::from(decoded),
            end: digits + 2,
            encoded: true,
            _over_depth: layers > MAX_PERCENT_ENCODING_LAYERS,
        }),
        _ => Ok(DecodedCharacter {
            value: '%',
            end: index + 1,
            ..END
        }),
    }
}

fn hex_byte(text: &str, digits: usize) -> Option<u8> {
    let bytes = text.as_bytes().get(digits..digits.checked_add(2)?)?;
    let high = char::from(bytes[0]).to_digit(16)?;
    let low = char::from(bytes[1]).to_digit(16)?;
    Some(((high << 4) | low) as u8)
}

fn is_name_character(value: char) -> bool {
    value.is_ascii_alphanumeric() || value == '_' || value == '-'
}

// Character.isWhitespace excludes the nonbreaking Unicode spaces that Rust's
// char::is_whitespace includes, and includes the Java information separators.
fn java_whitespace(value: char) -> bool {
    matches!(value, '\u{0009}'..='\u{000d}' | '\u{001c}'..='\u{0020}' | '\u{1680}' | '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{205f}' | '\u{3000}')
}

fn credential_boundary_at(text: &str, start: usize) -> Option<bool> {
    let Some(previous) = text[..start].chars().next_back() else {
        return Some(false);
    };
    if !is_name_character(previous) {
        return Some(false);
    }
    for layers in 1..=MAX_PERCENT_ENCODING_SCAN_LAYERS {
        let Some(encoded_start) = start.checked_sub(1 + layers * 2) else {
            break;
        };
        // Java ignores a limit-exceeded view while looking backward for a
        // boundary. Forward prefix/value scanning owns fail-closed decisions.
        let decoded = decoded_character_at(text, encoded_start).unwrap_or(END);
        if decoded.encoded && decoded.end == start {
            return (!is_name_character(decoded.value)).then_some(true);
        }
    }
    None
}

struct PercentCredentialPrefix {
    end: usize,
    header: bool,
}

fn percent_credential_prefix_at(text: &str, start: usize) -> Result<Option<PercentCredentialPrefix>, ()> {
    let Some(mut encoded) = credential_boundary_at(text, start) else {
        return Ok(None);
    };
    let mut index = start;
    let mut next = decoded_character_at(text, index)?;
    if matches!(next.value, '"' | '\'') {
        encoded |= next.encoded;
        index = next.end;
    }
    // Credential names are bounded ASCII; no heap allocation per scan position.
    let mut name = [0_u8; MAX_CREDENTIAL_NAME_CHARS];
    let mut name_len = 0;
    while index < text.len() && name_len < MAX_CREDENTIAL_NAME_CHARS {
        next = decoded_character_at(text, index)?;
        if !is_name_character(next.value) {
            break;
        }
        name[name_len] = next.value as u8;
        name_len += 1;
        encoded |= next.encoded;
        index = next.end;
    }
    if name_len == 0 {
        return Ok(None);
    }
    next = decoded_character_at(text, index)?;
    if is_name_character(next.value) {
        return Ok(None);
    }
    if matches!(next.value, '"' | '\'') {
        encoded |= next.encoded;
        index = next.end;
    }
    let name = std::str::from_utf8(&name[..name_len]).expect("credential names are ASCII");
    let header = PATTERNS.header_name.is_match(name).map_err(|_| ())?;
    let credential = PATTERNS.credential_name.is_match(name).map_err(|_| ())?;
    if !header && !credential {
        return Ok(None);
    }
    let mut had_whitespace = false;
    while index < text.len() {
        next = decoded_character_at(text, index)?;
        if !java_whitespace(next.value) {
            break;
        }
        had_whitespace = true;
        encoded |= next.encoded;
        index = next.end;
    }
    next = decoded_character_at(text, index)?;
    if matches!(next.value, '=' | ':') {
        encoded |= next.encoded;
        index = next.end;
        while index < text.len() {
            next = decoded_character_at(text, index)?;
            if !java_whitespace(next.value) {
                break;
            }
            encoded |= next.encoded;
            index = next.end;
        }
    } else if !had_whitespace {
        return Ok(None);
    }
    Ok(encoded.then_some(PercentCredentialPrefix { end: index, header }))
}

fn is_unquoted_delimiter(value: char) -> bool {
    matches!(value, '"' | '\'' | ',' | ';' | '}' | '&') || java_whitespace(value)
}

/// Where the value after `prefix` ends, and the quote around it (`"`, `'`, `\"`, `\'` or none)
/// that the masked value keeps.
fn credential_value_end<'a>(text: &'a str, prefix: &PercentCredentialPrefix) -> Result<Option<(usize, &'a str)>, ()> {
    let start = prefix.end;
    let Some(first) = text.get(start..).and_then(|rest| rest.chars().next()) else {
        return Ok(None);
    };
    if matches!(first, '\r' | '\n') {
        return Ok(None);
    }
    if prefix.header {
        return Ok(Some((text[start..].find(['\r', '\n']).map_or(text.len(), |end| start + end), "")));
    }
    if matches!(first, '"' | '\'') {
        let mut chars = text[start + 1..].char_indices();
        while let Some((offset, current)) = chars.next() {
            if current == '\\' {
                chars.next();
            } else if current == first {
                return Ok(Some((start + 1 + offset + 1, &text[start..start + 1])));
            }
        }
        return Ok(Some((text.len(), &text[start..start + 1])));
    }
    if let Some(escaped) = PATTERNS.escaped_value.find(&text[start..]).map_err(|_| ())? {
        return Ok(Some((start + escaped.end(), &text[start..start + 2])));
    }
    if is_unquoted_delimiter(first) {
        return Ok(None);
    }
    // Quoted text joined to an unquoted value is masked once the other rules ran: see
    // `redact_joinable_values`. In a run of backslashes before a quote, pairs are escaped
    // backslashes of the value and an odd one left over escapes the quote.
    let bytes = text.as_bytes();
    let mut index = start;
    while index < text.len() {
        if bytes[index] == b'\\' {
            let run = bytes[index..].iter().take_while(|&&byte| byte == b'\\').count();
            if run % 2 == 1 && matches!(bytes.get(index + run), Some(b'"' | b'\'')) {
                return Ok(Some((index + run - 1, "")));
            }
            index += run;
            continue;
        }
        let current = text[index..].chars().next().expect("index in text");
        if is_unquoted_delimiter(current) {
            break;
        }
        index += current.len_utf8();
    }
    Ok(Some((index, "")))
}

fn redact_percent_encoded_credentials(text: &str) -> Result<Option<String>, ()> {
    if !text.contains('%') {
        return Ok(None);
    }
    let mut redacted: Option<String> = None;
    let mut copied_through = 0;
    let mut index = 0;
    while index < text.len() {
        if text.as_bytes()[index] == b'%' {
            decoded_character_at(text, index)?;
        }
        let Some(prefix) = percent_credential_prefix_at(text, index)? else {
            index += text[index..].chars().next().expect("index in text").len_utf8();
            continue;
        };
        let Some((value_end, quote)) = credential_value_end(text, &prefix)? else {
            index += text[index..].chars().next().expect("index in text").len_utf8();
            continue;
        };
        let output = redacted.get_or_insert_with(|| String::with_capacity(text.len()));
        output.push_str(&text[copied_through..prefix.end]);
        output.push_str(quote);
        // A quote or an escaped quote right after an unquoted value may open joined text.
        let after_value = text[value_end..].strip_prefix('\\').unwrap_or(&text[value_end..]);
        let joinable = quote.is_empty() && after_value.starts_with(['"', '\'']);
        output.push_str(if joinable { JOINABLE } else { MASK });
        output.push_str(quote);
        copied_through = value_end;
        index = value_end;
    }
    if let Some(output) = &mut redacted {
        output.push_str(&text[copied_through..]);
    }
    Ok(redacted)
}

fn contains_encoded_syntax(text: &str) -> bool {
    text.as_bytes()
        .windows(2)
        .any(|pair| pair[0] == b'\\' && matches!(pair[1], b'"' | b'\'' | b'u' | b'U'))
}

fn canonicalize_encoded_syntax(text: &str) -> String {
    let mut canonical = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let current = text[index..].chars().next().expect("index in text");
        if current != '\\' {
            canonical.push(current);
            index += current.len_utf8();
            continue;
        }
        let mut escape_end = index;
        while text.as_bytes().get(escape_end) == Some(&b'\\') {
            escape_end += 1;
        }
        let slash_count = escape_end - index;
        for _ in 0..slash_count / 2 {
            canonical.push('\\');
        }
        if slash_count % 2 == 0 {
            index = escape_end;
            continue;
        }
        match text.as_bytes().get(escape_end) {
            Some(b'"' | b'\'') => {
                canonical.push(char::from(text.as_bytes()[escape_end]));
                index = escape_end + 1;
                continue;
            }
            Some(b'u' | b'U') => {
                if let Some(decoded) = decode_structural_escape(text, escape_end + 1) {
                    canonical.push(decoded);
                    index = escape_end + 5;
                    continue;
                }
            }
            _ => {}
        }
        canonical.push('\\');
        index = escape_end;
    }
    canonical
}

fn decode_structural_escape(text: &str, digits: usize) -> Option<char> {
    let bytes = text.as_bytes().get(digits..digits.checked_add(4)?)?;
    let mut value = 0;
    for byte in bytes {
        value = value * 16 + char::from(*byte).to_digit(16)?;
    }
    match value {
        0x0009 | 0x000a | 0x000d | 0x0020 => Some(' '),
        // Lets `\u0025` reveal a percent-encoded name or delimiter to the percent scan.
        0x0025 => Some('%'),
        0x0022 => Some('"'),
        0x0027 => Some('\''),
        0x003a => Some(':'),
        0x003d => Some('='),
        0x005c => Some('\\'),
        _ if value <= 0x7f => {
            let decoded = char::from(value as u8);
            is_name_character(decoded).then_some(decoded)
        }
        _ => None,
    }
}
