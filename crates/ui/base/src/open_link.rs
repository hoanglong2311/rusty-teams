use gpui_kit::App;
use url::Url;

const WEB_SCHEMES: [&str; 2] = ["https", "http"];
const PLAIN_SCHEMES: [&str; 5] = ["mailto", "tel", "sip", "callto", "msteams"];
const OFFICE_SCHEMES: [&str; 8] = [
    "ms-word",
    "ms-excel",
    "ms-powerpoint",
    "ms-visio",
    "ms-access",
    "ms-project",
    "ms-publisher",
    "ms-infopath",
];

pub fn openable_url(raw: &str) -> Option<String> {
    let url = Url::parse(raw.trim()).ok()?;
    let scheme = url.scheme();
    // The whole text after the scheme, query and fragment included: the handler gets all of it.
    let target = url.as_str().split_once(':').map_or("", |(_, rest)| rest);
    let allowed = if WEB_SCHEMES.contains(&scheme) {
        url.host_str().is_some_and(|host| !host.is_empty())
    } else if PLAIN_SCHEMES.contains(&scheme) {
        url.host().is_none() && !target.contains('\\')
    } else if scheme == "onenote" {
        !target.contains('\\') && web_document(target).is_some()
    } else if OFFICE_SCHEMES.contains(&scheme) {
        // Only `<command>[|<command>…]|u|<https document>`: other `|` arguments could hide a UNC path.
        // Accept either raw `|` or `%7C`-encoded delimiters (never mixed) because macOS requires `%7C`.
        is_allowed_office_target(target)
    } else {
        false
    };
    allowed.then(|| url.into())
}

fn is_allowed_office_target(target: &str) -> bool {
    let has_raw = target.contains('|');
    let has_encoded = target.contains("%7C") || target.contains("%7c");
    if has_raw && has_encoded {
        return false;
    }
    let normalized = if has_encoded {
        std::borrow::Cow::Owned(target.replace("%7C", "|").replace("%7c", "|"))
    } else {
        std::borrow::Cow::Borrowed(target)
    };
    matches!(
        normalized.split('|').collect::<Vec<_>>()[..],
        [ref commands @ .., "u", document]
            if !commands.is_empty()
                && commands.iter().all(|command| {
                    !command.is_empty() && command.bytes().all(|b| b.is_ascii_alphanumeric())
                })
                && !document.contains('\\')
                && web_document(document).is_some()
    )
}

/// The raw text must already be the parsed form: Office gets the raw text, so a form the
/// parser rewrites (`https:\\host\share`) would be checked as one thing and opened as another.
fn web_document(document: &str) -> Option<Url> {
    // Office may percent-decode before interpreting the document as a path. Reject the
    // encoded form of the backslash already refused above, including either hex casing.
    if document.as_bytes().windows(3).any(|window| {
        window[0] == b'%' && window[1] == b'5' && window[2].eq_ignore_ascii_case(&b'c')
    }) {
        return None;
    }
    let parsed = Url::parse(document).ok()?;
    // Case-insensitive: the parser lowercases the host, which changes nothing Office sees.
    (parsed.scheme() == "https"
        && parsed.host_str().is_some()
        && parsed.as_str().eq_ignore_ascii_case(document))
    .then_some(parsed)
}

pub fn is_openable_url(raw: &str) -> bool {
    openable_url(raw).is_some()
}

pub fn open_url(cx: &mut App, raw: &str) {
    match openable_url(raw) {
        Some(url) => cx.open_url(&url),
        None => crate::diagnostics::record(format!("refused to open a link: {}", scheme_of(raw))),
    }
}

fn scheme_of(raw: &str) -> &str {
    raw.trim()
        .split_once(':')
        .map_or("no scheme", |(scheme, _)| scheme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_mail_and_teams_links_open() {
        for url in [
            "https://contoso.sharepoint.com/x.pdf",
            "http://intranet.example/x",
            "mailto:someone@example.com",
            "tel:+491234",
            "msteams:/l/chat/0/0",
            "onenote:https://contoso.sharepoint.com/n.one",
            "ms-word:ofe|u|https://contoso.sharepoint.com/a.docx",
            "ms-word:ofe|ofc|u|https://contoso.sharepoint.com/a.docx",
            "ms-word:ofe|u|https://contoso.sharepoint.com/a.docx?web=1",
            "ms-word:ofe%7Cu%7Chttps://contoso.sharepoint.com/a%20%E6%B8%AC.docx",
            "ms-word:ofe%7Cofc%7Cu%7Chttps://contoso.sharepoint.com/a.docx",
            "mailto:someone@example.com?subject=Hi",
        ] {
            assert!(is_openable_url(url), "{url}");
        }
    }

    #[test]
    fn files_shares_and_local_handlers_do_not_open() {
        for url in [
            "\\\\203.0.113.5\\s\\x.lnk",
            "file:///C:/Windows/System32/calc.exe",
            "file://203.0.113.5/s/x.lnk",
            "search-ms:query=x&crumb=location:\\\\203.0.113.5\\s",
            "javascript:alert(1)",
            "ms-msdt:/id x",
            "ms-word:ofe|u|\\\\203.0.113.5\\s\\a.docx",
            "ms-word:ofe|u|\\\\203.0.113.5\\s\\a.docx|s|https://contoso.sharepoint.com/x",
            "ms-word:ofe|u|https://contoso.sharepoint.com/a.docx|u|\\\\203.0.113.5\\s\\a.docx",
            "ms-word:ofe%7Cu%7C\\\\203.0.113.5\\s\\a.docx",
            "ms-word:ofe%7Cu%7Chttps://contoso.sharepoint.com/a.docx%7Cu%7C\\\\203.0.113.5\\s\\a.docx",
            "ms-word:ofe%7Cu%7Chttps://contoso.sharepoint.com/a.docx|u|\\\\203.0.113.5\\s\\a.docx",
            "ms-word:ofe|u|https://contoso.sharepoint.com/a.docx%7Cu%7C\\\\203.0.113.5\\s\\a.docx",
            "ms-word:ofe%7Cu|https://contoso.sharepoint.com/a.docx",
            "ms-word:ofe%7Cu%7Chttps://contoso.sharepoint.com/a%7cb.docx",
            "ms-word:ofe|u|file:///C:/a.docx",
            "ms-word:ofe|u|https:\\\\203.0.113.5\\s\\a.docx",
            "ms-word:|u|https://contoso.sharepoint.com/a.docx",
            "ms-word:ofe|u|http://203.0.113.5/a.docx",
            "mailto:\\\\203.0.113.5\\s",
            "onenote:\\\\203.0.113.5\\s\\n.one",
            "onenote://203.0.113.5/s/n.one",
            "onenote:file:///C:/n.one",
            "onenote:https://contoso.sharepoint.com/n.one?x=\\\\203.0.113.5\\s",
            "ms-word:ofe|u|https://contoso.sharepoint.com/a.docx?|u|\\\\203.0.113.5\\s\\a.docx",
            "ms-word:ofe|u|https://contoso.sharepoint.com/a.docx#|u|\\\\203.0.113.5\\s\\a.docx",
            "ms-word:ofe|u|https://contoso.sharepoint.com/a.docx?x=\\\\203.0.113.5\\s",
            "mailto:a@example.com?body=\\\\203.0.113.5\\s",
            "C:\\Windows\\System32\\calc.exe",
            "",
        ] {
            assert!(!is_openable_url(url), "{url}");
        }
    }

    #[test]
    fn encoded_backslashes_do_not_become_local_office_paths() {
        for url in [
            "ms-word:ofe|u|https://contoso.sharepoint.com/%5C%5C203.0.113.5%5Cs%5Ca.docx",
            "ms-word:ofe%7Cu%7Chttps://contoso.sharepoint.com/a%5cb.docx",
            "onenote:https://contoso.sharepoint.com/%5c%5c203.0.113.5%5cs%5cn.one",
        ] {
            assert!(!is_openable_url(url), "{url}");
        }
        for url in [
            "https://contoso.sharepoint.com/a%5Cb.docx",
            "https://contoso.sharepoint.com/a.docx?x=%5c%5c203.0.113.5%5cs%5ca.docx",
        ] {
            assert_eq!(office_app_url(url), None, "{url}");
        }
        // The same escaped character is harmless in an ordinary web URL; only the
        // external Office/OneNote path interpretation is restricted here.
        assert!(is_openable_url("https://contoso.sharepoint.com/a%5Cb.docx"));
    }

    #[test]
    fn every_url_the_app_opens_goes_through_this_module() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut offenders = Vec::new();
        visit(&crates, &mut offenders);
        assert!(
            offenders.is_empty(),
            "use app_base::open_link::open_url instead of cx.open_url: {offenders:#?}"
        );
    }

    fn visit(directory: &std::path::Path, offenders: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|name| name != "target") {
                    visit(&path, offenders);
                }
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs")
                || path.ends_with("ui/base/src/open_link.rs")
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            for (number, line) in text.lines().enumerate() {
                if line.contains("cx.open_url(") {
                    offenders.push(format!("{}:{}", path.display(), number + 1));
                }
            }
        }
    }
}
