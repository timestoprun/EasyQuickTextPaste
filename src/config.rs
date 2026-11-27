use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

const SETTINGS_FILE: &str = "settings.json";
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: u32,
}

impl Default for Hotkey {
    fn default() -> Self {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_CONTROL, VK_OEM_3};

        Self {
            modifiers: MOD_CONTROL,
            key: u32::from(VK_OEM_3),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    TraditionalChinese,
    English,
}

impl Language {
    pub fn text(self, zh: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::TraditionalChinese => zh,
            Self::English => en,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Config {
    // The array position supplies the displayed group number. Empty entries keep
    // later group numbers stable and are omitted only in the paste picker.
    pub groups: Vec<String>,
    pub hotkey: Hotkey,
    pub language: Language,
    pub start_with_windows: bool,
}

impl Config {
    pub fn load() -> io::Result<Self> {
        Self::load_from(&settings_directory()?)
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_to(&settings_directory()?)
    }

    fn load_from(directory: &Path) -> io::Result<Self> {
        match fs::read(directory.join(SETTINGS_FILE)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::from),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    fn save_to(&self, directory: &Path) -> io::Result<()> {
        fs::create_dir_all(directory)?;

        // The temporary file lives beside the destination so replacement is a
        // single rename. Exclusive creation also protects overlapping saves.
        let (temporary_path, mut file) = loop {
            let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = directory.join(format!(".settings-{}-{sequence}.tmp", process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => break (path, file),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        };

        let contents = serde_json::to_writer_pretty(&mut file, self)
            .map_err(io::Error::from)
            .and_then(|()| file.sync_all());
        drop(file);

        let saved =
            contents.and_then(|()| fs::rename(&temporary_path, directory.join(SETTINGS_FILE)));
        if saved.is_err() {
            let _ = fs::remove_file(temporary_path);
        }
        saved
    }
}

fn settings_directory() -> io::Result<PathBuf> {
    let local = env::var_os("LOCALAPPDATA")
        .filter(|path| !path.is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is unavailable"))?;
    Ok(PathBuf::from(local).join("QuickTextPaste"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> io::Result<Self> {
            loop {
                let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
                let path =
                    env::temp_dir().join(format!("quick-paste-test-{}-{sequence}", process::id()));
                match fs::create_dir(&path) {
                    Ok(()) => return Ok(Self(path)),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => return Err(error),
                }
            }
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join(SETTINGS_FILE));
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn missing_file_starts_with_empty_groups_and_default_shortcut() -> io::Result<()> {
        let directory = TestDirectory::new()?;
        let config = Config::load_from(&directory.0)?;

        assert!(config.groups.is_empty());
        assert_eq!(config.hotkey.modifiers, 0x02);
        assert_eq!(config.hotkey.key, 0xc0);
        assert_eq!(config.language, Language::TraditionalChinese);
        assert!(!config.start_with_windows);
        Ok(())
    }

    #[test]
    fn existing_file_gets_defaults_without_losing_groups_or_shortcut() -> io::Result<()> {
        let directory = TestDirectory::new()?;
        let legacy = r#"{"groups":["第一組","","第三組"],"hotkey":{"modifiers":6,"key":74}}"#;
        fs::write(directory.0.join(SETTINGS_FILE), legacy)?;

        let config = Config::load_from(&directory.0)?;
        assert_eq!(config.groups, ["第一組", "", "第三組"]);
        assert_eq!(config.hotkey.modifiers, 6);
        assert_eq!(config.hotkey.key, 74);
        assert_eq!(config.language, Language::TraditionalChinese);
        assert!(!config.start_with_windows);
        Ok(())
    }

    #[test]
    fn saves_and_replaces_unicode_groups_without_renumbering() -> io::Result<()> {
        let directory = TestDirectory::new()?;
        let mut config = Config {
            groups: vec![
                "第一組".to_owned(),
                String::new(),
                " 您好 🌻\r\n\r\n感謝！ ".to_owned(),
            ],
            hotkey: Hotkey {
                modifiers: 0x06,
                key: u32::from(b'J'),
            },
            language: Language::English,
            start_with_windows: true,
        };

        config.save_to(&directory.0)?;
        assert_eq!(Config::load_from(&directory.0)?, config);

        config
            .groups
            .extend((4..=10).map(|group| format!("Group {group}")));
        config.save_to(&directory.0)?;
        assert_eq!(Config::load_from(&directory.0)?, config);
        assert_eq!(fs::read_dir(&directory.0)?.count(), 1);
        Ok(())
    }

    #[test]
    fn malformed_file_reports_error_and_keeps_original_bytes() -> io::Result<()> {
        let directory = TestDirectory::new()?;
        let path = directory.0.join(SETTINGS_FILE);
        let invalid_json = b"{ broken";
        fs::write(&path, invalid_json)?;

        let error = Config::load_from(&directory.0).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read(path)?, invalid_json);
        Ok(())
    }
}
