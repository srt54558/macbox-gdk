//! What the user wrote down: where their files live, the PC key bindings, and
//! the button-prompt icon labels.
//!
//! Resolution order for each value: environment variable, then the config
//! file (`MACBOX_CONFIG`, else `./macbox.toml`), then the default.
//! See `macbox.example.toml` at the repository root.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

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
    /// The PC key bindings (`[input]`); empty keeps the built-in tables.
    pub input: InputConfig,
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
    /// `[input]`: the PC key bindings, empty when the file names none.
    #[serde(default)]
    input: InputConfig,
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
    /// Loads configuration from the environment and the config file, writing
    /// the default file when there is none (see [`locate`]).
    pub fn load() -> Result<Self> {
        let cwd = std::env::current_dir().context("cannot tell the working directory")?;
        Self::load_from(&cwd, |k| std::env::var_os(k))
    }

    /// [`load`] against an explicit working directory and environment, so a
    /// test can look in a directory of its own without changing the process's.
    fn load_from(cwd: &Path, env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Result<Self> {
        let source = match locate(cwd, &env)? {
            Location::Found(path) | Location::Written(path) => Some(path),
            Location::None => None,
        };
        let parsed: FileConfig = match &source {
            Some(path) => {
                let text = std::fs::read_to_string(path)
                    .with_context(|| format!("reading {}", path.display()))?;
                // The one line that says which file this run is reading, so
                // "I edited it and nothing changed" has an answer.
                println!("macbox: config source: {}", path.display());
                // A file that does not parse falls back to the built-in defaults
                // rather than stopping the launch: it is the user's file, and a
                // half-edited one should not brick the launcher.
                match toml::from_str(&text) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        eprintln!(
                            "macbox: {} could not be parsed ({error}); using the built-in defaults",
                            path.display()
                        );
                        FileConfig::default()
                    }
                }
            }
            None => FileConfig::default(),
        };
        // Both sections are checked here, once, against the vocabulary the
        // tables use: a typo names the file and the entry instead of quietly
        // binding nothing. The name is the file that was read, so the message
        // points at the file the user has to edit.
        let (input, prompts) = (parsed.input, parsed.prompts);
        if let Some(path) = &source {
            input.validate(path)?;
            prompts.validate(path)?;
        }
        let mut config = Self::resolve(parsed.paths, source, env)?;
        config.input = input;
        config.prompts = prompts;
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
            // The two sections are not read from the environment: `load`
            // attaches them once the file has been checked.
            input: InputConfig::default(),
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


/// The default config file: `macbox.example.toml` itself, with every value
/// commented out, so the file a first run writes changes nothing until it is
/// edited.
pub const DEFAULT_CONFIG: &str = include_str!("../../../macbox.example.toml");

/// The config file a first run writes, in the platform's own place:
/// `~/Library/Application Support/macbox/macbox.toml` on macOS,
/// `%APPDATA%\\macbox\\macbox.toml` on Windows, and
/// `$XDG_CONFIG_HOME/macbox/macbox.toml` (else `~/.config/macbox/macbox.toml`)
/// elsewhere.
pub fn user_config_path() -> Result<PathBuf> {
    user_path(|k| std::env::var_os(k))
}

/// [`user_config_path`] against an environment a test can fill in.
fn user_path(env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Result<PathBuf> {
    let base = user_config_dir(&env).context("cannot tell a user config directory; set MACBOX_CONFIG")?;
    Ok(base.join("macbox").join("macbox.toml"))
}

/// The platform's directory for a program's configuration.
fn user_config_dir(env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        env("HOME").map(|home| PathBuf::from(home).join("Library").join("Application Support"))
    } else if cfg!(windows) {
        env("APPDATA").map(PathBuf::from)
    } else {
        env("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|dir| !dir.as_os_str().is_empty())
            .or_else(|| env("HOME").map(|home| PathBuf::from(home).join(".config")))
    }
}

/// Where the config file is.
enum Location {
    /// It was there, and is read.
    Found(PathBuf),
    /// It was not there, and [`DEFAULT_CONFIG`] was just written to it.
    Written(PathBuf),
    /// There is no file and no place to write one: the built-in defaults.
    None,
}

/// Finds the config file, in the order that decides which one wins:
///
/// 1. the path `MACBOX_CONFIG` names, which is created when it is missing;
/// 2. `./macbox.toml`, used when it is there and **never created** (the
///    repository's own copy is a developer's, not a user file);
/// 3. the user's own file ([user_config_path]), created when it is missing;
/// 4. nothing, i.e. the built-in defaults.
///
/// Every path a file is written to is checked with [ensure_outside_repo] first,
/// so a config is never created inside a MacBox source tree.
fn locate(cwd: &Path, env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Result<Location> {
    if let Some(path) = explicit_config_path(&env) {
        if path.is_file() {
            return Ok(Location::Found(path));
        }
        write_default(&path)?;
        return Ok(Location::Written(path));
    }
    // One file, and only one: the user's own. A macbox.toml beside the launcher
    // used to be a second source, which made "which file am I editing" a
    // question; MACBOX_CONFIG above is the only way to point somewhere else.
    let _ = cwd;
    let path = match user_path(&env) {
        Ok(path) => path,
        Err(_) => {
            // Nowhere to write a file: the built-in defaults already say what
            // an empty one would, so this is not an error.
            return Ok(Location::None);
        }
    };
    if path.is_file() {
        return Ok(Location::Found(path));
    }
    write_default(&path)?;
    Ok(Location::Written(path))
}

/// Writes [`DEFAULT_CONFIG`] to `path`, creating its directory, and never over
/// an existing file.
fn write_default(path: &Path) -> Result<()> {
    ensure_outside_repo(path).with_context(|| format!("writing {}", path.display()))?;
    if path.is_file() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(path, DEFAULT_CONFIG).with_context(|| format!("writing {}", path.display()))?;
    println!("macbox: wrote the default config to {}", path.display());
    Ok(())
}

/// The keys this build reads, as `<section>.<key>`, with the words a line can
/// use to mention one (a section header mentions every key of its section).
const CONFIG_KEYS: &[(&str, &[&str])] = &[
    ("paths.game_dir", &["game_dir"]),
    ("paths.cache_dir", &["cache_dir"]),
    ("paths.data_dir", &["data_dir"]),
    ("paths.test_titles", &["test_titles"]),
    ("paths.fidelityfx_dir", &["fidelityfx_dir"]),
    ("input.map", &["[input.map]", "[input]"]),
    ("prompts.movie", &["movie"]),
    ("prompts.clamp", &["clamp"]),
    ("prompts.icons", &["[prompts.icons]", "[prompts]"]),
];

/// The keys of [`CONFIG_KEYS`] that `text` does not mention at all, set or
/// commented: what a newer build would add to this file.
pub fn missing_keys(text: &str) -> Vec<&'static str> {
    CONFIG_KEYS
        .iter()
        .filter(|(_, words)| {
            !words
                .iter()
                .any(|word| text.lines().any(|line| mentions(line, word)))
        })
        .map(|(key, _)| *key)
        .collect()
}

/// Whether one line names `word`, set or commented: the `#` and the spaces of
/// a commented line are skipped, so `# [prompts]` mentions the section.
fn mentions(line: &str, word: &str) -> bool {
    let line = line.trim();
    let line = line.strip_prefix('#').unwrap_or(line).trim_start();
    if word.starts_with('[') {
        return line.starts_with(word);
    }
    match line.strip_prefix(word) {
        Some(rest) => rest.is_empty() || rest.starts_with('=') || rest.starts_with([' ', '\t']),
        None => false,
    }
}

/// The `[paths]`, `[input]` and `[prompts]` blocks of [`DEFAULT_CONFIG`], so
/// the keys a file lacks can be appended without inventing new text.
fn template_blocks() -> Option<[String; 3]> {
    let text = DEFAULT_CONFIG;
    let paths = text.find("[paths]")?;
    let input = text.find("# [input]")?;
    // The prompts block ships uncommented: those labels are the launcher's own
    // defaults, so appending them is meant to change what a cap draws.
    let prompts = text.find("[prompts]")?;
    (paths < input && input < prompts).then(|| {
        [
            commented(&text[paths..input]),
            commented(&text[input..prompts]),
            text[prompts..].to_string(),
        ]
    })
}

/// A block of the template with every line that is not already a comment
/// commented, so appending it can neither set a value the file already has nor
/// repeat a `[table]` header (which TOML refuses).
fn commented(block: &str) -> String {
    block
        .lines()
        .map(|line| {
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                line.to_owned()
            } else {
                format!("# {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_owned()
}

/// Appends the commented blocks of this build's keys that `path`'s file does
/// not mention, keeping every line the user wrote, and returns the keys added.
///
/// The block it wrote last time is replaced rather than added to, so running
/// this twice changes nothing; a file that is not there is written from
/// [`DEFAULT_CONFIG`] whole.
pub fn write_config(path: &Path) -> Result<Vec<&'static str>> {
    if !path.is_file() {
        write_default(path)?;
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading {}", path.display()))?;
    // Everything before the block written last time; the user's own text is
    // never touched.
    let body = match text.find(APPENDIX_START) {
        Some(at) => text[..at].trim_end().to_owned(),
        None => text.trim_end().to_owned(),
    };
    let missing = missing_keys(&body);
    let mut out = body;
    if let Some([paths, input, prompts]) = template_blocks() {
        let mut blocks = Vec::new();
        if missing.iter().any(|key| key.starts_with("paths.")) {
            blocks.push(paths);
        }
        if missing.contains(&"input.map") {
            blocks.push(input);
        }
        if missing.iter().any(|key| key.starts_with("prompts.")) {
            blocks.push(prompts);
        }
        if !blocks.is_empty() {
            out.push_str("\n\n");
            out.push_str(APPENDIX_START);
            out.push('\n');
            for block in blocks {
                out.push_str(&block);
                out.push_str("\n\n");
            }
            out.push_str(APPENDIX_END);
        }
    }
    let out = if out.is_empty() { out } else { out + "\n" };
    if out == text {
        // The block that is there already says everything this build knows.
        return Ok(Vec::new());
    }
    ensure_outside_repo(path).with_context(|| format!("writing {}", path.display()))?;
    std::fs::write(path, &out).with_context(|| format!("writing {}", path.display()))?;
    if !missing.is_empty() {
        println!(
            "macbox: added {} config key(s): [{}]",
            missing.len(),
            missing.join(", ")
        );
    }
    Ok(missing)
}

/// The line [`write_config`] starts its own block with; everything from here to
/// [`APPENDIX_END`] is replaced on the next run.
const APPENDIX_START: &str = "# --- added by --write-config: keys this file was missing ---";
/// The line that ends [`write_config`]'s block.
const APPENDIX_END: &str = "# --- end of the added keys ---";

/// One action's keys (`[[input.map]]`): any of `keys` held writes `pad`
/// while one of `contexts` is live.
///
/// The words are the tables' own (`sprint`, `menu`, `Escape`, `left_stick`,
/// `on_foot`); [`InputConfig::validate`] refuses anything else, so a typo is a
/// load error that names the entry, not a key that silently does nothing.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputEntry {
    /// The action's name, one of [`ACTIONS`].
    pub action: String,
    /// The keys that fire it, by name: `Escape`, `F5`, `ShiftLeft`, `A`, ...
    #[serde(default)]
    pub keys: Vec<String>,
    /// The pad target it writes: `a`, `menu`, `left_x-`, ... Empty keeps the
    /// target the action already has.
    #[serde(default)]
    pub pad: String,
    /// The game states it is live in: `any`, `on_foot`, `in_vehicle`, `menu`,
    /// `cutscene`. Empty is `any`, which is today's unscoped behaviour.
    #[serde(default)]
    pub contexts: Vec<String>,
}

impl InputEntry {
    /// The pad target the entry writes, as [`PAD_TARGETS`] spells it: `pad`
    /// when it names one, else the target the action already has.
    pub fn target(&self) -> Option<&'static str> {
        if self.pad.trim().is_empty() {
            action_target(&self.action)
        } else {
            pad_target(&self.pad)
        }
    }

    /// The context mask the entry is live in; everything when it names nothing.
    pub fn context_mask(&self) -> Option<u8> {
        let mut mask = 0;
        for word in &self.contexts {
            mask |= context_mask(word)?;
        }
        Some(if mask == 0 { CONTEXT_ANY } else { mask })
    }

    /// The virtual keys the entry's `keys` name, in the order they were given.
    pub fn virtual_keys(&self) -> Vec<u8> {
        self.keys.iter().filter_map(|name| key_vk(name)).collect()
    }

    /// Checks the entry's words against the tables' vocabulary, naming `file`
    /// and the entry that is wrong.
    fn validate(&self, file: &Path) -> Result<()> {
        let at = format!(
            "{}: [input.map] action = {:?}",
            file.display(),
            self.action
        );
        if action(&self.action).is_none() {
            anyhow::bail!("{at} names no pad target");
        }
        if !self.pad.trim().is_empty() && pad_target(&self.pad).is_none() {
            anyhow::bail!("{at} pad = {:?} names no pad target", self.pad);
        }
        if self.keys.is_empty() {
            anyhow::bail!("{at} names no key");
        }
        for name in &self.keys {
            if key_vk(name).is_none() {
                anyhow::bail!("{at} key = {:?} is not a key name", name);
            }
        }
        for word in &self.contexts {
            if context_mask(word).is_none() {
                anyhow::bail!(
                    "{at} context = {:?} is not a context \
                     (any, on_foot, in_vehicle, menu, cutscene)",
                    word
                );
            }
        }
        Ok(())
    }
}

/// The PC key bindings (`[input]`), empty when the config names none.
///
/// An entry replaces the binding of the action it names and adds one the table
/// does not have; the actions it does not name keep the built-in table, so a
/// file that remaps three keys does not lose walking.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputConfig {
    /// One entry per action.
    #[serde(default)]
    pub map: Vec<InputEntry>,
}

impl InputConfig {
    /// Checks every entry; the first bad one names itself and `file`.
    pub fn validate(&self, file: &Path) -> Result<()> {
        for entry in &self.map {
            entry.validate(file)?;
        }
        Ok(())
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

/// The actions the two built-in layouts have: what an `[input.map]` entry may
/// name. An entry takes over its action's binding, so a name the tables do not
/// have would bind nothing.
pub const ACTIONS: &[&str] = &[
    "aim",
    "camera",
    "cancel",
    "confirm",
    "cover",
    "crouch",
    "dpad_down",
    "dpad_left",
    "dpad_right",
    "dpad_up",
    "enter_vehicle",
    "fire",
    "interact",
    "jump",
    "look_behind",
    "look_down",
    "look_left",
    "look_right",
    "look_up",
    "move_back",
    "move_forward",
    "move_left",
    "move_right",
    "pause",
    "sprint",
    "weapon_wheel",
];

/// Every pad target the stand-in pad has, as `[input.map]` spells one: a
/// button, a trigger, or one stick axis pushed one way.
pub const PAD_TARGETS: &[&str] = &[
    "a",
    "b",
    "x",
    "y",
    "menu",
    "view",
    "left_shoulder",
    "right_shoulder",
    "left_stick",
    "right_stick",
    "up",
    "down",
    "left",
    "right",
    "lt",
    "rt",
    "left_x+",
    "left_x-",
    "left_y+",
    "left_y-",
    "right_x+",
    "right_x-",
    "right_y+",
    "right_y-",
];

/// The context bits [`context_mask`] returns. `input_actions::Context` names
/// the same bits, and a test there keeps the two lists equal.
const ON_FOOT: u8 = 0x1;
const IN_VEHICLE: u8 = 0x2;
const MENU: u8 = 0x4;
const CUTSCENE: u8 = 0x8;
const CONTEXT_ANY: u8 = ON_FOOT | IN_VEHICLE | MENU | CUTSCENE;

/// A name as the tables spell it: trimmed, lower case, `-` and space as `_`.
fn word(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace(['-', ' '], "_")
}

/// The canonical spelling of an action name in [`ACTIONS`], or `None` for a
/// name the tables do not have.
pub fn action(name: &str) -> Option<&'static str> {
    let name = word(name);
    ACTIONS.iter().copied().find(|known| *known == name)
}

/// The pad target an action name means, as [`PAD_TARGETS`] spells it. The
/// action names of both tables are here, plus the aliases the older map file
/// took (`menu`, `confirm`, `cover`, `horn`, `exit_vehicle`, ...), so one
/// vocabulary serves the file and the `MACBOX_INPUT_MAP` compatibility alias.
pub fn action_target(name: &str) -> Option<&'static str> {
    Some(match word(name).as_str() {
        "menu" | "pause" => "menu",
        "view" | "camera" => "view",
        "confirm" | "sprint" => "a",
        "cancel" => "b",
        "jump" => "x",
        "enter_vehicle" | "exit_vehicle" => "y",
        "dpad_up" => "up",
        "dpad_down" => "down",
        "dpad_left" => "left",
        "dpad_right" => "right",
        "weapon_wheel" | "cover" => "left_shoulder",
        "interact" => "right_shoulder",
        "crouch" | "horn" => "left_stick",
        "look_behind" => "right_stick",
        "fire" => "lt",
        "aim" => "rt",
        "move_left" => "left_x-",
        "move_right" => "left_x+",
        "move_back" => "left_y-",
        "move_forward" => "left_y+",
        "look_left" => "right_x-",
        "look_right" => "right_x+",
        "look_down" => "right_y-",
        "look_up" => "right_y+",
        _ => return None,
    })
}

/// The pad target a `pad` name means, as [`PAD_TARGETS`] spells it; the
/// table's own names, plus the short forms a pad has (`lb`, `r3`, `start`,
/// `dpad_up`, ...). A `+` or `-` is part of an axis name, so the case is the
/// only thing folded here.
pub fn pad_target(name: &str) -> Option<&'static str> {
    let name = name.trim().to_ascii_lowercase();
    if let Some(canonical) = PAD_TARGETS.iter().find(|target| **target == name) {
        return Some(canonical);
    }
    Some(match name.as_str() {
        "start" => "menu",
        "back" => "view",
        "lb" | "left_bumper" => "left_shoulder",
        "rb" | "right_bumper" => "right_shoulder",
        "l3" => "left_stick",
        "r3" => "right_stick",
        "dpad_up" => "up",
        "dpad_down" => "down",
        "dpad_left" => "left",
        "dpad_right" => "right",
        "left_trigger" => "lt",
        "right_trigger" => "rt",
        _ => return None,
    })
}

/// The virtual key a key name means: `Escape`, `Enter`, `Space`, `Tab`,
/// `Backspace`, `ShiftLeft`, `ShiftRight`, `ControlLeft`, `ControlRight`,
/// `AltLeft`, `AltRight`, `F1`..`F12`, `A`..`Z`, `0`..`9`, `Up`,
/// `Down`, `Left`, `Right`.
///
/// A name is matched without its case, and the short spellings of the older map
/// file (`Esc`, `Return`, `LShift`, `LCtrl`, `LAlt`, ...) are accepted too, so
/// one parser serves both files. `None` is a name no key has.
pub fn key_vk(name: &str) -> Option<u8> {
    let name = name.trim().to_ascii_uppercase();
    let bytes = name.as_bytes();
    if bytes.len() == 1 && bytes[0].is_ascii_alphanumeric() {
        return Some(bytes[0]);
    }
    Some(match name.as_str() {
        "ENTER" | "RETURN" => 0x0D,
        "SPACE" => 0x20,
        "TAB" => 0x09,
        "ESC" | "ESCAPE" => 0x1B,
        "BACKSPACE" | "BACK" => 0x08,
        "SHIFT" | "LSHIFT" | "SHIFTLEFT" => 0xA0,
        "RSHIFT" | "SHIFTRIGHT" => 0xA1,
        "CTRL" | "CONTROL" | "LCTRL" | "CONTROLLEFT" => 0xA2,
        "RCTRL" | "CONTROLRIGHT" => 0xA3,
        "ALT" | "LALT" | "ALTLEFT" => 0xA4,
        "RALT" | "ALTRIGHT" => 0xA5,
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        _ => {
            let number = name.strip_prefix('F')?.parse::<u8>().ok()?;
            if !(1..=12).contains(&number) {
                return None;
            }
            return Some(0x6F + number);
        }
    })
}

/// The context mask a word means: `any`, `on_foot`, `in_vehicle`, `menu`,
/// `cutscene` (dashes and underscores are interchangeable, case-insensitive).
pub fn context_mask(name: &str) -> Option<u8> {
    Some(match word(name).as_str() {
        "any" => CONTEXT_ANY,
        "on_foot" | "onfoot" => ON_FOOT,
        "in_vehicle" | "invehicle" | "vehicle" | "driving" => IN_VEHICLE,
        "menu" => MENU,
        "cutscene" => CUTSCENE,
        _ => return None,
    })
}

/// The config file explicitly named by the environment, if any. An empty
/// `MACBOX_CONFIG` means unset, like the other path variables.
fn explicit_config_path(env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    env("MACBOX_CONFIG")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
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
        // The example is the template a first run writes, so every value in it
        // is a comment: copying it into place changes nothing.
        let text = include_str!("../../../macbox.example.toml");
        let parsed: FileConfig = toml::from_str(text).unwrap();
        assert!(parsed.paths.game_dir.is_none());
        assert!(parsed.input.map.is_empty());
        // The icons are not commented: the template ships the default labels, so
        // a first run draws keys with no editing at all.
        assert_eq!(parsed.prompts.icons.len(), PromptsConfig::default_icons().len());
        assert_eq!(
            parsed.prompts.icons.first().map(|icon| icon.text.clone()),
            Some("\u{2191}".to_string())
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


    /// The file's two new sections are optional: a config that does not name
    /// them (today's `macbox.toml») parses to empty ones.
    #[test]
    fn the_keymap_sections_are_optional() {
        let text = include_str!("../../../macbox.example.toml");
        let parsed: FileConfig = toml::from_str(text).unwrap();
        assert!(parsed.input.map.is_empty());
        assert!(parsed.prompts.movie.is_none());
        assert!(!parsed.prompts.clamp);
        assert_eq!(parsed.prompts.icons.len(), PromptsConfig::default_icons().len());
        // An empty file takes the built-in defaults for both sections.
        let bare: FileConfig = toml::from_str("").unwrap();
        assert!(bare.input.map.is_empty());
        assert!(bare.prompts.icons.is_empty(), "no file means no labels");
        assert!(bare.paths.game_dir.is_none());
    }

    #[test]
    fn the_keymap_sections_parse() {
        let text = r#"
[paths]
game_dir = '/outside/repo/title'

[input]
[[input.map]]
action = "sprint"
keys = ["ShiftLeft", "ShiftRight", "Enter"]
pad = "a"
contexts = ["on_foot", "in_vehicle"]

[[input.map]]
action = "cancel"
keys = ["R", "Backspace"]
pad = "b"

[prompts]
movie = '/outside/repo/input_icons.gfx'
clamp = true

[[prompts.icons]]
icon = 30
text = "Enter"
"#;
        let parsed: FileConfig = toml::from_str(text).expect("both sections parse");
        let sprint = &parsed.input.map[0];
        assert_eq!(sprint.action, "sprint");
        assert_eq!(sprint.virtual_keys(), vec![0xA0, 0xA1, 0x0D]);
        assert_eq!(sprint.target(), Some("a"));
        assert_eq!(sprint.context_mask(), Some(0x3));
        // A second entry is a second action, scoped nowhere in particular and
        // writing the target its action already has.
        let cancel = &parsed.input.map[1];
        assert_eq!(
            cancel.context_mask(),
            Some(CONTEXT_ANY),
            "contexts default to any"
        );
        assert_eq!(cancel.target(), Some("b"));
        assert_eq!(
            parsed.prompts.movie.as_ref().unwrap(),
            &PathBuf::from("/outside/repo/input_icons.gfx")
        );
        assert!(parsed.prompts.clamp);
        assert_eq!(parsed.prompts.icons[0].icon, 30);
        assert_eq!(parsed.prompts.icons[0].text, "Enter");
        // The sections are valid as they stand.
        let file = Path::new("macbox.toml");
        parsed.input.validate(file).unwrap();
        parsed.prompts.validate(file).unwrap();
    }

    #[test]
    fn key_names_parse() {
        // Every name the config documents, one virtual key each.
        for (name, vk) in [
            ("Escape", 0x1B),
            ("Enter", 0x0D),
            ("Space", 0x20),
            ("Tab", 0x09),
            ("Backspace", 0x08),
            ("ShiftLeft", 0xA0),
            ("ShiftRight", 0xA1),
            ("ControlLeft", 0xA2),
            ("ControlRight", 0xA3),
            ("AltLeft", 0xA4),
            ("AltRight", 0xA5),
            ("Up", 0x26),
            ("Down", 0x28),
            ("Left", 0x25),
            ("Right", 0x27),
            ("A", b'A'),
            ("Z", b'Z'),
            ("0", b'0'),
            ("9", b'9'),
            ("F1", 0x70),
            ("F12", 0x7B),
        ] {
            assert_eq!(key_vk(name), Some(vk), "{name}");
        }
        // The case, the spaces around a name and the older spellings are the
        // same key, which is what lets one parser serve both files.
        assert_eq!(key_vk(" escape "), Some(0x1B));
        assert_eq!(key_vk("lshift"), Some(0xA0));
        assert_eq!(key_vk("RAlt"), Some(0xA5));
        assert_eq!(key_vk("return"), Some(0x0D));
        assert_eq!(key_vk("f5"), Some(0x74));
        // A name no key has is refused, and so are the F keys past the twelve.
        for name in ["", " ", "Escapee", "LDuck", "F0", "F13", "Mouse1", "Shift+W"] {
            assert_eq!(key_vk(name), None, "{name:?}");
        }
    }

    #[test]
    fn every_action_and_pad_target_is_in_the_vocabulary() {
        for action in ACTIONS {
            let target =
                action_target(action).unwrap_or_else(|| panic!("{action} names no target"));
            assert!(PAD_TARGETS.contains(&target), "{action} -> {target}");
        }
        for target in PAD_TARGETS {
            assert_eq!(pad_target(target), Some(*target));
        }
        // An action's canonical spelling folds the case and the dashes.
        assert_eq!(action("Enter-Vehicle"), Some("enter_vehicle"));
        assert_eq!(action("fly"), None);
        // The aliases the older map file used still name a target, and the
        // short forms a pad has are the same target.
        assert_eq!(action_target("menu"), Some("menu"));
        assert_eq!(action_target("cover"), Some("left_shoulder"));
        assert_eq!(action_target("fly"), None);
        assert_eq!(pad_target("lb"), Some("left_shoulder"));
        assert_eq!(pad_target("throttle"), None);
        // The contexts are the four bits and `any».
        assert_eq!(context_mask("any"), Some(CONTEXT_ANY));
        assert_eq!(context_mask("on-foot"), Some(ON_FOOT));
        assert_eq!(context_mask("vehicle"), Some(IN_VEHICLE));
        assert_eq!(context_mask("menu"), Some(MENU));
        assert_eq!(context_mask("cutscene"), Some(CUTSCENE));
        assert_eq!(context_mask("driving2"), None);
    }

    #[test]
    fn a_bad_entry_is_refused_with_the_file_and_the_entry() {
        let file = Path::new("macbox.toml");
        let cases = [
            (
                "action = 'fly'\nkeys = ['F']\n",
                "macbox.toml: [input.map] action = \"fly\" names no pad target",
            ),
            (
                "action = 'jump'\nkeys = ['F']\npad = 'throttle'\n",
                "macbox.toml: [input.map] action = \"jump\" pad = \"throttle\" names no pad target",
            ),
            (
                "action = 'jump'\nkeys = ['Escapee']\n",
                "macbox.toml: [input.map] action = \"jump\" key = \"Escapee\" is not a key name",
            ),
            (
                "action = 'jump'\nkeys = ['F']\ncontexts = ['driving2']\n",
                concat!(
                    "macbox.toml: [input.map] action = \"jump\" context = \"driving2\" ",
                    "is not a context (any, on_foot, in_vehicle, menu, cutscene)",
                ),
            ),
        ];
        for (text, message) in cases {
            let entry: InputEntry = toml::from_str(text).expect("the entry parses");
            let error = entry.validate(file).expect_err("the entry is refused");
            assert_eq!(error.to_string(), message);
        }
        // An entry with no key binds nothing, and says so.
        let empty: InputEntry = toml::from_str("action = 'jump'\n").unwrap();
        assert!(empty.validate(file).is_err());
    }

    #[test]
    fn the_movie_must_stay_outside_the_repository() {
        let file = Path::new("macbox.toml");
        let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("input_icons.gfx");
        let config = PromptsConfig {
            movie: Some(inside),
            ..Default::default()
        };
        let error = config.validate(file).expect_err("the movie is inside the tree");
        let message = format!("{error:#}");
        assert!(
            message.contains("macbox.toml: [prompts] movie = "),
            "{message}"
        );
        assert!(message.contains("outside"), "{message}");
        // A path outside the tree is taken as it is, and need not exist yet.
        let temp = tempfile::tempdir().unwrap();
        PromptsConfig {
            movie: Some(temp.path().join("input_icons.gfx")),
            ..Default::default()
        }
        .validate(file)
        .unwrap();
        // No movie is nothing to check.
        PromptsConfig::default().validate(file).unwrap();
    }

    /// End to end: the file `MACBOX_CONFIG» names is read, and a bad entry is
    /// reported with the file name the user typed.
    #[test]
    fn loading_a_file_names_the_entry_that_is_wrong() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("macbox.toml");
        std::fs::write(
            &path,
            "[input]\n[[input.map]]\naction = \"fly\"\nkeys = [\"F\"]\n",
        )
        .unwrap();
        let env = env(vec![("MACBOX_CONFIG", path.display().to_string())]);
        let error = Config::load_from(dir.path(), &env).expect_err("the entry is refused");
        let message = format!("{error:#}");
        assert!(
            message.contains("macbox.toml: [input.map] action = \"fly\" names no pad target"),
            "{message}"
        );
        assert!(message.contains(&path.display().to_string()), "{message}");
    }


    /// An environment for [`user_path`] and [`locate`]: the values a test
    /// fills in, and nothing else, so no test touches the process's own.
    fn env(pairs: Vec<(&'static str, String)>) -> impl Fn(&str) -> Option<OsString> {
        move |key| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| OsString::from(value))
        }
    }

    /// The three variables that place a user's config, all pointing at `dir`:
    /// whichever one this host reads, the file lands under it.
    fn home(dir: &Path) -> Vec<(&'static str, String)> {
        let at = dir.display().to_string();
        vec![
            ("HOME", at.clone()),
            ("APPDATA", at.clone()),
            ("XDG_CONFIG_HOME", at),
        ]
    }

    #[test]
    fn the_user_config_is_the_platforms_own_file() {
        let env = env(vec![
            ("HOME", "/home/tester".to_owned()),
            ("APPDATA", "/appdata".to_owned()),
            ("XDG_CONFIG_HOME", "/xdg".to_owned()),
        ]);
        let path = user_path(&env).unwrap();
        assert!(path.ends_with("macbox/macbox.toml"), "{}", path.display());
        if cfg!(target_os = "macos") {
            assert_eq!(
                path,
                PathBuf::from("/home/tester/Library/Application Support/macbox/macbox.toml")
            );
        } else if cfg!(windows) {
            assert_eq!(path, PathBuf::from("/appdata/macbox/macbox.toml"));
        } else {
            assert_eq!(path, PathBuf::from("/xdg/macbox/macbox.toml"));
        }
    }

    #[test]
    fn the_template_is_the_built_in_defaults() {
        let parsed: FileConfig = toml::from_str(DEFAULT_CONFIG).expect("the template parses");
        assert!(parsed.paths.game_dir.is_none());
        assert!(parsed.paths.cache_dir.is_none());
        assert!(parsed.paths.data_dir.is_none());
        assert!(parsed.paths.test_titles.is_empty());
        assert!(parsed.paths.fidelityfx_dir.is_none());
        assert!(parsed.input.map.is_empty());
        assert!(parsed.prompts.movie.is_none());
        assert!(!parsed.prompts.clamp);
        assert_eq!(parsed.prompts.icons, PromptsConfig::default_icons());
        // Every key this build reads is mentioned, so --check-config is quiet
        // on the file a first run wrote.
        assert_eq!(missing_keys(DEFAULT_CONFIG), Vec::<&str>::new());
    }

    #[test]
    fn the_default_config_is_written_once() {
        let home_dir = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let env = env(home(home_dir.path()));
        let first = Config::load_from(cwd.path(), &env).expect("a first run");
        let path = first.source.clone().expect("the file it wrote");
        assert!(path.starts_with(home_dir.path()), "{}", path.display());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DEFAULT_CONFIG);
        assert!(first.game_dir.is_none());
        assert!(first.input.map.is_empty());
        assert_eq!(first.prompts.icons, PromptsConfig::default_icons());
        // A second run finds the same file, and does not write it again.
        std::fs::write(&path, "[paths]\n# this line is the test's\n").unwrap();
        let second = Config::load_from(cwd.path(), &env).expect("a second run");
        assert_eq!(second.source, Some(path.clone()));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[paths]\n# this line is the test's\n"
        );
        // The repository's own file was never created beside the working
        // directory.
        assert!(!cwd.path().join("macbox.toml").exists());
    }

    #[test]
    fn a_missing_macbox_config_is_created_and_an_existing_one_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("not-yet-there").join("macbox.toml");
        let env = env(vec![("MACBOX_CONFIG", path.display().to_string())]);
        let cfg = Config::load_from(dir.path(), &env).expect("the file is created");
        assert_eq!(cfg.source.as_deref(), Some(path.as_path()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DEFAULT_CONFIG);
        // A file that is there is read as it is, never rewritten.
        std::fs::write(&path, "[paths]\ngame_dir = '/outside/repo/title'\n").unwrap();
        let cfg = Config::load_from(dir.path(), &env).expect("the file is read");
        assert_eq!(cfg.game_dir.as_deref(), Some(Path::new("/outside/repo/title")));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[paths]\ngame_dir = '/outside/repo/title'\n"
        );
    }

    #[test]
    fn a_config_beside_the_launcher_is_ignored_and_the_user_file_wins() {
        let cwd = tempfile::tempdir().unwrap();
        let home_dir = tempfile::tempdir().unwrap();
        let local = cwd.path().join("macbox.toml");
        std::fs::write(&local, "[paths]\n#[input]\n#[prompts]\n").unwrap();
        let env = env(home(home_dir.path()));
        let cfg = Config::load_from(cwd.path(), &env).expect("the user file");
        // One file only: the one in the user's own directory, created here.
        let source = cfg.source.expect("a source");
        assert!(!source.starts_with(cwd.path()), "{}", source.display());
        assert!(source.ends_with("macbox.toml"), "{}", source.display());
        // The file beside the launcher is left exactly as it was.
        let text = std::fs::read_to_string(&local).unwrap();
        assert_eq!(text, "[paths]\n#[input]\n#[prompts]\n");
    }

    #[test]
    fn a_config_inside_the_repository_is_never_created() {
        let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("macbox.toml");
        assert!(write_default(&inside).is_err());
        let env = env(vec![("MACBOX_CONFIG", inside.display().to_string())]);
        let cwd = tempfile::tempdir().unwrap();
        let error = Config::load_from(cwd.path(), &env).expect_err("refused, not created");
        assert!(format!("{error:#}").contains("outside"), "{error:#}");
        assert!(!inside.exists(), "the repository must not get a config");
    }

    #[test]
    fn the_keys_a_file_lacks_are_reported_and_appended_as_comments() {
        let old = "[paths]\ngame_dir = '/outside/repo/title'\n";
        let missing = missing_keys(old);
        assert_eq!(
            missing,
            vec![
                "paths.cache_dir",
                "paths.data_dir",
                "paths.test_titles",
                "paths.fidelityfx_dir",
                "input.map",
                "prompts.movie",
                "prompts.clamp",
                "prompts.icons",
            ]
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("macbox.toml");
        std::fs::write(&path, old).unwrap();
        assert_eq!(write_config(&path).unwrap(), missing);
        let text = std::fs::read_to_string(&path).unwrap();
        // The user's own line is untouched, and every added key is a comment.
        assert!(text.starts_with(old));
        // The file is still a config: the block added no second [paths] table.
        let parsed: FileConfig = toml::from_str(&text).expect("the appended file parses");
        assert_eq!(parsed.paths.game_dir.as_deref(), Some(Path::new("/outside/repo/title")));
        assert!(text.contains("# [paths]"), "{text}");
        assert!(text.contains("# [input]"), "{text}");
        // The prompts block ships active, so it is appended as it is.
        assert!(text.contains("[prompts]"), "{text}");
        for line in text.lines().filter(|line| line.contains("cache_dir")) {
            assert!(line.trim_start().starts_with('#'), "{line}");
        }
        assert_eq!(missing_keys(&text), Vec::<&str>::new());
        // Running it again changes nothing, and reports nothing new.
        assert_eq!(write_config(&path).unwrap(), Vec::<&str>::new());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        // A file that is not there is written whole.
        let fresh = dir.path().join("fresh/macbox.toml");
        assert_eq!(write_config(&fresh).unwrap(), Vec::<&str>::new());
        assert_eq!(std::fs::read_to_string(&fresh).unwrap(), DEFAULT_CONFIG);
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
