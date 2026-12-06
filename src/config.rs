use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub desktop: bool,
    pub sound: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            desktop: true,
            sound: true,
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let data = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let temp_path = path.with_extension("json.tmp");
        fs::write(&temp_path, data)?;
        fs::rename(temp_path, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_dir() -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("zot-notify-config-{nanos}"))
    }

    #[test]
    fn missing_config_uses_defaults() {
        let dir = test_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");

        assert_eq!(Config::load(&path), Config::default());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn partial_config_keeps_missing_fields_enabled() {
        let dir = test_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, r#"{"sound":false}"#).unwrap();

        assert_eq!(
            Config::load(&path),
            Config {
                desktop: true,
                sound: false,
            }
        );

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_round_trips() {
        let dir = test_dir();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let config = Config {
            desktop: false,
            sound: true,
        };

        config.save(&path).unwrap();

        assert_eq!(Config::load(&path), config);

        fs::remove_dir_all(&dir).unwrap();
    }
}
