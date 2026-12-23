// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Reads the Markdown that release notes are written in.
//!
//! The notes come off the network, so this keeps to what notes need: headings, lists, code, bold,
//! italics and links. Anything else is shown as it was typed. Pictures are never fetched, HTML is
//! never obeyed, and only an `https` address can be pressed.

/// More than any release has ever said. The rest is on the release's own page.
const LONGEST: usize = 32 * 1024;

/// How far one style may sit inside another before the marks are taken as plain text.
const DEEPEST: usize = 4;

/// One paragraph, heading or item of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// What it is.
    pub kind: NoteKind,
    /// What it says.
    pub spans: Vec<Span>,
}

/// What a [`Note`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    /// A heading, from 1 for the largest.
    Heading(u8),
    /// A paragraph.
    Text,
    /// An item in a list.
    Item {
        /// How many lists it is inside, from nought.
        depth: u8,
        /// Its number, in a numbered list.
        number: Option<u32>,
    },
    /// Lines of code, kept apart.
    Code,
}

/// A run of text in one style.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Span {
    /// The words.
    pub text: String,
    /// In bold.
    pub strong: bool,
    /// In italics.
    pub emphasis: bool,
    /// As code.
    pub code: bool,
    /// Where pressing it goes. Always an `https` address.
    pub link: Option<String>,
}

impl Note {
    /// The words alone.
    #[must_use]
    pub fn plain(&self) -> String {
        self.spans.iter().map(|span| span.text.as_str()).collect()
    }

    /// The first address in it, which is what pressing Enter on it opens.
    #[must_use]
    pub fn link(&self) -> Option<&str> {
        self.spans.iter().find_map(|span| span.link.as_deref())
    }

    /// The same words as inline Markdown with everything that is not one of our own styles escaped,
    /// for a text element that understands no more than that.
    #[must_use]
    pub fn inline_markdown(&self) -> String {
        let mut out = String::new();
        for span in &self.spans {
            span.write_markdown(&mut out);
        }
        out.trim().to_owned()
    }
}

/// Has no width and is neither a space nor punctuation, which is what decides whether a mark
/// counts as one.
const JOINER: char = '\u{2060}';

impl Span {
    fn write_markdown(&self, out: &mut String) {
        // A mark with a space inside it is not a mark, so the spaces go outside.
        let words = self.text.trim();
        if self.text.starts_with(char::is_whitespace) {
            out.push(' ');
        }
        if words.is_empty() {
            return;
        }
        let marks = match (self.strong, self.emphasis) {
            (true, true) => "***",
            (true, false) => "**",
            (false, true) => "*",
            (false, false) => "",
        };
        if self.link.is_some() {
            out.push('[');
        } else if !marks.is_empty() && out.ends_with('*') {
            out.push(JOINER);
        }
        // A mark between a letter and punctuation would be taken as plain text.
        let needs_joiner = |edge: Option<char>| {
            !marks.is_empty() && (self.code || edge.is_some_and(|c| !c.is_alphanumeric()))
        };
        out.push_str(marks);
        if needs_joiner(words.chars().next()) {
            out.push(JOINER);
        }
        if self.code {
            write_code(out, words);
        } else {
            escape(out, words);
        }
        if needs_joiner(words.chars().next_back()) {
            out.push(JOINER);
        }
        out.push_str(marks);
        if let Some(link) = &self.link {
            out.push_str("](<");
            out.push_str(link);
            out.push_str(">)");
        }
        if self.text.ends_with(char::is_whitespace) {
            out.push(' ');
        }
    }
}

fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
}

/// Code cannot be escaped, only fenced with more backticks than it has itself.
fn write_code(out: &mut String, text: &str) {
    let longest = text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let fence = "`".repeat(longest + 1);
    let gap = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    for part in [fence.as_str(), gap, text, gap, fence.as_str()] {
        out.push_str(part);
    }
}

/// Reads a whole set of notes.
#[must_use]
pub fn read(markdown: &str) -> Vec<Note> {
    let markdown = &markdown[..markdown.floor_char_boundary(LONGEST)];
    let mut reader = Reader::default();
    for line in without_comments(markdown).lines() {
        reader.line(line);
    }
    reader.finish()
}

/// The notes without a heading of this name and what is under it.
#[must_use]
pub fn without_section(notes: Vec<Note>, name: &str) -> Vec<Note> {
    let mut dropping = None;
    notes
        .into_iter()
        .filter(|note| {
            if let NoteKind::Heading(level) = note.kind {
                if note.plain().trim().eq_ignore_ascii_case(name) {
                    dropping = Some(level);
                } else if dropping.is_some_and(|dropped| level <= dropped) {
                    dropping = None;
                }
            }
            dropping.is_none()
        })
        .collect()
}

fn without_comments(markdown: &str) -> String {
    let mut kept = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some((before, after)) = rest.split_once("<!--") {
        kept.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, after)| after);
    }
    kept.push_str(rest);
    // Characters nobody can see, some of which turn the text after them back to front.
    kept.retain(|c| {
        matches!(c, '\n' | '\t')
            || !(c.is_control()
                || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e000}'..='\u{f8ff}'))
    });
    kept
}

#[derive(Default)]
struct Reader {
    notes: Vec<Note>,
    /// What is being gathered, whose lines run on until something else begins.
    open: Option<(NoteKind, String)>,
    /// The fence that ends the code being read.
    fence: Option<String>,
    /// How far in each list that is open sits.
    lists: Vec<usize>,
}

impl Reader {
    fn line(&mut self, line: &str) {
        let trimmed = line.trim();
        if let Some(fence) = &self.fence {
            if trimmed.starts_with(fence.as_str()) {
                self.fence = None;
                self.close();
            } else if let Some((_, text)) = &mut self.open {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(line.trim_end());
            }
            return;
        }
        if trimmed.is_empty() {
            self.close();
            return;
        }
        if let Some(mark) = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m)) {
            self.begin(NoteKind::Code, "");
            self.fence = Some(mark.to_owned());
            return;
        }
        if let Some((level, text)) = heading(trimmed) {
            self.lists.clear();
            self.begin(NoteKind::Heading(level), text);
            self.close();
            return;
        }
        if is_rule(trimmed) {
            self.lists.clear();
            self.close();
            return;
        }
        let indent = indent(line);
        if let Some((number, text)) = item(trimmed) {
            self.lists.retain(|at| *at < indent);
            let depth = u8::try_from(self.lists.len()).unwrap_or(u8::MAX).min(3);
            self.lists.push(indent);
            self.begin(NoteKind::Item { depth, number }, text);
            return;
        }
        match &mut self.open {
            Some((_, text)) => {
                text.push(' ');
                text.push_str(trimmed);
            }
            None => {
                if indent == 0 {
                    self.lists.clear();
                }
                self.begin(NoteKind::Text, trimmed.trim_start_matches(['>', ' ']));
            }
        }
    }

    fn begin(&mut self, kind: NoteKind, text: &str) {
        self.close();
        self.open = Some((kind, text.to_owned()));
    }

    fn close(&mut self) {
        let Some((kind, text)) = self.open.take() else {
            return;
        };
        let spans = if kind == NoteKind::Code {
            vec![Span {
                text,
                ..Span::default()
            }]
        } else {
            inline(&text)
        };
        if spans.iter().any(|span| !span.text.trim().is_empty()) {
            self.notes.push(Note { kind, spans });
        }
    }

    fn finish(mut self) -> Vec<Note> {
        self.close();
        self.notes
    }
}

fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let text = line.trim_start_matches('#');
    let level = line.len() - text.len();
    if !(1..=6).contains(&level) || !text.starts_with(' ') {
        return None;
    }
    let text = text.trim().trim_end_matches('#').trim_end();
    u8::try_from(level).ok().map(|level| (level, text))
}

fn is_rule(line: &str) -> bool {
    ['-', '*', '_'].into_iter().any(|mark| {
        line.chars().filter(|c| *c == mark).count() >= 3
            && line.chars().all(|c| c == mark || c == ' ')
    })
}

/// The number of a list item, if it has one, and its text.
fn item(line: &str) -> Option<(Option<u32>, &str)> {
    if let Some(text) = ["- ", "* ", "+ "]
        .into_iter()
        .find_map(|mark| line.strip_prefix(mark))
    {
        return Some((None, text.trim_start()));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let text = line[digits..]
        .strip_prefix(". ")
        .or_else(|| line[digits..].strip_prefix(") "))?;
    // Longer than this is a year or a count at the start of a sentence.
    let number = (1..=3).contains(&digits).then(|| line[..digits].parse())?;
    Some((number.ok(), text.trim_start()))
}

/// The styles around the text being read.
#[derive(Clone, Default)]
struct Style {
    strong: bool,
    emphasis: bool,
    link: Option<String>,
    depth: usize,
}

fn inline(text: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    read_inline(text, &Style::default(), &mut spans);
    spans
}

fn read_inline(text: &str, style: &Style, spans: &mut Vec<Span>) {
    let mut at = 0;
    while let Some(first) = text[at..].chars().next() {
        let rest = &text[at..];
        let before = text[..at].chars().next_back();
        let taken = match first {
            '\\' => rest[1..]
                .chars()
                .next()
                .filter(char::is_ascii_punctuation)
                .map(|escaped| {
                    push(spans, style, false, &rest[1..=escaped.len_utf8()]);
                    1 + escaped.len_utf8()
                }),
            '`' => code(rest).map(|(code, length)| {
                push(spans, style, true, code);
                length
            }),
            '*' | '_' if style.depth < DEEPEST => marked(rest, before, style, spans),
            '!' if rest.starts_with("![") => link(&rest[1..]).map(|(words, _, length)| {
                push(spans, style, false, words);
                1 + length
            }),
            '[' if style.link.is_none() && style.depth < DEEPEST => {
                link(rest).map(|(words, address, length)| {
                    let inside = Style {
                        link: is_safe(address).then(|| address.to_owned()),
                        depth: style.depth + 1,
                        ..style.clone()
                    };
                    read_inline(words, &inside, spans);
                    length
                })
            }
            '<' if style.link.is_none() => rest[1..]
                .split_once('>')
                .filter(|(address, _)| is_safe(address))
                .map(|(address, _)| {
                    push_link(spans, style, address);
                    address.len() + 2
                }),
            'h' if style.link.is_none() && !before.is_some_and(char::is_alphanumeric) => {
                bare_address(rest).map(|address| {
                    push_link(spans, style, address);
                    address.len()
                })
            }
            _ => None,
        };
        at += taken.unwrap_or_else(|| {
            // Marks that open nothing stay together, or the last of them might seem to.
            let length = if matches!(first, '*' | '_' | '`') {
                rest.len() - rest.trim_start_matches(first).len()
            } else {
                first.len_utf8()
            };
            push(spans, style, false, &rest[..length]);
            length
        });
    }
}

/// Reads bold or italics, returning how much of the text it took.
fn marked(rest: &str, before: Option<char>, style: &Style, spans: &mut Vec<Span>) -> Option<usize> {
    let mark = &rest[..1];
    let run = rest.len() - rest.trim_start_matches(mark).len();
    let run = run.min(3);
    let marks = &rest[..run];
    let body = &rest[run..];
    // An underscore inside a word is part of a name, as in `light.long_table`.
    let in_word = |c: Option<char>| mark == "_" && c.is_some_and(char::is_alphanumeric);
    if in_word(before) || body.starts_with(char::is_whitespace) {
        return None;
    }
    let end = body.match_indices(marks).map(|(end, _)| end).find(|end| {
        let after = &body[end + run..];
        *end > 0
            && !body[..*end].ends_with(char::is_whitespace)
            && !body[..*end].ends_with('\\')
            && !after.starts_with(mark)
            && !in_word(after.chars().next())
    })?;
    let inside = Style {
        strong: style.strong || run >= 2,
        emphasis: style.emphasis || run != 2,
        depth: style.depth + 1,
        ..style.clone()
    };
    read_inline(&body[..end], &inside, spans);
    Some(end + 2 * run)
}

/// Reads code between backticks: what it says and how much of the text it took.
fn code(rest: &str) -> Option<(&str, usize)> {
    let run = rest.len() - rest.trim_start_matches('`').len();
    let (fence, body) = rest.split_at(run);
    let end = body
        .match_indices(fence)
        .map(|(end, _)| end)
        .find(|end| !body[..*end].ends_with('`') && !body[end + run..].starts_with('`'))?;
    let inside = &body[..end];
    let trimmed = inside
        .strip_prefix(' ')
        .and_then(|text| text.strip_suffix(' '))
        .filter(|text| !text.trim().is_empty());
    Some((trimmed.unwrap_or(inside), end + 2 * run))
}

/// Reads `[words](address)`: both, and how much of the text it took.
fn link(rest: &str) -> Option<(&str, &str, usize)> {
    let mut depth = 0;
    let end = rest.char_indices().find_map(|(at, c)| {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        (depth == 0).then_some(at)
    })?;
    let after = rest[end + 1..].strip_prefix('(')?;
    let mut depth = 1;
    let close = after.char_indices().find_map(|(at, c)| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        (depth == 0).then_some(at)
    })?;
    // What follows a space is a title.
    let address = after[..close].split_whitespace().next().unwrap_or_default();
    let address = address.trim_start_matches('<').trim_end_matches('>');
    Some((&rest[1..end], address, end + 1 + 1 + close + 1))
}

/// An address typed as it is, without the full stop that ends its sentence.
fn bare_address(rest: &str) -> Option<&str> {
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`' | '*' | '|' | ']'))
        .unwrap_or(rest.len());
    let mut address = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'']);
    if address.ends_with(')') && !address.contains('(') {
        address = address.trim_end_matches(')');
    }
    is_safe(address).then_some(address)
}

fn is_safe(address: &str) -> bool {
    address
        .strip_prefix("https://")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphanumeric()))
        && address
            .chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '<' | '>' | '\\' | '"' | '`'))
}

fn push_link(spans: &mut Vec<Span>, style: &Style, address: &str) {
    let style = Style {
        link: Some(address.to_owned()),
        ..style.clone()
    };
    push(spans, &style, false, address);
}

fn push(spans: &mut Vec<Span>, style: &Style, code: bool, text: &str) {
    if let Some(last) = spans.last_mut()
        && last.strong == style.strong
        && last.emphasis == style.emphasis
        && last.code == code
        && last.link == style.link
    {
        last.text.push_str(text);
        return;
    }
    spans.push(Span {
        text: text.to_owned(),
        strong: style.strong,
        emphasis: style.emphasis,
        code,
        link: style.link.clone(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(markdown: &str) -> Vec<(NoteKind, String)> {
        read(markdown)
            .iter()
            .map(|note| (note.kind, note.plain()))
            .collect()
    }

    fn only(markdown: &str) -> Note {
        let mut notes = read(markdown);
        assert_eq!(notes.len(), 1, "{notes:?}");
        notes.remove(0)
    }

    const fn bullet(depth: u8) -> NoteKind {
        NoteKind::Item {
            depth,
            number: None,
        }
    }

    #[test]
    fn headings_paragraphs_and_lists_are_told_apart() {
        let notes = kinds(
            "### Added\r\n\r\n- **Rename widgets.** Tiles, buttons\r\n  and graphs.\r\n  - Clear the box\r\n- Notes\r\n\r\nThat is\r\nall.\r\n\r\n1. First\r\n2) Second\r\n\r\n---\r\n#hashtag",
        );
        let numbered = |number| NoteKind::Item {
            depth: 0,
            number: Some(number),
        };
        let expected = [
            (NoteKind::Heading(3), "Added"),
            (bullet(0), "Rename widgets. Tiles, buttons and graphs."),
            (bullet(1), "Clear the box"),
            (bullet(0), "Notes"),
            (NoteKind::Text, "That is all."),
            (numbered(1), "First"),
            (numbered(2), "Second"),
            (NoteKind::Text, "#hashtag"),
        ];
        assert_eq!(notes, expected.map(|(kind, text)| (kind, text.to_owned())),);
    }

    #[test]
    fn a_year_at_the_start_of_a_line_is_not_a_list() {
        assert_eq!(only("2026. A good year.").kind, NoteKind::Text);
    }

    #[test]
    fn styles_are_read_and_their_marks_are_gone() {
        let note = only("Plain **bold *both* bold** and `let x = *y;` or *lean* ***all***");
        let read: Vec<_> = note
            .spans
            .iter()
            .map(|span| (span.text.as_str(), span.strong, span.emphasis, span.code))
            .collect();
        assert_eq!(
            read,
            [
                ("Plain ", false, false, false),
                ("bold ", true, false, false),
                ("both", true, true, false),
                (" bold", true, false, false),
                (" and ", false, false, false),
                ("let x = *y;", false, false, true),
                (" or ", false, false, false),
                ("lean", false, true, false),
                (" ", false, false, false),
                ("all", true, true, false),
            ]
        );
    }

    #[test]
    fn marks_that_are_not_marks_are_left_as_typed() {
        for text in [
            "light.long_table and light.great_hall_lamp",
            "2 * 3 * 4",
            "a ** b",
            "**never closed",
            "`never closed",
            "[not a link] (https://example.invalid)",
        ] {
            assert_eq!(only(text).plain(), text);
        }
        assert_eq!(only(r"\*not bold\* \\").plain(), r"*not bold* \");
    }

    #[test]
    fn only_a_secure_address_can_be_pressed() {
        let link = |text: &str| only(text).link().map(str::to_owned);
        let hall = Some("https://example.invalid/hall_(old)".to_owned());
        assert_eq!(
            link("See [the hall](https://example.invalid/hall_(old) \"t\")."),
            hall
        );
        assert_eq!(link("<https://example.invalid/hall_(old)>"), hall);
        assert_eq!(link("At https://example.invalid/hall_(old)."), hall);
        for text in [
            "[x](http://example.invalid)",
            "[x](file:///C:/Windows/notepad.exe)",
            "[x](javascript:alert)",
            "[x](https://)",
            "[x](//example.invalid)",
            "[x](/VagueDustin/x)",
        ] {
            let note = only(text);
            assert_eq!(note.link(), None, "{text}");
            assert_eq!(note.plain(), "x");
        }
    }

    #[test]
    fn a_picture_is_only_its_description() {
        let note = only("![The great hall](https://example.invalid/hall.png)");
        assert_eq!(note.plain(), "The great hall");
        assert_eq!(note.link(), None);
    }

    #[test]
    fn html_is_shown_and_never_obeyed_and_comments_are_dropped() {
        assert_eq!(
            only("<b>Hello</b><!-- a note\nto myself -->").plain(),
            "<b>Hello</b>"
        );
        assert_eq!(
            only("<font color=\"red\">x</font>").inline_markdown(),
            r#"\<font color\=\"red\"\>x\<\/font\>"#
        );
    }

    #[test]
    fn code_keeps_its_lines() {
        let note = only("```powershell\n./build.ps1 **x**\n\n  second\n```");
        assert_eq!(note.kind, NoteKind::Code);
        assert_eq!(note.plain(), "./build.ps1 **x**\n\n  second");
    }

    #[test]
    fn what_is_handed_on_holds_no_marks_but_our_own() {
        assert_eq!(
            only("1 < 2 **bold ** [a](https://example.invalid/a_b) `x`").inline_markdown(),
            r"1 \< 2 \*\*bold \*\* [a](<https://example.invalid/a_b>) `x`"
        );
        assert_eq!(
            only("(**Now.**)then `` a`b ``").inline_markdown(),
            "\\(**Now\\.\u{2060}**\\)then ``a`b``"
        );
        assert_eq!(only("**a**b").inline_markdown(), "**a**b");
    }

    #[test]
    fn text_that_turns_itself_back_to_front_is_straightened() {
        assert_eq!(
            only("safe\u{202e}exe\u{200b}.txt\u{e541}").plain(),
            "safeexe.txt"
        );
    }

    #[test]
    fn the_part_about_installing_can_be_left_out() {
        let notes =
            read("## Added\n- A thing\n## Install\nRun the MSI.\n### Really\nYes.\n## Fixed\n- B");
        let left: Vec<_> = without_section(notes, "install")
            .iter()
            .map(Note::plain)
            .collect();
        assert_eq!(left, ["Added", "A thing", "Fixed", "B"]);
    }

    #[test]
    fn a_hostile_page_of_marks_is_read_without_trouble() {
        for text in [
            "*_".repeat(9000),
            "[".repeat(5000),
            "`".repeat(9000),
            "é".repeat(40000),
        ] {
            let _ = read(&text);
        }
    }
}
