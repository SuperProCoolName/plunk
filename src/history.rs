use crate::Settings;
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const LIMIT: usize = 50;

pub fn video_link(text: &str) -> Option<String> {
    let text = text.trim();
    if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (scheme, _) = text.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let url = url::Url::parse(text).ok()?;
    if !url.has_host() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    Some(url.into())
}

fn history_path() -> Option<PathBuf> {
    Settings::path().map(|settings| settings.with_file_name("history.json"))
}

fn load(path: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let Ok(serde_json::Value::Array(entries)) = serde_json::from_slice(&bytes) else {
        return Vec::new();
    };
    let mut links = Vec::new();
    for link in entries
        .iter()
        .filter_map(|entry| video_link(entry.as_str()?))
    {
        if !links.contains(&link) {
            links.push(link);
            if links.len() == LIMIT {
                break;
            }
        }
    }
    links
}

pub fn recent_links() -> Vec<String> {
    history_path().as_deref().map(load).unwrap_or_default()
}

fn remember(path: &Path, link: String) -> io::Result<Vec<String>> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    fs2::FileExt::lock_exclusive(&lock)?;

    let mut links = load(path);
    links.retain(|entry| *entry != link);
    links.insert(0, link);
    links.truncate(LIMIT);
    let mut file = NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut file, &links)?;
    writeln!(file)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(links)
}

pub fn remember_link(text: &str) -> io::Result<Option<Vec<String>>> {
    match (history_path(), video_link(text)) {
        (Some(path), Some(link)) => remember(&path, link).map(Some),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_requires_a_single_web_url() {
        assert_eq!(
            video_link(" https://example.com/watch?v=1\r\n ").as_deref(),
            Some("https://example.com/watch?v=1")
        );
        for value in [
            "file:///tmp/video",
            "https:example.com",
            "https://example.com/a\nhttps://example.com/b",
            "https://user:pass@example.com/",
        ] {
            assert!(video_link(value).is_none());
        }
    }

    #[test]
    fn history_recovers_from_invalid_entries_and_moves_repeats_to_the_top() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("history.json");
        let mut entries = vec![serde_json::json!(42), serde_json::json!("junk")];
        entries.extend((0..60).map(|id| serde_json::json!(format!("https://example.com/{id}"))));
        fs::write(&path, serde_json::to_vec(&entries).unwrap()).unwrap();
        let link = "https://example.com/12";
        let history = remember(&path, link.into()).unwrap();
        assert_eq!(history.len(), LIMIT);
        assert_eq!(history[0], link);
        assert_eq!(history[1], "https://example.com/0");
        assert_eq!(history.iter().filter(|entry| *entry == link).count(), 1);
        assert_eq!(load(&path), history);
    }
}
