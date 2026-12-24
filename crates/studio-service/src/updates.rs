//! Newer versions of this program. Only the public list of versions is asked
//! for, and nothing about this computer is told.

use crate::store;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use studio_link::web;

const HOME: &str = env!("CARGO_PKG_REPOSITORY");
const DAY: u64 = 86400;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Release {
    pub version: String,
    /// Where to get it.
    pub page: String,
}

/// What the last look found.
#[derive(Default, Serialize, Deserialize)]
struct Seen {
    /// Unix time in seconds.
    asked: u64,
    newest: Option<String>,
}

#[derive(Deserialize)]
struct Listed {
    tag_name: String,
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let numbers: Option<Vec<u32>> = version.split('.').map(|it| it.parse().ok()).collect();
    numbers?.try_into().ok()
}

/// Names that are not a plain version are of something else.
fn newest(list: &str) -> Option<String> {
    let list: Vec<Listed> = serde_json::from_str(list).ok()?;
    list.iter()
        .filter_map(|it| it.tag_name.strip_prefix('v'))
        .filter(|it| numbers(it).is_some())
        .max_by_key(|it| numbers(it))
        .map(ToOwned::to_owned)
}

fn newer(version: String, than: &str) -> Option<Release> {
    (numbers(&version)? > numbers(than)?).then(|| Release {
        page: format!("{HOME}/releases/tag/v{version}"),
        version,
    })
}

/// Asks at most once a day, however often the program starts.
pub fn look(file: &Path) -> Option<Release> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |it| it.as_secs());
    let mut seen: Seen = store::read(file).unwrap_or_default();
    if now.abs_diff(seen.asked) >= DAY {
        let list = HOME.replace("://github.com/", "://api.github.com/repos/");
        let list = web::text(&format!("{list}/releases?per_page=10")).ok()?;
        seen = Seen {
            asked: now,
            newest: newest(&list),
        };
        // It asks again next time then.
        let _ = store::write(file, &seen);
    }
    newer(seen.newest?, env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_newest() {
        let list = r#"[{"tag_name":"v0.9.0","draft":false},{"tag_name":"v0.10.1"},
            {"tag_name":"v1.0.0-test"},{"tag_name":"nightly"}]"#;
        assert_eq!(newest(list).as_deref(), Some("0.10.1"));
        assert_eq!(newest("[]"), None);
        assert_eq!(newest(r#"{"message":"rate limit"}"#), None);
    }

    #[test]
    fn tells_only_what_is_newer() {
        let found = newer("0.10.0".into(), "0.9.3").expect("a newer one");
        assert!(found.page.ends_with("/releases/tag/v0.10.0"));
        assert_eq!(newer("0.9.3".into(), "0.9.3"), None);
        assert_eq!(newer("0.9.2".into(), "0.9.3"), None);
    }

    #[test]
    fn asks_once_a_day() {
        let name = format!("studio-versions-{}.json", std::process::id());
        let file = std::env::temp_dir().join(name);
        let asked = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("a clock")
            .as_secs();
        let seen = Seen {
            asked,
            newest: Some("999.0.0".into()),
        };
        store::write(&file, &seen).expect("a file");
        assert_eq!(look(&file).map(|it| it.version).as_deref(), Some("999.0.0"));
        std::fs::remove_file(file).expect("the file");
    }
}
