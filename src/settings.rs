use crate::{BROWSERS, QUALITIES, default_folder};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub const OPTIONS: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Settings {
    pub folder: PathBuf,
    pub quality: usize,
    pub browser: usize,
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: default_folder(),
            quality: 0,
            browser: 0,
            theme: Theme::System,
        }
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "Plunk")
            .map(|dirs| dirs.config_dir().join("settings.json"))
    }

    pub fn load(path: &Path) -> Self {
        let value: Value = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let folder = value["folder"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(default_folder);
        let quality = value["quality"]
            .as_str()
            .and_then(|saved| QUALITIES.iter().position(|name| *name == saved))
            .unwrap_or(0);
        let browser = value["browser"]
            .as_str()
            .and_then(|saved| BROWSERS.iter().position(|name| *name == saved))
            .unwrap_or(0);
        let theme = Theme::OPTIONS
            .into_iter()
            .find(|theme| value["theme"] == theme.label())
            .unwrap_or_default();
        Self {
            folder,
            quality,
            browser,
            theme,
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let mut file = NamedTempFile::new_in(parent)?;
        let value = json!({
            "folder": self.folder,
            "quality": QUALITIES.get(self.quality).unwrap_or(&QUALITIES[0]),
            "browser": BROWSERS.get(self.browser).unwrap_or(&BROWSERS[0]),
            "theme": self.theme.label(),
        });
        serde_json::to_writer_pretty(&mut file, &value)?;
        writeln!(file)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_preferences_survive_restart_and_can_be_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Plunk/settings.json");
        let mut settings = Settings {
            folder: dir.path().join("Загрузки"),
            quality: 2,
            browser: 1,
            theme: Theme::Dark,
        };
        assert_eq!(Settings::load(&path), Settings::default());
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);
        settings.browser = 0;
        settings.theme = Theme::Light;
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);
    }

    #[test]
    fn invalid_fields_leave_other_preferences_usable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            br#"{"folder":"relative","quality":"unknown","browser":"Firefox"}"#,
        )
        .unwrap();
        assert_eq!(
            Settings::load(&path),
            Settings {
                browser: 1,
                ..Settings::default()
            }
        );
        fs::write(&path, b"incomplete JSON").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
    }
}
