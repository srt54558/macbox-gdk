//! Where the user's files live.
//!
//! Resolution order for each value: environment variable, then the config
//! file (`MACBOX_CONFIG`, else `./macbox.toml`), then the default.
//! See `macbox.example.toml` at the repository root.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::controls::ControlsConfig;
use crate::policy::ensure_outside_repo;

#[derive(Debug, Default, Clone)]
pub struct Config {
    /// The user's dump of a console title.
    pub game_dir: Option<PathBuf>,
    /// Root for all derived data. Always outside the repository.
    pub cache_dir: PathBuf,
    /// What titles write and must keep (persistent local storage). Never
    /// inside the cache, which may be deleted at any time.
    pub data_dir: PathBuf,
    /// Other titles used to exercise platform-level code.
    pub test_titles: Vec<PathBuf>,
    /// The user's copy of AMD FidelityFX for PC (the folder with its
    /// upscaler DLL), which replaces a title's console build.
    pub fidelityfx_dir: Option<PathBuf>,
    /// Direct 1:1 key/mouse-to-action controls (`[controls]`).
    pub controls: ControlsConfig,
    /// The button-prompt icon labels (`[prompts]`); empty keeps today's look.
    pub prompts: PromptsConfig,
    /// The config file that was read, if any.
    pub source: Option<PathBuf>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    #[serde(default)]
    paths: FilePaths,
    /// `[controls]`: direct 1:1 key/mouse-to-action bindings.
    #[serde(default)]
    controls: ControlsConfig,
    /// `[prompts]`: the button-prompt icon labels, empty when the file names
    /// none.
    #[serde(default)]
    prompts: PromptsConfig,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FilePaths {
    game_dir: Option<PathBuf>,
    cache_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    #[serde(default)]
    test_titles: Vec<PathBuf>,
    fidelityfx_dir: Option<PathBuf>,
}

impl Config {
    /// Loads configuration from the environment and the config file.
    pub fn load() -> Result<Self> {
        let explicit = explicit_config_path(|k| std::env::var_os(k));
        let file = if let Some(p) = explicit {
            if p.is_file() {
                let text = std::fs::read_to_string(&p)
                    .with_context(|| format!("reading {}", p.display()))?;
                Some((p, text))
            } else {
                anyhow::bail!(
                    "MACBOX_CONFIG points at {}, which does not exist",
                    p.display()
                );
            }
        } else if let Some(path) = discover_config_path() {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            Some((path, text))
        } else {
            None
        };
        let (source, parsed) = match file {
            Some((path, text)) => {
                let parsed: FileConfig =
                    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
                // Checked here, once: a movie path outside the source tree, like
                // every other path this file names.
                parsed.controls.validate(&path)?;
                parsed.prompts.validate(&path)?;
                (Some(path), parsed)
            }
            None => (None, FileConfig::default()),
        };
        let mut config = Self::resolve(parsed.paths, source, |k| std::env::var_os(k))?;
        config.controls = parsed.controls;
        config.prompts = parsed.prompts;
        Ok(config)
    }

    fn resolve(
        file: FilePaths,
        source: Option<PathBuf>,
        env: impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> Result<Self> {
        let env_path = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let test_titles = match env("MACBOX_TEST_TITLES") {
            Some(v) if !v.is_empty() => std::env::split_paths(&v)
                .filter(|p| !p.as_os_str().is_empty())
                .collect(),
            _ => file.test_titles,
        };
        let cache_dir = env_path("MACBOX_CACHE_DIR")
            .or(file.cache_dir)
            .map_or_else(|| default_dir("cache"), Ok)?;
        let data_dir = env_path("MACBOX_DATA_DIR")
            .or(file.data_dir)
            .map_or_else(|| default_dir("data"), Ok)?;
        Ok(Config {
            game_dir: env_path("MACBOX_GAME_DIR").or(file.game_dir),
            cache_dir,
            data_dir,
            test_titles,
            fidelityfx_dir: env_path("MACBOX_FIDELITYFX_DIR").or(file.fidelityfx_dir),
            controls: ControlsConfig::default(),
            // Attached by `load` once the file has been checked.
            prompts: PromptsConfig::default(),
            source,
        })
    }

    /// Returns `<cache>/<sub>`, creating it, after checking the asset policy.
    pub fn cache_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.cache_dir, sub)
    }

    /// Returns `<data>/<sub>`, creating it, after checking the asset policy.
    pub fn data_subdir(&self, sub: &str) -> Result<PathBuf> {
        subdir(&self.data_dir, sub)
    }
}

/// One icon's key label (`[[prompts.icons]]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromptIcon {
    /// The icon's number: the `<n>` of the sheet's `Main_Button_<n>` class.
    pub icon: u32,
    /// What the key cap draws on it (`Enter`, `W`, ...).
    pub text: String,
}

/// The button-prompt icon labels (`[prompts]`): the launcher ships a default
/// table (see [`PromptsConfig::default_icons`]) and a config replaces it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromptsConfig {
    /// Our own movie for the title's icon sheet, outside the repository.
    #[serde(default)]
    pub movie: Option<PathBuf>,
    /// Squeeze a key cap wider than its icon back into the icon's box.
    #[serde(default)]
    pub clamp: bool,
    /// One label per icon.
    #[serde(default)]
    pub icons: Vec<PromptIcon>,
}

impl PromptsConfig {
    /// The labels the launcher ships with: the same table the generated config
    /// carries, so a run with no file at all still draws the keys the way the
    /// template says. Signs are the drawn ones the stroke font covers.
    #[must_use]
    pub fn default_icons() -> Vec<PromptIcon> {
        [
            (4, "\u{2191}"),
            (5, "\u{2193}"),
            (6, "\u{2190}"),
            (7, "\u{2192}"),
            (8, "\u{2191}"),
            (9, "\u{2192}"),
            (10, "\u{2191}"),
            (11, "\u{2192}"),
            (12, "W"),
            (13, "S"),
            (14, "A"),
            (15, "D"),
            (16, "Ctrl"),
            (17, "W"),
            (18, "W"),
            (19, "A"),
            (20, "W"),
            (21, "I"),
            (22, "K"),
            (23, "J"),
            (24, "L"),
            (25, "Z"),
            (26, "I"),
            (27, "I"),
            (28, "J"),
            (29, "I"),
            (30, "\u{21b5}"),
            (31, "R"),
            (32, "\u{23b5}"),
            (33, "F"),
            (34, "TAB"),
            (35, "\u{e002}"),
            (36, "Q"),
            (37, "\u{e001}"),
            (38, "ESC"),
            (39, "V"),
        ]
        .into_iter()
        .map(|(icon, text)| PromptIcon {
            icon,
            text: text.to_string(),
        })
        .collect()
    }

    /// Checks what can be checked without a title: the movie is a path like
    /// every other one, so it must stay outside the source tree.
    pub fn validate(&self, file: &Path) -> Result<()> {
        if let Some(movie) = &self.movie {
            ensure_outside_repo(movie).with_context(|| {
                format!(
                    "{}: [prompts] movie = {}",
                    file.display(),
                    movie.display()
                )
            })?;
        }
        Ok(())
    }
}

/// The config file explicitly named by the environment, if any. An empty
/// `MACBOX_CONFIG` means unset, like the other path variables.
fn explicit_config_path(env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    env("MACBOX_CONFIG")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Discovers `macbox.toml` when `MACBOX_CONFIG` is unset:
/// `./macbox.toml`, then next to the executable, then the user config dir.
fn discover_config_path() -> Option<PathBuf> {
    let cwd = PathBuf::from("macbox.toml");
    if cwd.is_file() {
        return Some(cwd);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let beside = dir.join("macbox.toml");
        if beside.is_file() {
            return Some(beside);
        }
    }
    let user_dir = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                let home = PathBuf::from(h);
                if cfg!(target_os = "macos") {
                    home.join("Library").join("Application Support")
                } else {
                    home.join(".config")
                }
            })
        });
    user_dir
        .map(|base| base.join("macbox").join("macbox.toml"))
        .filter(|p| p.is_file())
}

fn subdir(root: &Path, sub: &str) -> Result<PathBuf> {
    let dir = root.join(sub);
    ensure_outside_repo(&dir)?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

/// `%LOCALAPPDATA%/macbox/<name>` (elsewhere the XDG or home cache).
fn default_dir(name: &str) -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .context("cannot determine a user directory; set MACBOX_CACHE_DIR and MACBOX_DATA_DIR")?;
    Ok(base.join("macbox").join(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn environment_overrides_file() {
        let file = FilePaths {
            game_dir: Some("from-file".into()),
            cache_dir: Some("cache-from-file".into()),
            ..Default::default()
        };
        let env = |k: &str| (k == "MACBOX_GAME_DIR").then(|| OsString::from("from-env"));
        let cfg = Config::resolve(file, None, env).unwrap();
        assert_eq!(cfg.game_dir.unwrap(), PathBuf::from("from-env"));
        assert_eq!(cfg.cache_dir, PathBuf::from("cache-from-file"));
    }

    #[test]
    fn empty_env_values_are_ignored() {
        let file = FilePaths {
            game_dir: Some("from-file".into()),
            ..Default::default()
        };
        let env = |k: &str| (k == "MACBOX_GAME_DIR").then(OsString::new);
        let cfg = Config::resolve(file, None, env).unwrap();
        assert_eq!(cfg.game_dir.unwrap(), PathBuf::from("from-file"));
    }

    #[test]
    fn empty_test_titles_env_is_ignored() {
        let file = FilePaths {
            test_titles: vec!["from-file".into()],
            ..Default::default()
        };
        let env = |k: &str| (k == "MACBOX_TEST_TITLES").then(OsString::new);
        let cfg = Config::resolve(file, None, env).unwrap();
        assert_eq!(cfg.test_titles, vec![PathBuf::from("from-file")]);
    }

    #[test]
    fn test_titles_env_splits_paths() {
        let value = std::env::join_paths(["first", "second"]).unwrap();
        let file = FilePaths::default();
        let env = |k: &str| (k == "MACBOX_TEST_TITLES").then(|| value.clone());
        let cfg = Config::resolve(file, None, env).unwrap();
        assert_eq!(
            cfg.test_titles,
            vec![PathBuf::from("first"), PathBuf::from("second")]
        );
    }

    #[test]
    fn empty_config_env_is_ignored() {
        let empty = |k: &str| (k == "MACBOX_CONFIG").then(OsString::new);
        assert_eq!(explicit_config_path(empty), None);
        let set = |k: &str| (k == "MACBOX_CONFIG").then(|| OsString::from("custom.toml"));
        assert_eq!(
            explicit_config_path(set),
            Some(PathBuf::from("custom.toml"))
        );
    }

    #[test]
    fn example_config_parses() {
        let text = include_str!("../../../macbox.example.toml");
        let parsed: FileConfig = toml::from_str(text).unwrap();
        assert!(parsed.paths.game_dir.is_some());
        // The template ships the labels the launcher's table names, so a user
        // who copies it gets the keys drawn rather than nothing.
        assert!(parsed.prompts.movie.is_none());
        assert!(!parsed.prompts.clamp);
        assert_eq!(parsed.prompts.icons, PromptsConfig::default_icons());
    }

    #[test]
    fn a_prompts_section_replaces_the_labels() {
        let text = r#"
[paths]
game_dir = '/outside/repo/title'

[prompts]
movie = '/outside/repo/input_icons.gfx'
clamp = true

[[prompts.icons]]
icon = 30
text = "Enter"
"#;
        let parsed: FileConfig = toml::from_str(text).unwrap();
        assert_eq!(
            parsed.prompts.movie.as_deref(),
            Some(Path::new("/outside/repo/input_icons.gfx"))
        );
        assert!(parsed.prompts.clamp);
        assert_eq!(parsed.prompts.icons.len(), 1);
        assert_eq!(parsed.prompts.icons[0].icon, 30);
        assert_eq!(parsed.prompts.icons[0].text, "Enter");
        // A file without the section keeps the look the title shipped with.
        let bare: FileConfig = toml::from_str("[paths]\n").unwrap();
        assert!(bare.prompts.icons.is_empty());
    }

    #[test]
    fn controls_section_parses_one_to_one_bindings() {
        let text = r#"
[controls]
enter_vehicle = "G"
vehicle_accelerate = "W"
shoot = ["MouseLeft", "J"]
"#;
        let parsed: FileConfig = toml::from_str(text).unwrap();
        parsed.controls.validate(Path::new("macbox.toml")).unwrap();
        let resolved = parsed.controls.resolve();
        assert_eq!(
            resolved.keys_for("enter_vehicle"),
            &[crate::controls::InputCode::Key(b'G')]
        );
        assert_eq!(
            resolved.keys_for("vehicle_accelerate"),
            &[crate::controls::InputCode::Key(b'W')]
        );
        assert_eq!(
            resolved.keys_for("shoot"),
            &[
                crate::controls::InputCode::MouseLeft,
                crate::controls::InputCode::Key(b'J')
            ]
        );
    }

    #[test]
    fn cache_inside_repo_is_refused() {
        let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("cache");
        let cfg = Config {
            cache_dir: inside,
            ..Default::default()
        };
        assert!(cfg.cache_subdir("x").is_err());
    }

    #[test]
    fn data_inside_repo_is_refused() {
        let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
        let cfg = Config {
            data_dir: inside,
            ..Default::default()
        };
        assert!(cfg.data_subdir("x").is_err());
    }
}
