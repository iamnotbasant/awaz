#![allow(dead_code)]
//! Release notes are disabled in Awaz 1.0.0 (no update feed).

use std::path::Path;

use serde_json::Value;

use crate::desktop::host::UpdateNotes;

const MAX_ITEMS: usize = 40;
const MAX_TITLE: usize = 200;

/// Updates are disabled in Awaz 1.0.0; never fetches remote notes.
pub fn fetch(
    _user_agent: &str,
    _scratch: &Path,
    _running: &str,
    _offered: &str,
) -> Option<UpdateNotes> {
    None
}

fn version(build: &Value) -> Option<&str> {
    build.get("version").and_then(Value::as_str)
}

fn is_dev_version(version: &str) -> bool {
    version.strip_prefix("0.0.0-dev-").is_some_and(|number| {
        !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
    })
}

/// Release notes URLs are disabled in Awaz 1.0.0.
pub fn release_notes_url(_running: &str) -> Option<String> {
    None
}

/// The changes from `offered` (newest first) back to, not including,
/// `running`; every build's when `running` is older than the notes go.
#[allow(dead_code)]
pub fn parse(text: &str, running: &str, offered: &str) -> Option<UpdateNotes> {
    if !is_dev_version(offered) {
        return None;
    }
    let value: Value = serde_json::from_str(text).ok()?;
    let builds = value.get("builds")?.as_array()?;
    let start = builds
        .iter()
        .position(|build| version(build) == Some(offered))?;
    let mut items: Vec<String> = Vec::new();
    for build in &builds[start..] {
        if version(build) == Some(running) {
            break;
        }
        let titles = build
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| item.get("title").and_then(Value::as_str));
        for title in titles {
            let title: String = title
                .chars()
                .filter(|character| !character.is_control())
                .take(MAX_TITLE)
                .collect();
            if !title.is_empty() && !items.contains(&title) && items.len() < MAX_ITEMS {
                items.push(title);
            }
        }
    }
    Some(UpdateNotes {
        items,
        url: String::new(),
        version: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTES: &str = r#"{"schema": 1, "builds": [
      {"version": "0.0.0-dev-12", "commit": "c", "published_at": "t", "items": [{"title": "Newer", "url": "u"}]},
      {"version": "0.0.0-dev-11", "commit": "c", "published_at": "t", "items": [{"title": "Fix A", "url": "u"}, {"title": "Fix B", "url": "u"}]},
      {"version": "0.0.0-dev-10", "commit": "c", "published_at": "t", "items": []},
      {"version": "0.0.0-dev-9", "commit": "c", "published_at": "t", "items": [{"title": "Fix A", "url": "u"}, {"title": "Fix C\u0007", "url": "u"}]},
      {"version": "0.0.0-dev-8", "commit": "c", "published_at": "t", "items": [{"title": "Already running", "url": "u"}]}
    ]}"#;

    #[test]
    fn lists_the_changes_from_the_offered_build_back_to_the_running_one() {
        let notes = parse(NOTES, "0.0.0-dev-8", "0.0.0-dev-11").unwrap();
        assert_eq!(notes.items, ["Fix A", "Fix B", "Fix C"]);
        assert!(notes.url.is_empty());
    }

    #[test]
    fn notes_fetch_and_release_notes_url_are_disabled() {
        assert!(fetch("awaz/1.0.0", Path::new("."), "1.0.0", "1.0.1").is_none());
        assert_eq!(release_notes_url("1.0.0"), None);
        assert_eq!(release_notes_url("0.0.0-dev-12"), None);
    }

    #[test]
    fn no_notes_without_the_offered_build_or_for_stable() {
        assert!(parse(NOTES, "0.0.0-dev-8", "0.0.0-dev-99").is_none());
        assert!(parse(NOTES, "3.1.0", "3.1.1").is_none());
        assert!(parse("not json", "0.0.0-dev-8", "0.0.0-dev-11").is_none());
    }
}
