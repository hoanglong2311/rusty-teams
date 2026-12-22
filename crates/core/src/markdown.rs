use std::borrow::Cow;
use std::sync::LazyLock;

use chatsvc::graph_events::unescape;
use regex::{Captures, Regex};

use crate::italic::italicize;
use crate::spans::Span;

static CODE_FENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)```[^\n`]*\n(.*?)```").unwrap());
static INLINE_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`\n]+)`").unwrap());
static BOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*\*([^*\n]+)\*\*").unwrap());

static MENTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<at(?:\s+([^>]*))?>([^<>\n]{1,100})</at>").unwrap());
/// A mention as the chat service rewrites it inside a card: a `<span>` with the Mention item type.
static SPAN_MENTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)<span\s([^<>]*\bitemtype\s*=\s*["']https?://schema\.skype\.com/Mention["'][^<>]*)>([^<>\n]+)</span>"#,
    )
    .unwrap()
});
static SPAN_MENTION_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bitemid\s*=\s*["']([^"'<>]+)["']"#).unwrap());
static MENTION_ID_ATTR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\bid\s*=\s*(?:"([^"<>]+)"|'([^'<>]+)'|([^\s"'=<>`]+))"#).unwrap()
});

/// The name length `MENTION` accepts.
const MAX_MENTION_NAME: usize = 100;
const LIST_MARKER: &str = "- ";

pub fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#x27;"),
            other => escaped.push(other),
        }
    }
    escaped
}

pub fn plain_text_to_html(text: &str) -> String {
    escape_html(text).replace('\n', "<br>")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialect {
    Message,
    Card,
}

/// Teams chat HTML for light markdown, plus `- ` list lines as `<ul><li>`.
pub fn markdown_to_html(text: &str) -> String {
    render(text, Dialect::Message)
}

/// Like `markdown_to_html`, plus `_italic_`, `*italic*` and `<at>Name</at>` mentions.
pub fn card_markdown_to_html(text: &str) -> String {
    render(text, Dialect::Card)
}

fn render(text: &str, dialect: Dialect) -> String {
    let mut html = String::new();
    let mut position = 0;
    for fence in CODE_FENCE.captures_iter(text) {
        let whole = fence.get(0).expect("group 0 always exists");
        html.push_str(&block_html(&text[position..whole.start()], dialect));
        html.push_str("<pre>");
        html.push_str(&escape_html(fence[1].trim_end_matches('\n')));
        html.push_str("</pre>");
        position = whole.end();
    }
    html.push_str(&block_html(&text[position..], dialect));
    html
}

fn block_html(segment: &str, dialect: Dialect) -> String {
    if !segment.lines().any(is_list_line) {
        return inline_html(segment, dialect);
    }
    let mut html = String::new();
    let mut text_run: Vec<&str> = Vec::new();
    let mut list_run: Vec<&str> = Vec::new();
    for line in segment.split('\n') {
        if is_list_line(line) {
            flush_text(&mut html, &mut text_run, dialect);
            list_run.push(&line[LIST_MARKER.len()..]);
        } else {
            flush_list(&mut html, &mut list_run, dialect);
            text_run.push(line);
        }
    }
    flush_list(&mut html, &mut list_run, dialect);
    flush_text(&mut html, &mut text_run, dialect);
    html
}

fn is_list_line(line: &str) -> bool {
    line.starts_with(LIST_MARKER)
}

fn flush_text(html: &mut String, run: &mut Vec<&str>, dialect: Dialect) {
    if !run.is_empty() {
        html.push_str(&inline_html(&run.join("\n"), dialect));
        run.clear();
    }
}

fn flush_list(html: &mut String, run: &mut Vec<&str>, dialect: Dialect) {
    if run.is_empty() {
        return;
    }
    html.push_str("<ul>");
    for item in run.drain(..) {
        html.push_str("<li>");
        html.push_str(&inline_html(item, dialect));
        html.push_str("</li>");
    }
    html.push_str("</ul>");
}

fn extract_mention_id(attrs: Option<&str>) -> Option<&str> {
    let caps = MENTION_ID_ATTR.captures(attrs?)?;
    caps.get(1)
        .or_else(|| caps.get(2))
        .or_else(|| caps.get(3))
        .map(|m| m.as_str())
}

/// `text` with the chat service's `<span>` mentions as `<at>` tags, the form card authors write. A span holds
/// HTML and an `<at>` plain text, so the name is unescaped; `<at>` names cannot hold angle brackets. A name too long for `MENTION` stays as text.
fn span_mentions_to_at(text: &str) -> Cow<'_, str> {
    SPAN_MENTION.replace_all(text, |mention: &Captures| {
        let name = unescape(&mention[2]).replace(['<', '>'], "");
        if !(1..=MAX_MENTION_NAME).contains(&name.chars().count()) {
            return name;
        }
        match SPAN_MENTION_ID.captures(&mention[1]) {
            Some(id) => format!("<at id=\"{}\">{name}</at>", &id[1]),
            None => format!("<at>{name}</at>"),
        }
    })
}

pub(crate) fn split_mentions(text: &str) -> Vec<Span> {
    let text = &*span_mentions_to_at(text);
    let mut spans = Vec::new();
    let mut position = 0;
    for mention in MENTION.captures_iter(text) {
        let whole = mention.get(0).expect("group 0 always exists");
        if whole.start() > position {
            spans.push(Span::Text(text[position..whole.start()].to_owned()));
        }
        spans.push(Span::Mention {
            name: mention[2].trim().to_owned(),
            id: extract_mention_id(mention.get(1).map(|m| m.as_str())).map(str::to_owned),
        });
        position = whole.end();
    }
    if position < text.len() {
        spans.push(Span::Text(text[position..].to_owned()));
    }
    spans
}

fn inline_html(text: &str, dialect: Dialect) -> String {
    if dialect == Dialect::Message {
        return inline_markdown(text, dialect);
    }
    let text = &*span_mentions_to_at(text);
    let mut html = String::new();
    let mut position = 0;
    for mention in MENTION.captures_iter(text) {
        let whole = mention.get(0).expect("group 0 always exists");
        html.push_str(&inline_markdown(&text[position..whole.start()], dialect));
        if let Some(id) = extract_mention_id(mention.get(1).map(|m| m.as_str())) {
            html.push_str("<at id=\"");
            html.push_str(&escape_html(id));
            html.push_str("\">");
        } else {
            html.push_str("<at>");
        }
        html.push_str(&escape_html(&mention[2]));
        html.push_str("</at>");
        position = whole.end();
    }
    html.push_str(&inline_markdown(&text[position..], dialect));
    html
}

fn inline_markdown(text: &str, dialect: Dialect) -> String {
    let escaped = plain_text_to_html(text);
    let mut bolded = INLINE_CODE.replace_all(&escaped, "<code>${1}</code>").into_owned();
    for _ in 0..3 {
        let next = BOLD.replace_all(&bolded, "<b>${1}</b>");
        if next == bolded {
            break;
        }
        bolded = next.into_owned();
    }
    let styled = match dialect {
        Dialect::Message => bolded,
        Dialect::Card => italicize(&bolded),
    };
    replace_markdown_links(&styled)
}

fn replace_markdown_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        if text[index..].starts_with("<code>")
            && let Some(close) = text[index..].find("</code>")
        {
            let end = index + close + "</code>".len();
            out.push_str(&text[index..end]);
            index = end;
            continue;
        }
        if text.as_bytes()[index] == b'['
            && let Some((label_end, url_start, url_end)) = parse_bracket_link(text, index)
        {
            out.push_str("<a href=\"");
            out.push_str(&text[url_start..url_end]);
            out.push_str("\">");
            out.push_str(&text[index + 1..label_end]);
            out.push_str("</a>");
            index = url_end + 1;
            continue;
        }
        let ch = text[index..].chars().next().expect("valid utf8");
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn parse_bracket_link(text: &str, open: usize) -> Option<(usize, usize, usize)> {
    let mut depth = 0usize;
    let mut label_end = None;
    for (offset, ch) in text[open..].char_indices() {
        if ch == '\n' || text[open + offset..].starts_with("<br>") {
            return None;
        }
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    label_end = Some(open + offset);
                    break;
                }
            }
            _ => {}
        }
    }
    let label_end = label_end?;
    if label_end <= open + 1 {
        return None;
    }
    let after_label = &text[label_end + 1..];
    if !after_label.starts_with("(https://") && !after_label.starts_with("(http://") {
        return None;
    }
    let url_start = label_end + 2;
    let url_tail = &text[url_start..];
    let mut url_rel_end = None;
    for (offset, ch) in url_tail.char_indices() {
        if ch.is_whitespace() || ch == '<' || ch == '>' {
            return None;
        }
        if ch == ')' {
            url_rel_end = Some(offset);
            break;
        }
    }
    let url_rel_end = url_rel_end?;
    Some((label_end, url_start, url_start + url_rel_end))
}
