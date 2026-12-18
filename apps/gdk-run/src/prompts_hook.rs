//! Opt-in interception of the title's movie-address builder
//! (`MACBOX_PROMPTS_HOOK=1`).
//!
//! The UI runtime does not import the function that turns "the movie called
//! X" into the address of its bytes: it calls the title's own builder through
//! an 8-byte pointer in one of the image's data sections. This module
//! verifies that pointer slot and the class lookup's entry bytes (the profile
//! sites, behind the `MACBOX_TITLE_HOOKS` digest gate), puts
//! [`movie_address`] in the slot, and logs the movie names the runtime asks
//! for. Nothing is redrawn and no answer changes: every request still ends in
//! the title's own builder, so this only proves the interception point exists.
//!
//! To verify in game: with `MACBOX_TITLE_HOOKS=<profile with [prompts]>`,
//! `MACBOX_PROMPTS_HOOK=1` and `MACBOX_LOG=info`, the log shows
//! `prompts: intercepting the movie-address builder` once at startup, then
//! `prompts: the UI runtime asked for a movie` with `name="gamepad_icons.gfx"`
//! whenever button prompts appear (a menu, the quick-select wheel, a
//! tutorial). With the switch unset, none of this module runs.
//!
//! How many requests are logged is `MACBOX_PROMPTS_HOOK_LOG` (default 8,
//! clamped to 0..=512, and 0 logs none). The builder is not only the prompt
//! sheet's: it also answers blip textures (`blip_I6B.dds`, kind 5), so a cap
//! alone fills with those and never reaches the request this hook exists for.
//! A request that [always_logged] names (a `.gfx`/`.gfx2` sheet, anything
//! with `gamepad_icons`) is therefore logged whatever the cap says, and the
//! cap does not count it. On teardown [restore] logs one summary line: the
//! requests seen, the distinct names among them, and whether a
//! `gamepad_icons.*` was ever asked for. All of it is read-only, and so is the
//! dump; the movie substitution is the one path here that writes, and only when
//! `MACBOX_PROMPTS_MOVIE` asks for it.
//!
//! `MACBOX_PROMPTS_DUMP=<dir>` writes the movie each `.gfx`/`.gfx2` answer
//! holds to `<dir>/<name>-<call>.bin`, with a `<name>-<call>.json` sidecar.
//!
//! `MACBOX_PROMPTS_MOVIE=<path>` makes the answer our own. When the request
//! names the icon sheet (`input_icons` in it) and the answer text is a location
//! string for a movie of exactly the file's length
//! (`memory:$<16 hex digits>,<len>,<n>:<tag>`), the 16 digits — and only those
//! — are overwritten with the address of our own leaked copy of the file, so the
//! title reads our bytes instead of the ones it named. That is the path the
//! store asks on (kind 3: it looks a movie up by name and never reads the
//! address itself), and it serves kind 0 the same way. When the text is not such
//! a location string, the bytes it names are copied over instead, but only
//! after the header there passes `gfx::names_movie` (a signature and a length
//! field equal to that length), so a reused or relocated buffer is left alone.
//! Either way one `INFO` line per substitution says what went where.
//! `MACBOX_PROMPTS_MOVIE_RECOLOR=1` rewrites the movie's solid fill colours to
//! red before the copy: the tag structure is untouched, so the recoloured movie
//! parses exactly as the original did, and the change is visible in game rather
//! than identical to what the title had. Either switch implies
//! `MACBOX_PROMPTS_HOOK`, since a substitution needs an answer to substitute.
//! Teardown logs one line with the substitution count.
//!
//! `MACBOX_PROMPTS_MOVIE_LABELS=<icon>:<text>,...` draws a PC key's name over
//! the icons the movie exports — `30:Enter,31:Esc,32:Space,33:F` — as a white key
//! cap and black glyph outlines taken from the host's own fonts through GDI: two
//! `DefineShape3` characters per icon, one drawing the cap and one the label,
//! placed in the sprite where the console glyph was, in the box the icon
//! declared, with no font tag, no text tag and no external asset. An icon is
//! numbered the way its class name spells it (`...Main_Button_30` is icon 30),
//! the text is cut at twelve characters, and the labels are drawn on top of the
//! recolour when both switches are set. `MACBOX_PROMPTS_MOVIE_LABEL_SCALE=<n>`
//! multiplies the fitted em scale, one being the fit the reference draws with. One
//! `INFO` line per replaced icon says which class, character and tag it replaced,
//! then one line with the count; a character the host's fonts lack leaves its icon
//! exactly as it was, after one warning.
//! MACBOX_PROMPTS_LABEL_DEBUG=1 prints, for each icon, the box it was fitted into
//! and the box its outlines occupy, the em scale the fit gave, and how many
//! contours and points it drew; every icon left alone is printed with its reason.
//!//! The answer is not trusted: a live capture showed the store's
//! `memory:$<address, hex>,<length>,<number>:<tag>` text naming 28 KB of vertex
//! data, and a second one showed the bytes it named holding a coincidental
//! `FWS` (a 1.7 GB length field and a rectangle whose height ran backwards)
//! in heap data. So the dump tries several readings of the answer — the value
//! the builder wrote through `out`, its return register, the UI runtime texts
//! at either, and the first fields of the store object — and each is searched
//! at its address and, within `MACBOX_PROMPTS_DUMP_SCAN` bytes (MiB, default 16,
//! `0` turns it off) of it, for a movie signature. A hit counts only when the
//! formats crate parses it and its frame rectangle is consistent; the best
//! reading wins (a whole movie that exports classes, then a whole movie, then
//! one that runs off the end of the bytes), and only those bytes are written.
//!
//! The sidecar records `interpretation`, `address`, `movie_address`,
//! `offset`, `signature`, `classes`, `declared_length` (null when the
//! header's field is not a length a movie could have), `walked` (how far the
//! tag walk went), `complete`, `truncated`, `rect_sane`, `bytes_written` and
//! `guessed_length`. Every read goes through the loader's guarded reader, a
//! name is written once, and `MACBOX_PROMPTS_DUMP_MAX` (default 4, clamped to
//! `0..=64`) caps how many distinct names one run writes. All the switches are
//! off by default: with `MACBOX_PROMPTS_DUMP` unset, no answered movie is read and
//! no file is written.

//! Provenance: the sites and the UI runtime string conventions come from the
//! LarpCity "larp" project (LarpCity, CNF, Darner; GPL-3.0-or-later),
//! re-implemented with this crate's idioms; no code was copied. XCL
//! (GPL-2.0-only) was not consulted as code.

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(any(windows, test))]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::atomic::{AtomicU32, AtomicUsize};

#[cfg(any(windows, test))]
use gdk_core::title_hooks::{EntrySite, PointerSlot, PromptsConfig};
#[cfg(windows)]
use gdk_loader::LoadedImage;

/// The `[prompts]` section of `macbox.toml`, installed once by `run` before the
/// title starts. Empty until then, which is today's behaviour.
#[cfg(any(windows, test))]
static CONFIG: std::sync::Mutex<Option<gdk_core::config::PromptsConfig>> =
    std::sync::Mutex::new(None);

#[cfg(any(windows, test))]
static DERIVED_LABELS: std::sync::Mutex<Vec<(u32, String)>> = std::sync::Mutex::new(Vec::new());

/// Installs the `[controls]`-derived prompt labels so every 1:1 key rebind in
/// `[controls]` automatically updates the in-game button prompt icons.
#[cfg(any(windows, test))]
pub fn use_controls(controls: &gdk_core::controls::ControlsConfig) {
    let labels = controls.resolve().prompt_labels();
    *DERIVED_LABELS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = labels;
}

#[cfg(any(windows, test))]
fn derived_labels() -> Vec<(u32, String)> {
    DERIVED_LABELS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Installs the `[prompts]` section of `macbox.toml`: the movie, the clamp and
/// the icon labels the file names. The environment variables still win, one
/// value at a time ([`log_sources`] says which source each value took), so a
/// run that sets one keeps it.
#[cfg(any(windows, test))]
pub fn use_config(prompts: &gdk_core::config::PromptsConfig) {
    *CONFIG
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(prompts.clone());
}

/// The installed section, cloned: it is read a handful of times per run, and a
/// clone keeps the lock out of the drawing path.
#[cfg(any(windows, test))]
fn configured() -> Option<gdk_core::config::PromptsConfig> {
    CONFIG
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Forgets an installed section (tests).
#[cfg(test)]
fn clear_config() {
    *CONFIG
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// The one line that says where each `[prompts]` value came from: the
/// environment variable when it is set, else `macbox.toml`, else today's
/// default. Logged once, at the first decision.
#[cfg(any(windows, test))]
fn log_sources() {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if LOGGED.swap(true, Ordering::Relaxed) {
        return;
    }
    let config = configured();
    let set = |name: &str| std::env::var(name).ok();
    let labels = match set("MACBOX_PROMPTS_MOVIE_LABELS") {
        Some(_) => "MACBOX_PROMPTS_MOVIE_LABELS",
        None if config.as_ref().is_some_and(|config| !config.icons.is_empty()) => {
            "macbox.toml [prompts] icons"
        }
        None if !derived_labels().is_empty() => "macbox.toml [controls] (derived)",
        None => "no labels",
    };
    let movie = match set("MACBOX_PROMPTS_MOVIE") {
        Some(_) => "MACBOX_PROMPTS_MOVIE",
        None if config.as_ref().is_some_and(|config| config.movie.is_some()) => {
            "macbox.toml [prompts] movie"
        }
        None => "nothing substituted",
    };
    let clamp = match set("MACBOX_PROMPTS_CAP_CLAMP") {
        Some(_) => "MACBOX_PROMPTS_CAP_CLAMP",
        None if config.as_ref().is_some_and(|config| config.clamp) => "macbox.toml [prompts] clamp",
        None => "no clamp",
    };
    tracing::info!(
        labels,
        movie,
        clamp,
        "prompts: where each [prompts] value came from"
    );
}

/// The flags the UI runtime keeps in the low bits of a string pointer.
#[cfg(any(windows, test))]
const STRING_FLAG_MASK: usize = 3;
/// Where a string block's text starts, after a size and a count.
#[cfg(any(windows, test))]
const STRING_TEXT_OFFSET: usize = 12;
/// The most text read from one string, its NUL included.
#[cfg(any(windows, test))]
const MAX_TEXT_BYTES: usize = 512;

/// A UI runtime string: a pointer to a block of text, flags in its low bits.
#[cfg(any(windows, test))]
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct UiString(usize);

// The record the runtime passes when it asks for a movie's address: the kind
// of request (a `u32`) and the movie's name (a UI runtime string) at +8, so
// 16 bytes; the parent's path follows the name and is not read.
#[cfg(any(windows, test))]
const KIND_AT: usize = 0;
#[cfg(any(windows, test))]
const NAME_AT: usize = 8;
#[cfg(any(windows, test))]
const RECORD_BYTES: usize = NAME_AT + 8;

/// How many builder calls are logged when `MACBOX_PROMPTS_HOOK_LOG` says
/// nothing.
#[cfg(any(windows, test))]
const LOG_CAP_DEFAULT: u32 = 8;
/// The most it may ask for: a run that logs more than this is a run whose log
/// is not the point.
#[cfg(any(windows, test))]
const LOG_CAP_MAX: u32 = 512;

/// The number of requests `MACBOX_PROMPTS_HOOK_LOG` asks to log: 8 when it is
/// unset, empty or not a number, clamped to 0..=LOG_CAP_MAX, and 0 logs none.
/// Requests that [always_logged] names are logged whatever this says.
#[cfg(any(windows, test))]
fn log_cap(switch: Option<&str>) -> u32 {
    switch
        .map(str::trim)
        .filter(|asked| !asked.is_empty())
        .and_then(|asked| asked.parse::<i64>().ok())
        .map_or(LOG_CAP_DEFAULT, |asked| {
            asked.clamp(0, i64::from(LOG_CAP_MAX)) as u32
        })
}

/// Whether a request is one the hook always logs: the button-prompt sheets
/// (.gfx / .gfx2) and anything named `gamepad_icons`, which the cap does not
/// count against. The builder also answers blip textures, so a fixed cap
/// filled before the one request this hook is here to see.
#[cfg(any(windows, test))]
fn always_logged(name: Option<&str>) -> bool {
    let Some(name) = name else {
        return false;
    };
    let name = name.to_ascii_lowercase();
    name.ends_with(".gfx") || name.ends_with(".gfx2") || name.contains("gamepad_icons")
}

/// Whether this request is logged: any request that [always_logged] names, or
/// any other while the cap still has room. "counted" is how many requests the
/// cap has logged so far, so an icon sheet never uses one of its slots.
#[cfg(any(windows, test))]
fn count_it(counted: u32, asked: Option<&(u32, String)>, cap: u32) -> bool {
    always_logged(asked.map(|(_, name)| name.as_str())) || counted < cap
}

/// What a whole run asked for, logged once at teardown: how many requests
/// came, how many distinct names they carried, and whether the icon sheet was
/// ever asked for.
#[cfg(any(windows, test))]
#[derive(Debug, Default)]
struct Summary {
    /// Requests seen, logged or not.
    seen: u64,
    /// The distinct names those requests carried.
    names: std::collections::HashSet<String>,
    /// Whether any `gamepad_icons.*` was ever requested.
    gamepad_icons: bool,
}

#[cfg(any(windows, test))]
impl Summary {
    /// Counts one request, and its name when the request had a readable one.
    fn record(&mut self, asked: Option<&(u32, String)>) {
        self.seen = self.seen.saturating_add(1);
        let Some((_, name)) = asked else {
            return;
        };
        self.names.insert(name.clone());
        if name.to_ascii_lowercase().starts_with("gamepad_icons") {
            self.gamepad_icons = true;
        }
    }
}

/// What the opt-in switch and the profile decided, before any memory is read.
#[cfg(any(windows, test))]
#[derive(Debug, PartialEq)]
enum Gate<'a> {
    /// `MACBOX_PROMPTS_HOOK` is not set: the default, and nothing is touched.
    Off,
    /// The switch is on but the profile cannot say where the sites are.
    NoSites(&'static str),
    /// Both sites are named: verify them, then swap the slot.
    Ready {
        slot: &'a PointerSlot,
        lookup: &'a EntrySite,
    },
}

/// Whether a switch is on: `1`, `on`, `true` or `yes`, in any case and with
/// spaces around it. Every switch of this module reads its value this way, so
/// "on" means the same thing for all of them.
#[cfg(any(windows, test))]
fn switched_on(switch: Option<&str>) -> bool {
    switch
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .is_some_and(|value| matches!(value.as_str(), "1" | "on" | "true" | "yes"))
}

/// Reads the switch and the profile's `[prompts]` sites; `Off` unless the
/// switch is explicitly on, so a plain run behaves exactly as before.
#[cfg(any(windows, test))]
fn gate<'a>(switch: Option<&str>, prompts: Option<&'a PromptsConfig>) -> Gate<'a> {
    if !switched_on(switch) {
        return Gate::Off;
    }
    let Some(prompts) = prompts else {
        return Gate::NoSites("the profile has no [prompts] section");
    };
    match (prompts.movie_slot.as_ref(), prompts.class_lookup.as_ref()) {
        (Some(slot), Some(lookup)) => Gate::Ready { slot, lookup },
        (None, _) => Gate::NoSites("the profile's [prompts] section names no movie_slot"),
        (_, None) => Gate::NoSites("the profile's [prompts] section names no class_lookup"),
    }
}

/// The text of a UI runtime string block: the bytes from its text offset up to
/// the NUL, as UTF-8. `None` when empty, when no NUL ends it, or when the text
/// is not UTF-8.
#[cfg(any(windows, test))]
fn ui_text(block: &[u8]) -> Option<&str> {
    let text = block.get(STRING_TEXT_OFFSET..)?;
    let end = text.iter().position(|&byte| byte == 0)?;
    let text = std::str::from_utf8(&text[..end]).ok()?;
    (!text.is_empty()).then_some(text)
}

/// The kind and name in `bytes`, the request record the caller passed.
#[cfg(any(windows, test))]
fn request_at(bytes: &[u8]) -> Option<(u32, UiString)> {
    let kind = u32::from_le_bytes(bytes.get(KIND_AT..KIND_AT + 4)?.try_into().ok()?);
    let name = usize::from_le_bytes(bytes.get(NAME_AT..NAME_AT + 8)?.try_into().ok()?);
    Some((kind, UiString(name)))
}

/// The text of the UI runtime string `string`, read only from committed,
/// readable pages: the request record's layout is an inference, so a pointer
/// that does not look like one is never dereferenced.
#[cfg(windows)]
fn read_string(string: UiString) -> Option<String> {
    let block = string.0 & !STRING_FLAG_MASK;
    // A block is a user-space address, and its low bits hold the flags.
    if block < 0x1_0000 || block >> 47 != 0 {
        return None;
    }
    let bytes = gdk_loader::read_guarded(block, STRING_TEXT_OFFSET + MAX_TEXT_BYTES);
    ui_text(&bytes).map(str::to_owned)
}

#[cfg(windows)]
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
#[cfg(windows)]
static SLOT_RVA: AtomicUsize = AtomicUsize::new(0);
#[cfg(windows)]
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
#[cfg(windows)]
static CALLS: AtomicU32 = AtomicU32::new(0);
#[cfg(windows)]
static LOGGED: AtomicU32 = AtomicU32::new(0);
#[cfg(windows)]
static LOG_CAP: AtomicU32 = AtomicU32::new(LOG_CAP_DEFAULT);
#[cfg(windows)]
static SUMMARY: std::sync::OnceLock<std::sync::Mutex<Summary>> = std::sync::OnceLock::new();
#[cfg(windows)]
static DUMP_CONFIG: std::sync::OnceLock<Option<DumpConfig>> = std::sync::OnceLock::new();
#[cfg(windows)]
static DUMPED: std::sync::OnceLock<std::sync::Mutex<Dumped>> = std::sync::OnceLock::new();
#[cfg(windows)]
static DUMP_FULL: AtomicBool = AtomicBool::new(false);

/// Counts one request for the teardown line, whatever the cap decided.
#[cfg(windows)]
fn record(asked: Option<&(u32, String)>) {
    let cell = SUMMARY.get_or_init(|| std::sync::Mutex::new(Summary::default()));
    let mut summary = cell
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    summary.record(asked);
}

/// The one summary line "restore" logs: total requests, distinct names, and
/// whether the icon sheet was ever asked for.
#[cfg(windows)]
fn log_summary() {
    let cell = SUMMARY.get_or_init(|| std::sync::Mutex::new(Summary::default()));
    let summary = cell
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    tracing::info!(
        requests = summary.seen,
        names = summary.names.len(),
        gamepad_icons = summary.gamepad_icons,
        "prompts: what the movie-address builder was asked for, from install to teardown"
    );
}

/// Forgets an earlier run's counts, so one install's summary is one run's.
#[cfg(windows)]
fn reset_summary() {
    let cell = SUMMARY.get_or_init(|| std::sync::Mutex::new(Summary::default()));
    let mut summary = cell
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *summary = Summary::default();
}

/// The title's movie-address builder, as the UI runtime calls it: the record
/// of the request, the string to answer in, and the request itself. The
/// observed builder writes its answer through `out`; its return register is
/// forwarded unchanged for a caller that reads one.
#[cfg(windows)]
type Builder = unsafe extern "system" fn(usize, *mut c_void, *const c_void) -> usize;

/// Stands in for the title's builder: logs what the runtime asks for (the
/// first `MACBOX_PROMPTS_HOOK_LOG` requests, plus every request for an icon
/// sheet), then answers exactly as the title would.
#[cfg(windows)]
extern "system" fn movie_address(this: usize, out: *mut c_void, location: *const c_void) -> usize {
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    // One read of the request, whatever the cap says: its name decides both
    // whether this line is logged and what the summary counts.
    let asked = read_request(location);
    record(asked.as_ref());
    // The cap counts the requests it logs and nothing else: an icon sheet is
    // logged whatever it says, and uses none of the cap's slots, so a run of
    // blip textures cannot hide the one request this hook is here to see.
    let logged = if always_logged(asked.as_ref().map(|(_, name)| name.as_str())) {
        true
    } else {
        count_it(
            LOGGED.fetch_add(1, Ordering::Relaxed),
            asked.as_ref(),
            LOG_CAP.load(Ordering::Relaxed),
        )
    };
    if logged {
        log_request(call, this, out, asked.as_ref());
    }
    let at = ORIGINAL.load(Ordering::Acquire);
    if at == 0 {
        return 0;
    }
    // SAFETY: the stored address is the title's own builder, called with the
    // title's own arguments and its ABI.
    let answer = unsafe { std::mem::transmute::<usize, Builder>(at)(this, out, location) };
    if logged {
        log_answer(answer, out);
    }
    if let Some((kind, name)) = asked.as_ref() {
        // Opt-in and read-only: the movie the title just answered with, saved
        // where `MACBOX_PROMPTS_DUMP` points.
        dump_answer(this, answer, call, *kind, name, out);
        // Opt-in and read-only: what the substitution will do with this name,
        // and — for the sheet we serve — each of its icons. Read before the
        // substitution, so the answer it sees is the title's own.
        cover_request(out, call, *kind, name);
    }
    // Opt-in and one-way: our own bytes over the buffer the title just answered
    // with, when it is the icon sheet and the lengths agree. The dump reads the
    // answer before this, so it always sees the title's own movie.
    if asked.is_some() {
        substitute(out, asked.as_ref(), call);
    }
    answer
}

/// The request the caller passed, when its record and its name are both
/// readable: the kind, and the movie's name.
#[cfg(windows)]
fn read_request(location: *const c_void) -> Option<(u32, String)> {
    (!location.is_null())
        .then(|| gdk_loader::read_guarded(location as usize, RECORD_BYTES))
        .and_then(|bytes| request_at(&bytes))
        .and_then(|(kind, name)| read_string(name).map(|text| (kind, text)))
}

/// Logs one request: the kind, the movie's name when it can be read, and the
/// raw arguments so the ABI can be confirmed from a single run.
#[cfg(windows)]
fn log_request(call: u32, this: usize, out: *mut c_void, asked: Option<&(u32, String)>) {
    match asked {
        Some((kind, name)) => tracing::info!(
            call,
            kind = *kind,
            name = %name,
            this = format_args!("{this:#x}"),
            out = format_args!("{out:p}"),
            "prompts: the UI runtime asked for a movie"
        ),
        None => tracing::info!(
            call,
            this = format_args!("{this:#x}"),
            out = format_args!("{out:p}"),
            "prompts: the UI runtime asked for a movie (its request names no readable movie)"
        ),
    }
}

/// The word the title wrote through `out`: the UI runtime string it answered
/// with, or whatever else it left there.
#[cfg(windows)]
fn slot_word(out: *mut c_void) -> Option<u64> {
    (!out.is_null())
        .then(|| gdk_loader::read_guarded(out as usize, 8))
        .and_then(|bytes| gdk_loader::slot::word_at(&bytes, 0).ok())
}

/// The text of the answer the title wrote through `out`: the UI
/// runtime string naming the movie it answered with, when it is readable.
#[cfg(windows)]
fn answer_text(out: *mut c_void) -> Option<String> {
    slot_word(out).and_then(|word| read_string(UiString(word as usize)))
}

/// Logs the answer the title gave: the address text it assigned, unchanged.
#[cfg(windows)]
fn log_answer(answer: usize, out: *mut c_void) {
    let text = answer_text(out);
    tracing::info!(
        answer = format_args!("{answer:#x}"),
        text = text.as_deref().unwrap_or(""),
        "prompts: the title answered with an address text"
    );
}


// ---------------------------------------------------------------------------
// Dumping the answered movie (`MACBOX_PROMPTS_DUMP`)
// ---------------------------------------------------------------------------
//
// A live capture (Series 1.0.2.1, the button-prompt movie) showed the answer
// text naming bytes that are not a movie: `memory:$283413000,28148,0:str:
// 00046(...` held 1024 zero bytes and then vertex-looking floats. The text
// is the streaming store's own record of something, and reading it as the
// movie's address was an inference. So the dump no longer trusts it: it tries
// the readings of the answer in order, keeps the first whose bytes parse as a
// movie, writes only those, and records which reading won. The LarpCity
// reference reads the same `memory:$<address>,<length>` form but checks the
// header before it trusts it (`gfx::names_movie`); this is that rule, made
// explicit.

/// The directory `MACBOX_PROMPTS_DUMP` names. The dump is off unless the
/// switch is set to a non-empty path, so a plain run reads no movie and writes
/// no file.
#[cfg(any(windows, test))]
fn dump_dir(switch: Option<&str>) -> Option<std::path::PathBuf> {
    let asked = switch?.trim();
    (!asked.is_empty()).then(|| std::path::PathBuf::from(asked))
}

/// How many distinct movies `MACBOX_PROMPTS_DUMP_MAX` allows when it says
/// nothing readable: the icon sheet, and a few neighbours.
#[cfg(any(windows, test))]
const DUMP_MAX_DEFAULT: u32 = 4;
/// The most it may ask for: a run that wants more is a run whose dump is not
/// the point.
#[cfg(any(windows, test))]
const DUMP_MAX_LIMIT: u32 = 64;

/// The number of distinct movies `MACBOX_PROMPTS_DUMP_MAX` allows: 4 when it
/// is unset, empty or not a number, clamped to `0..=DUMP_MAX_LIMIT`, and 0
/// writes none.
#[cfg(any(windows, test))]
fn dump_max(switch: Option<&str>) -> u32 {
    switch
        .map(str::trim)
        .filter(|asked| !asked.is_empty())
        .and_then(|asked| asked.parse::<i64>().ok())
        .map_or(DUMP_MAX_DEFAULT, |asked| {
            asked.clamp(0, i64::from(DUMP_MAX_LIMIT)) as u32
        })
}

/// How far around each reading the dump scans for a movie signature, in bytes:
/// `MACBOX_PROMPTS_DUMP_SCAN` says how many MiB (16 when it says nothing
/// readable, at most 256), and 0 turns the scan off.
#[cfg(any(windows, test))]
fn dump_scan(switch: Option<&str>) -> usize {
    const DEFAULT_MIB: u64 = 16;
    let mib = switch
        .map(str::trim)
        .filter(|asked| !asked.is_empty())
        .and_then(|asked| asked.parse::<u64>().ok())
        .map_or(DEFAULT_MIB, |mib| mib.min(256));
    usize::try_from(mib).unwrap_or(0) * 1024 * 1024
}

/// The bytes read at a reading that names no usable length: a bounded window.
#[cfg(any(windows, test))]
const DUMP_WINDOW_BYTES: usize = 64 * 1024;
/// The most a dump ever writes for one movie.
#[cfg(any(windows, test))]
const DUMP_LIMIT_BYTES: usize = 1024 * 1024;
/// The most the scan reads from one reading, whatever the switch says.
#[cfg(any(windows, test))]
const DUMP_SCAN_LIMIT: usize = 256 * 1024 * 1024;
/// One step of the scan.
#[cfg(any(windows, test))]
const DUMP_SCAN_CHUNK: usize = 64 * 1024;
/// How far before a reading the scan starts, so a header just below an
/// object's address is still found.
#[cfg(any(windows, test))]
const DUMP_SCAN_BACK: usize = 64 * 1024;

/// The signatures a movie starts with: SWF's two forms and GFx's.
#[cfg(any(windows, test))]
const SIGNATURES: [[u8; 3]; 4] = [*b"FWS", *b"CWS", *b"GFX", *b"CFX"];

/// The signature `bytes` start with, when they start with one.
#[cfg(any(windows, test))]
fn signature(bytes: &[u8]) -> Option<[u8; 3]> {
    let head = bytes.first_chunk::<3>()?;
    SIGNATURES.iter().copied().find(|known| known == head)
}

/// The length a movie's own header gives.
#[cfg(any(windows, test))]
fn declared_length(bytes: &[u8]) -> Option<usize> {
    let length = u32::from_le_bytes(*bytes.get(4..8)?.first_chunk::<4>()?);
    usize::try_from(length).ok()
}

/// Where in `chunk` each movie signature starts, in order.
#[cfg(any(windows, test))]
fn signatures(chunk: &[u8]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut at = 0;
    while at + 3 <= chunk.len() {
        if signature(&chunk[at..]).is_some() {
            found.push(at);
            at += 3;
        } else {
            at += 1;
        }
    }
    found
}

/// How many bytes to read at a reading: its own length when it names a
/// plausible one, else the bounded window.
#[cfg(any(windows, test))]
fn want_bytes(length: Option<usize>) -> usize {
    length
        .filter(|&length| (gdk_formats::gfx::HEADER_BYTES..=DUMP_LIMIT_BYTES).contains(&length))
        .unwrap_or(DUMP_WINDOW_BYTES)
}

/// What an answer text says about the movie it names.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Answered {
    /// Where the text says the bytes start.
    address: usize,
    /// How long they are, when the text says.
    length: Option<usize>,
}

/// The movie an answer text names:
/// `memory:$<address, hex>,<length>,<number>:<tag>`, the form the UI
/// runtime's store writes (the LarpCity reference reads the same form, and
/// checks the header before it trusts it), or a bare hexadecimal address,
/// which names no length. `None` when the text names no movie.
#[cfg(any(windows, test))]
fn answered_movie(text: &str) -> Option<Answered> {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix("memory:$") {
        let fields = rest.split_once(':').map_or(rest, |(fields, _tag)| fields);
        let mut fields = fields.split(',');
        let address = usize::from_str_radix(fields.next()?.trim(), 16).ok()?;
        let length = fields
            .next()
            .and_then(|length| length.trim().parse::<usize>().ok());
        return (address != 0).then_some(Answered { address, length });
    }
    // A bare address, and one in user space: a number that is not an address
    // (an index, a name's hash) is never dereferenced.
    let hex = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    let address = usize::from_str_radix(hex, 16).ok()?;
    (address != 0 && (0x1_0000..1 << 47).contains(&address)).then_some(Answered {
        address,
        length: None,
    })
}

/// Whether a request's name is one the dump writes: a movie sheet, the same
/// names the hook always logs.
#[cfg(any(windows, test))]
fn dumpable(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".gfx") || name.ends_with(".gfx2")
}

/// `name` as a file name: its letters, digits, dots, dashes and underscores
/// kept and everything else replaced, so a name with a path in it stays inside
/// the dump's directory.
#[cfg(any(windows, test))]
fn file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if stem.is_empty() {
        "movie".to_owned()
    } else {
        stem
    }
}

/// `text` as the inside of a JSON string.
#[cfg(any(windows, test))]
fn json_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The first words of the store object the builder was asked on, as readings
/// that may name a movie buffer: a store that has just loaded a movie usually
/// holds it, and a field of the store points at it. These are only ever read
/// as addresses, not scanned around.
#[cfg(windows)]
const STORE_FIELDS: [&str; 8] = [
    "store+0x00",
    "store+0x08",
    "store+0x10",
    "store+0x18",
    "store+0x20",
    "store+0x28",
    "store+0x30",
    "store+0x38",
];

/// One place the answered movie might be, and which reading of the answer says
/// so.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Candidate {
    /// The reading, for the log and the sidecar: `out-slot` (the value the
    /// builder wrote through `out`), `return` (its return register),
    /// `return-text` or `answer-text` (a UI runtime text naming an
    /// address).
    label: &'static str,
    /// Where that reading says the bytes are.
    address: usize,
    /// How long it says they are, when it says.
    length: Option<usize>,
    /// Whether the reading is worth scanning around: a heap or store address
    /// is, a field of the store only as an address itself.
    scan: bool,
}

/// The candidate a UI runtime text names, when it names one.
#[cfg(any(windows, test))]
fn text_candidate(label: &'static str, text: Option<&str>) -> Option<Candidate> {
    let answered = answered_movie(text?)?;
    Some(Candidate {
        label,
        address: answered.address,
        length: answered.length,
        scan: true,
    })
}

/// Adds a candidate for `address`, unless it is nothing or already there: two
/// readings that name one address are one attempt.
#[cfg(any(windows, test))]
fn push_candidate(
    candidates: &mut Vec<Candidate>,
    label: &'static str,
    address: usize,
    length: Option<usize>,
    scan: bool,
) {
    if address != 0 && !candidates.iter().any(|had| had.address == address) {
        candidates.push(Candidate {
            label,
            address,
            length,
            scan,
        });
    }
}

/// A movie the dump found.
#[cfg(any(windows, test))]
#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    /// Where the movie's own bytes start.
    at: usize,
    /// How far that is from the address the reading named.
    offset: isize,
    /// The movie's bytes.
    bytes: Vec<u8>,
    /// The signature they start with.
    signature: [u8; 3],
    /// The classes their summary names.
    classes: Vec<String>,
    /// The length the movie's own header gives, when it is believable.
    declared: Option<u32>,
    /// How far the movie's own tag walk went.
    walked: usize,
    /// Whether the walk reached the movie's end tag.
    complete: bool,
    /// Whether its frame rectangle is consistent. A coincidental signature in
    /// other data almost never has one: the live capture's `FWS` gave
    /// `[96, 64, 128, -255]`, whose height runs backwards.
    rect_sane: bool,
}

#[cfg(any(windows, test))]
impl Found {
    /// How good a hit is: a whole movie that exports classes (3) beats a whole
    /// movie (2), which beats one that runs off the end of the bytes (1). A
    /// movie whose rectangle is not one is no hit at all (0).
    fn rank(&self) -> u8 {
        if !self.rect_sane {
            return 0;
        }
        match (self.complete, self.classes.is_empty()) {
            (true, false) => 3,
            (true, true) => 2,
            (false, _) => 1,
        }
    }
}

/// The movie at `at`, when its bytes parse as one: read with `read`, cut to
/// the length its own header gives, and summarised by the formats crate.
#[cfg(any(windows, test))]
fn movie(
    read: &impl Fn(usize, usize) -> Vec<u8>,
    at: usize,
    want: usize,
    offset: isize,
) -> Option<Found> {
    let bytes = read(at, want);
    let signature = signature(&bytes)?;
    // An uncompressed movie's own length is its header's; a compressed one's
    // header gives the length it inflates to, not the bytes to read.
    let bytes = match (declared_length(&bytes), matches!(&signature, b"CWS" | b"CFX")) {
        (Some(declared), false) => {
            let declared = declared.clamp(gdk_formats::gfx::HEADER_BYTES, DUMP_LIMIT_BYTES);
            if declared > bytes.len() {
                read(at, declared)
            } else {
                bytes[..declared].to_vec()
            }
        }
        _ => bytes,
    };
    let summary = gdk_formats::gfx::summary(&bytes).ok()?;
    let found = Found {
        at,
        offset,
        signature,
        classes: summary.classes,
        declared: summary.declared_length,
        walked: summary.walked,
        complete: summary.complete,
        rect_sane: summary.rect_sane,
        bytes,
    };
    (found.rank() > 0).then_some(found)
}

/// The best movie a reading names: the bytes at the address itself, then every
/// signature within `scan` bytes of it (and `DUMP_SCAN_BACK` before), keeping
/// the best-ranked hit and stopping early at a whole movie with classes.
#[cfg(any(windows, test))]
fn find_movie(
    read: impl Fn(usize, usize) -> Vec<u8>,
    address: usize,
    length: Option<usize>,
    scan: usize,
) -> Option<Found> {
    let mut best = movie(&read, address, want_bytes(length), 0);
    if best.as_ref().is_some_and(|found| found.rank() >= 3) {
        return best;
    }
    let scan = scan.min(DUMP_SCAN_LIMIT);
    if scan > 0 {
        let start = address.saturating_sub(DUMP_SCAN_BACK) & !0xfff;
        let end = address.saturating_add(scan);
        let mut at = start;
        'scan: while at < end {
            let chunk = read(at, DUMP_SCAN_CHUNK);
            for offset in signatures(&chunk) {
                let found_at = at + offset;
                if found_at == address {
                    continue;
                }
                let distance = isize::try_from(found_at).unwrap_or(isize::MAX)
                    - isize::try_from(address).unwrap_or(0);
                if let Some(found) = movie(&read, found_at, DUMP_WINDOW_BYTES, distance) {
                    if best.as_ref().is_none_or(|had| found.rank() > had.rank()) {
                        best = Some(found);
                    }
                    if best.as_ref().is_some_and(|had| had.rank() >= 3) {
                        break 'scan;
                    }
                }
            }
            at = at.saturating_add(DUMP_SCAN_CHUNK - 2);
        }
    }
    best
}

/// How one dump read the answer, for its sidecar.
#[cfg(any(windows, test))]
struct Record<'a> {
    /// The reading that won.
    interpretation: &'a str,
    /// The address that reading names.
    address: usize,
    /// Where the movie's own bytes start.
    movie: usize,
    /// How far the movie is from `address`.
    offset: isize,
    /// The signature the movie starts with.
    signature: [u8; 3],
    /// The length that had to be assumed, when the reading named none usable.
    guessed: Option<usize>,
    /// How many classes the movie exports.
    classes: usize,
    /// The length the movie's own header gives, when it is believable.
    declared: Option<u32>,
    /// How far the movie's own tag walk went.
    walked: usize,
    /// Whether the walk reached the movie's end tag.
    complete: bool,
    /// Whether the movie's frame rectangle is consistent.
    rect_sane: bool,
}

/// The sidecar of one dump: the request's identity, which reading of the
/// answer won and where the movie really was, what its own header and its tag
/// walk say, how many bytes were written, and the length that had to be
/// assumed (null when the reading gave a usable one).
#[cfg(any(windows, test))]
fn sidecar(name: &str, call: u32, kind: Option<u32>, record: &Record<'_>, written: usize) -> String {
    let kind = kind.map_or_else(|| "null".to_owned(), |kind| kind.to_string());
    let guessed = record
        .guessed
        .map_or_else(|| "null".to_owned(), |guessed| guessed.to_string());
    let declared = record
        .declared
        .map_or_else(|| "null".to_owned(), |declared| declared.to_string());
    format!(
        "{{\"name\":\"{}\",\"call\":{call},\"kind\":{kind},\"interpretation\":\"{}\",\
         \"address\":\"{:#x}\",\"movie_address\":\"{:#x}\",\"offset\":{},\
         \"signature\":\"{}\",\"classes\":{},\"declared_length\":{declared},\
         \"walked\":{},\"complete\":{},\"truncated\":{},\"rect_sane\":{},\
         \"bytes_written\":{written},\"guessed_length\":{guessed}}}\n",
        json_text(name),
        record.interpretation,
        record.address,
        record.movie,
        record.offset,
        String::from_utf8_lossy(&record.signature),
        record.classes,
        record.walked,
        record.complete,
        !record.complete,
        record.rect_sane
    )
}

/// What one dump wrote, and how it read the answer.
#[cfg(any(windows, test))]
#[derive(Clone, Debug, PartialEq, Eq)]
struct DumpResult {
    /// The file the movie's bytes went to.
    file: std::path::PathBuf,
    /// How many bytes were written.
    bytes: usize,
    /// The reading that won.
    interpretation: &'static str,
    /// Where the movie's own bytes are.
    movie: usize,
    /// How far the movie is from the address the reading named.
    offset: isize,
    /// The signature the movie starts with.
    signature: [u8; 3],
    /// How many classes the movie exports.
    classes: usize,
    /// The length that had to be assumed, when the reading named none usable.
    guessed: Option<usize>,
    /// The length the movie's own header gives, when it is believable.
    declared: Option<u32>,
    /// How far the movie's own tag walk went.
    walked: usize,
    /// Whether the walk reached the movie's end tag.
    complete: bool,
    /// Whether the movie's frame rectangle is consistent.
    rect_sane: bool,
}

/// Writes the movie `candidate`'s reading found to `dir`, with its sidecar.
#[cfg(any(windows, test))]
fn write_movie(
    dir: &std::path::Path,
    name: &str,
    call: u32,
    kind: Option<u32>,
    candidate: &Candidate,
    found: &Found,
) -> std::io::Result<DumpResult> {
    let guessed = candidate
        .length
        .is_none_or(|length| !(gdk_formats::gfx::HEADER_BYTES..=DUMP_SCAN_LIMIT).contains(&length))
        .then_some(DUMP_WINDOW_BYTES);
    let record = Record {
        interpretation: candidate.label,
        address: candidate.address,
        movie: found.at,
        offset: found.offset,
        signature: found.signature,
        guessed,
        classes: found.classes.len(),
        declared: found.declared,
        walked: found.walked,
        complete: found.complete,
        rect_sane: found.rect_sane,
    };
    std::fs::create_dir_all(dir)?;
    let stem = file_stem(name);
    let file = dir.join(format!("{stem}-{call}.bin"));
    let sidecar_path = dir.join(format!("{stem}-{call}.json"));
    std::fs::write(&file, &found.bytes)?;
    std::fs::write(&sidecar_path, sidecar(name, call, kind, &record, found.bytes.len()))?;
    Ok(DumpResult {
        file,
        bytes: found.bytes.len(),
        interpretation: candidate.label,
        movie: found.at,
        offset: found.offset,
        signature: found.signature,
        classes: found.classes.len(),
        guessed,
        declared: found.declared,
        walked: found.walked,
        complete: found.complete,
        rect_sane: found.rect_sane,
    })
}

/// What one run's dump has written so far.
#[cfg(any(windows, test))]
#[derive(Debug, Default)]
struct Dumped {
    /// The names written, in the order they were.
    names: Vec<String>,
}

/// Whether a request may be dumped.
#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
enum Claim {
    /// A name the run has not written yet, with room left for it.
    Go,
    /// A name it has already written.
    Already,
    /// A name it has no room left for.
    Full,
}

/// The claim one request makes on the dump: a name is written once, and only
/// the first `max` distinct names are.
#[cfg(any(windows, test))]
fn claim(dumped: &Dumped, name: &str, max: u32) -> Claim {
    if dumped.names.iter().any(|kept| kept == name) {
        Claim::Already
    } else if dumped.names.len() >= max as usize {
        Claim::Full
    } else {
        Claim::Go
    }
}

/// Where the dump writes, how many movies it writes, and how far around each
/// reading it scans: read once, when the hook is installed.
#[cfg(windows)]
#[derive(Debug)]
struct DumpConfig {
    /// The directory the movies and their sidecars go in.
    dir: std::path::PathBuf,
    /// How many distinct names the run writes.
    max: u32,
    /// How far around each reading the scan looks, in bytes.
    scan: usize,
}

/// The dump's settings from the environment: `None` unless
/// `MACBOX_PROMPTS_DUMP` names a directory.
#[cfg(windows)]
fn dump_config() -> Option<DumpConfig> {
    let dir = dump_dir(std::env::var("MACBOX_PROMPTS_DUMP").ok().as_deref())?;
    let max = dump_max(std::env::var("MACBOX_PROMPTS_DUMP_MAX").ok().as_deref());
    let scan = dump_scan(std::env::var("MACBOX_PROMPTS_DUMP_SCAN").ok().as_deref());
    Some(DumpConfig { dir, max, scan })
}

/// Forgets an earlier run's dumps, so one install's dump is one run's.
#[cfg(windows)]
fn reset_dump() {
    let cell = DUMPED.get_or_init(|| std::sync::Mutex::new(Dumped::default()));
    let mut dumped = cell
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    dumped.names.clear();
    DUMP_FULL.store(false, Ordering::Relaxed);
}

/// The line "restore" logs when the dump wrote anything: how many movies, and
/// which.
#[cfg(windows)]
fn log_dump() {
    let Some(cell) = DUMPED.get() else {
        return;
    };
    let dumped = cell
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if dumped.names.is_empty() {
        return;
    }
    tracing::info!(
        movies = dumped.names.len(),
        names = ?dumped.names,
        "prompts: the dump wrote these movies"
    );
}

/// Dumps one answered request: the movie the title answered with, when
/// `MACBOX_PROMPTS_DUMP` named a directory, the request is a movie sheet, and
/// the run still has room for another distinct name.
///
/// The readings of the answer are tried in order (the value the builder wrote
/// through `out`, its return register, then the UI runtime texts at either),
/// and each one is searched for a movie. Only bytes that parse as a movie are
/// written, and the sidecar says which reading won and how far the movie was
/// from the address it named. Every read of the title's memory is guarded, and
/// nothing the title answered changes.
#[cfg(windows)]
fn dump_answer(this: usize, answer: usize, call: u32, kind: u32, name: &str, out: *mut c_void) {
    let Some(config) = DUMP_CONFIG.get().and_then(Option::as_ref) else {
        return;
    };
    if !dumpable(name) {
        return;
    }
    let cell = DUMPED.get_or_init(|| std::sync::Mutex::new(Dumped::default()));
    let mut dumped = cell
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match claim(&dumped, name, config.max) {
        Claim::Already => return,
        Claim::Full => {
            if !DUMP_FULL.swap(true, Ordering::Relaxed) {
                tracing::info!(
                    max = config.max,
                    name,
                    "prompts: the dump is full; no later name is written"
                );
            }
            return;
        }
        Claim::Go => {}
    }
    // The readings, in the order a live capture says to try them: what the
    // builder wrote through out, what it returned, then the texts either of
    // them points at (the store's memory:$form).
    let out_word = slot_word(out);
    let return_text = (answer != 0).then(|| read_string(UiString(answer))).flatten();
    let out_text = answer_text(out);
    let mut candidates = Vec::new();
    if let Some(word) = out_word {
        push_candidate(&mut candidates, "out-slot", word as usize, None, true);
    }
    push_candidate(&mut candidates, "return", answer, None, true);
    for (label, text) in [
        ("return-text", return_text.as_deref()),
        ("answer-text", out_text.as_deref()),
    ] {
        if let Some(candidate) = text_candidate(label, text) {
            push_candidate(
                &mut candidates,
                candidate.label,
                candidate.address,
                candidate.length,
                true,
            );
        }
    }
    // The store itself: its fields may name the buffer the movie is in, so
    // each is tried as an address (and only as one: scanning around every
    // field would spend the run's time on heap bookkeeping).
    for (field, label) in STORE_FIELDS.iter().enumerate() {
        let Some(at) = this.checked_add(field * 8) else {
            break;
        };
        let Some(word) = slot_word(at as *mut c_void) else {
            break;
        };
        let Ok(word) = usize::try_from(word) else {
            continue;
        };
        if (0x1_0000..1 << 47).contains(&word) {
            push_candidate(&mut candidates, label, word, None, false);
        }
    }
    if candidates.is_empty() {
        tracing::warn!(
            call,
            name,
            "prompts: the answer names no address to read, so there is nothing to dump"
        );
        return;
    }
    // The best reading wins: a whole movie that exports classes first, then a
    // whole movie, then one that runs off the end of the bytes. A reading
    // whose bytes hold no movie with a consistent header is no reading at all,
    // which is what keeps a coincidental signature in other data from being
    // written out as a movie.
    let mut best: Option<(Candidate, Found)> = None;
    for candidate in &candidates {
        match find_movie(
            gdk_loader::read_guarded,
            candidate.address,
            candidate.length,
            if candidate.scan { config.scan } else { 0 },
        ) {
            None => tracing::info!(
                call,
                name,
                interpretation = candidate.label,
                address = format_args!("{:#x}", candidate.address),
                "prompts: the dump found no movie at this reading of the answer"
            ),
            Some(found) => {
                tracing::info!(
                    call,
                    name,
                    interpretation = candidate.label,
                    address = format_args!("{:#x}", candidate.address),
                    movie = format_args!("{:#x}", found.at),
                    offset = found.offset,
                    rank = found.rank(),
                    complete = found.complete,
                    classes = found.classes.len(),
                    "prompts: this reading of the answer holds a movie"
                );
                if best.as_ref().is_none_or(|(_, had)| found.rank() > had.rank()) {
                    best = Some((*candidate, found));
                }
                if best.as_ref().is_some_and(|(_, had)| had.rank() >= 3) {
                    break;
                }
            }
        }
    }
    match best {
        Some((candidate, found)) => {
            let written = write_movie(&config.dir, name, call, Some(kind), &candidate, &found);
            report(&mut dumped, call, name, kind, &candidate, written);
        }
        None => tracing::warn!(
            call,
            name,
            readings = candidates.len(),
            "prompts: no reading of the answer holds a movie, so nothing was written"
        ),
    }
}

/// Logs one dump, or why it wrote nothing, and counts the name it wrote.
#[cfg(windows)]
fn report(
    dumped: &mut Dumped,
    call: u32,
    name: &str,
    kind: u32,
    candidate: &Candidate,
    written: std::io::Result<DumpResult>,
) {
    match written {
        Ok(written) => {
            dumped.names.push(name.to_owned());
            tracing::info!(
                call,
                name,
                kind,
                interpretation = candidate.label,
                address = format_args!("{:#x}", candidate.address),
                movie = format_args!("{:#x}", written.movie),
                offset = written.offset,
                signature = %String::from_utf8_lossy(&written.signature),
                classes = written.classes,
                complete = written.complete,
                truncated = !written.complete,
                rect_sane = written.rect_sane,
                declared = written.declared.unwrap_or_default(),
                walked = written.walked,
                bytes = written.bytes,
                guessed = written.guessed.unwrap_or_default(),
                file = %written.file.display(),
                "prompts: wrote the movie the UI runtime asked for"
            );
        }
        Err(error) => tracing::warn!(call, name, %error, "prompts: the movie could not be written"),
    }
}

// ---------------------------------------------------------------------------
// Substituting the movie in place (`MACBOX_PROMPTS_MOVIE`)
// ---------------------------------------------------------------------------
//
// The movie the UI runtime asks the builder for is the title's own, and the
// answer text names where it is: `memory:$<16 hex digits>,<len>,<n>:<tag>`. The
// store never reads those bytes itself at kind 3 — it asks by name and is given
// an address, and the caller reads what the address names — so the answer is
// what has to change, not the memory it used to name:
//
// 1. our movie's bytes are kept in one leaked allocation, so its address stays
//    valid, and stays the same, for the life of the process ([MovieConfig]);
// 2. the answer text is read at `*out + STRING_TEXT_OFFSET` and parsed: the
//    scheme, an address field of exactly the 16 hex digits `{:016X}` writes,
//    and a length field equal to our movie's;
// 3. the 16 digits are overwritten with our buffer's address, in place: same
//    count, so nothing is reallocated and the length field and the tag after it
//    are byte-identical.
//
// That is the rewrite the reference implementation makes with a stolen
// UI-string assign; writing the field where it already sits needs no allocation
// and borrows nothing of the title's. Kind 0 — the store handing the movie over
// — is answered the same way, since its text names an address too. When the
// text is not a location string of our length, nothing gives way: the bytes the
// address names are tried instead and copied over, but only when they really
// hold a movie of exactly our length (`names_movie`), so a stale or reused
// buffer is left alone.
//
// Provenance: the store's answer text, the kind 0 / kind 3 split and the
// header test come from the LarpCity "larp" project (LarpCity, CNF, Darner;
// GPL-3.0-or-later), re-implemented with this crate's idioms; no code was
// copied.

/// The name every request for the icon sheet carries, and the only movie this
/// build substitutes for.
#[cfg(any(windows, test))]
const ICON_MOVIE_NAME: &str = "input_icons";

/// The file `MACBOX_PROMPTS_MOVIE` names, else the one `[prompts] movie` names.
/// Off unless one of them is a non-empty path, so a plain run substitutes
/// nothing.
#[cfg(any(windows, test))]
fn movie_file(switch: Option<&str>) -> Option<std::path::PathBuf> {
    log_sources();
    movie_from(switch, configured().as_ref())
}

/// [`movie_file`] with the section given: the environment variable first, then
/// the file. A variable that is set is the source even when it is empty, so
/// `MACBOX_PROMPTS_MOVIE=` means "substitute nothing", not "use the file".
#[cfg(any(windows, test))]
fn movie_from(
    switch: Option<&str>,
    config: Option<&gdk_core::config::PromptsConfig>,
) -> Option<std::path::PathBuf> {
    if let Some(asked) = switch {
        let asked = asked.trim();
        return (!asked.is_empty()).then(|| std::path::PathBuf::from(asked));
    }
    config.and_then(|config| config.movie.clone())
}

/// Why a file cannot stand in for the title's movie.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refused {
    /// The file is empty: there is nothing to copy, and no movie.
    Empty,
    /// Its bytes do not start with a movie signature.
    NotMovie,
    /// Its header gives another length than the file has. A copy of this many
    /// bytes would not be the movie its own header describes, and the buffer it
    /// would go over was sized by the title from that same field.
    Length {
        /// The length the header gives, when it gives one a movie could have.
        declared: Option<usize>,
        /// How many bytes the file has.
        bytes: usize,
    },
}

#[cfg(any(windows, test))]
impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "the file is empty, so it holds no movie"),
            Self::NotMovie => write!(f, "the file does not start with a movie signature"),
            Self::Length {
                declared: Some(declared),
                bytes,
            } => write!(f, "its header gives {declared} bytes and the file has {bytes}"),
            Self::Length {
                declared: None,
                bytes,
            } => write!(
                f,
                "its header gives no length a movie could have, and the file has {bytes} bytes"
            ),
        }
    }
}

/// The movie `bytes` are, when they can be substituted in place: a signature
/// this module reads, and a header length equal to the file's — the same test
/// the copy itself makes before it writes.
#[cfg(any(windows, test))]
fn checked_movie(bytes: Vec<u8>) -> Result<Vec<u8>, Refused> {
    if bytes.is_empty() {
        return Err(Refused::Empty);
    }
    if signature(&bytes).is_none() {
        return Err(Refused::NotMovie);
    }
    if !gdk_formats::gfx::names_movie(&bytes, bytes.len()) {
        return Err(Refused::Length {
            declared: declared_length(&bytes),
            bytes: bytes.len(),
        });
    }
    Ok(bytes)
}

/// Whether a request asks for the movie this build substitutes: the icon sheet,
/// which every name of it spells `input_icons`.
#[cfg(any(windows, test))]
fn icon_request(name: &str) -> bool {
    name.to_ascii_lowercase().contains(ICON_MOVIE_NAME)
}

/// A copy one answer asks for.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Plan {
    /// The address the answer names: where the movie's bytes go.
    address: usize,
    /// How many of them: the movie's own length, which the answer names too.
    bytes: usize,
}

/// What one request and its answer ask for: the buffer to copy the movie over,
/// when the request is the icon sheet and the answer names a buffer of exactly
/// the movie's length. `None` for every other request, for an answer that
/// names no address or no length, and for a length that is not the movie's — a
/// buffer the title sized differently holds something else, and is not ours to
/// overwrite.
#[cfg(any(windows, test))]
fn plan(name: Option<&str>, answer: Option<&str>, movie: &[u8]) -> Option<Plan> {
    if !icon_request(name?) {
        return None;
    }
    let answered = answered_movie(answer?)?;
    let length = answered.length?;
    (length > 0 && length == movie.len()).then_some(Plan {
        address: answered.address,
        bytes: length,
    })
}

/// Copies `movie` over the first `movie.len()` bytes of `into`: the bytes at
/// the address the answer named. `None`, with nothing written at all, when
/// `into` is shorter than the movie.
#[cfg(any(windows, test))]
fn overwrite(into: &mut [u8], movie: &[u8]) -> Option<usize> {
    let span = into.get_mut(..movie.len())?;
    span.copy_from_slice(movie);
    Some(movie.len())
}

/// The prefix every answer text the store writes starts with: the scheme that
/// says the movie is at an address in memory.
#[cfg(any(windows, test))]
const LOCATION_PREFIX: &[u8] = b"memory:$";

/// How many hex digits the address field has. The store writes the address as
/// `{:016X}`, so a rewrite of exactly this many digits keeps every byte count
/// the same and moves nothing after it.
#[cfg(any(windows, test))]
const ADDRESS_DIGITS: usize = 16;

/// Where the address field of a location string is: the 16 hex digits after
/// `memory:$`, which a `,` ends.
///
/// `None` when the text is not a location string at all (`disk:/`, a bare
/// address, a movie's name), when what follows the scheme is not 16 hex digits
/// — a field of another width cannot be rewritten in place without changing the
/// number it holds — or when the digits do not end at their separator.
#[cfg(any(windows, test))]
fn address_field(text: &[u8]) -> Option<std::ops::Range<usize>> {
    let after = text.strip_prefix(LOCATION_PREFIX)?;
    let digits = after.get(..ADDRESS_DIGITS)?;
    if !digits.iter().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    if after.get(ADDRESS_DIGITS) != Some(&b',') {
        return None;
    }
    let at = LOCATION_PREFIX.len();
    Some(at..at + ADDRESS_DIGITS)
}

/// The length a location string names in its second field: how many bytes the
/// movie it points at has. `None` when there is no such field, or it is not a
/// number.
#[cfg(any(windows, test))]
fn location_length(text: &[u8]) -> Option<usize> {
    let after = text.get(address_field(text)?.end..)?.strip_prefix(b",")?;
    let end = after.iter().position(|&byte| byte == b',')?;
    std::str::from_utf8(&after[..end]).ok()?.trim().parse().ok()
}

/// An address rewritten in a location string: what the text named, what it
/// names now, and where in the text the digits are.
#[cfg(any(windows, test))]
#[derive(Clone, Debug, PartialEq, Eq)]
struct Rewrite {
    /// The digits that were replaced, as a range of the text.
    field: std::ops::Range<usize>,
    /// The address the text named before.
    from: usize,
    /// The address it names now.
    to: usize,
    /// The length the text names, which had to be ours.
    len: usize,
}

/// Rewrites the address field of the location string `text` to `address`, when
/// the text is one and names a movie of exactly `len` bytes.
///
/// Only the 16 digits change: the scheme, the length field and the tag after it
/// are the bytes they were, so nothing is reallocated, nothing the store put
/// there is lost, and the answer still says what it said about everything but
/// the address. `None` — with `text` untouched — for another length, for a text
/// that is not a location string, and for a field this cannot find.
#[cfg(any(windows, test))]
fn rewrite_address(text: &mut [u8], address: usize, len: usize) -> Option<Rewrite> {
    let field = address_field(text)?;
    if location_length(text)? != len {
        return None;
    }
    let from = usize::from_str_radix(std::str::from_utf8(&text[field.clone()]).ok()?, 16).ok()?;
    let digits = format!("{address:016X}");
    let span = text.get_mut(field.clone())?;
    if digits.len() != span.len() {
        return None;
    }
    span.copy_from_slice(digits.as_bytes());
    Some(Rewrite {
        field,
        from,
        to: address,
        len,
    })
}


#[cfg(any(windows, test))]
fn length_field(text: &[u8]) -> Option<std::ops::Range<usize>> {
    let start = address_field(text)?.end + 1;
    let rest = text.get(start..)?;
    let end = rest.iter().position(|&byte| byte == b',')?;
    if end == 0 || !rest[..end].iter().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(start..start + end)
}

#[cfg(any(windows, test))]
fn rewrite_location(
    text: &mut [u8],
    address: usize,
    len: usize,
) -> Option<(std::ops::Range<usize>, std::ops::Range<usize>, usize, usize)> {
    let address_span = address_field(text)?;
    let length_span = length_field(text)?;
    let from = usize::from_str_radix(std::str::from_utf8(&text[address_span.clone()]).ok()?, 16).ok()?;
    let length_from: usize = std::str::from_utf8(&text[length_span.clone()]).ok()?.parse().ok()?;
    if length_from != len {
        let digits = format!("{len}");
        if digits.len() != length_span.len() {
            return None;
        }
        text[length_span.clone()].copy_from_slice(digits.as_bytes());
    }
    let digits = format!("{address:016X}");
    if digits.len() != address_span.len() {
        return None;
    }
    text[address_span.clone()].copy_from_slice(digits.as_bytes());
    Some((address_span, length_span, from, length_from))
}

/// The movie this run serves, and what was done to it before it was served.
#[cfg(any(windows, test))]
struct MovieConfig {
    /// The bytes the answer is pointed at. Leaked on purpose: the address in
    /// the answer is this allocation's, so it has to stay valid — and stay
    /// exactly where it is — for the life of the process.
    bytes: &'static [u8],
    /// The file they came from, for the log.
    file: std::path::PathBuf,
    /// How many fill colours the recolour rewrote; 0 when it did not run.
    recolored: usize,
    /// How many icons the key labels replaced; 0 when they were not drawn.
    labelled: usize,
}

#[cfg(any(windows, test))]
impl MovieConfig {
    /// A movie served out of its own leaked allocation.
    fn new(bytes: Vec<u8>, file: std::path::PathBuf, recolored: usize, labelled: usize) -> Self {
        Self {
            bytes: Box::leak(bytes.into_boxed_slice()),
            file,
            recolored,
            labelled,
        }
    }

    /// The address the answer is rewritten to: our bytes', which never move and
    /// which the title then reads as the movie.
    fn address(&self) -> usize {
        self.bytes.as_ptr() as usize
    }
}

#[cfg(windows)]
static MOVIE: std::sync::OnceLock<Option<MovieConfig>> = std::sync::OnceLock::new();
#[cfg(windows)]
static SUBSTITUTED: AtomicU32 = AtomicU32::new(0);
/// Whether the "the address does not hold a movie" line has been logged: one
/// line per run is the point, and a live run asks many times.
#[cfg(windows)]
static UNVERIFIED: AtomicBool = AtomicBool::new(false);
/// Whether the "only part of it could be written" line has been logged.
#[cfg(windows)]
static SHORT_WRITE: AtomicBool = AtomicBool::new(false);
/// Whether the "the answer is not a location string" line has been logged.
#[cfg(windows)]
static TEXT_REFUSED: AtomicBool = AtomicBool::new(false);

/// The most icons one environment variable labels: a sheet's worth and no more.
#[cfg(any(windows, test))]
const MAX_LABELLED_ICONS: usize = 64;

/// The most characters a label is drawn with: the writer's own limit, so a text
/// that is too long is cut rather than drawn at a size the icon cannot hold.
#[cfg(any(windows, test))]
const MAX_LABEL_CHARS: usize = gdk_formats::gfx_write::MAX_LABEL_CHARS;

/// The labels `MACBOX_PROMPTS_MOVIE_LABELS` names, else `[[prompts.icons]]`:
/// `<icon>:<text>` pairs separated by commas, e.g. `30:Enter,31:Esc,32:Space,33:F`.
///
/// The variable is the source whenever it is set, so `MACBOX_PROMPTS_MOVIE_LABELS=`
/// draws nothing rather than falling back to the file.
#[cfg(any(windows, test))]
fn label_spec(switch: Option<&str>) -> Vec<(u32, String)> {
    log_sources();
    labels_from(switch, configured().as_ref())
}

/// [`label_spec`] with the section given: the environment variable first, then
/// the file's icons.
#[cfg(any(windows, test))]
fn labels_from(
    switch: Option<&str>,
    config: Option<&gdk_core::config::PromptsConfig>,
) -> Vec<(u32, String)> {
    match switch {
        Some(switch) => parse_labels(switch),
        None => {
            let explicit = config.map(file_labels).unwrap_or_default();
            if explicit.is_empty() {
                derived_labels()
            } else {
                explicit
            }
        }
    }
}

/// The labels `[[prompts.icons]]` names, capped the way the variable's are: at
/// most [`MAX_LABELLED_ICONS`] icons and [`MAX_LABEL_CHARS`] characters each, a
/// repeated icon keeping its last label where it first stood.
#[cfg(any(windows, test))]
fn file_labels(config: &gdk_core::config::PromptsConfig) -> Vec<(u32, String)> {
    let mut labels: Vec<(u32, String)> = Vec::new();
    for icon in &config.icons {
        let text: String = icon.text.trim().chars().take(MAX_LABEL_CHARS).collect();
        if text.is_empty() {
            continue;
        }
        if let Some((_, label)) = labels.iter_mut().find(|(known, _)| *known == icon.icon) {
            *label = text;
        } else if labels.len() < MAX_LABELLED_ICONS {
            labels.push((icon.icon, text));
        }
    }
    labels
}

/// One variable's labels: `<icon>:<text>` pairs separated by commas, e.g.
/// `30:Enter,31:Esc,32:Space,33:F`.
///
/// Everything is trimmed; an entry with no `:`, an icon that is not a number or
/// that is too large, and an empty text say nothing and are dropped, and a repeated
/// icon keeps its last label where it first stood. At most [`MAX_LABELLED_ICONS`]
/// icons and [`MAX_LABEL_CHARS`] characters are taken, so one variable cannot ask
/// for unbounded work.
#[cfg(any(windows, test))]
fn parse_labels(switch: &str) -> Vec<(u32, String)> {
    let mut labels: Vec<(u32, String)> = Vec::new();
    for entry in switch.split(',') {
        let Some((icon, text)) = entry.split_once(':') else {
            continue;
        };
        let Ok(icon) = icon.trim().parse::<u32>() else {
            continue;
        };
        let text: String = text.trim().chars().take(MAX_LABEL_CHARS).collect();
        if text.is_empty() {
            continue;
        }
        if let Some((_, label)) = labels.iter_mut().find(|(known, _)| *known == icon) {
            *label = text;
        } else if labels.len() < MAX_LABELLED_ICONS {
            labels.push((icon, text));
        }
    }
    labels
}

/// Whether a key cap wider than its icon is squeezed back into it: the
/// `MACBOX_PROMPTS_CAP_CLAMP` variable when it is set, else `[prompts] clamp`,
/// else off.
#[cfg(any(windows, test))]
fn clamp_from(switch: Option<&str>, config: Option<&gdk_core::config::PromptsConfig>) -> bool {
    match switch {
        Some(value) => switched_on(Some(value)),
        None => config.is_some_and(|config| config.clamp),
    }
}

/// Whether the "the host's fonts have no glyph for one of these" line has been
/// logged.
#[cfg(any(windows, test))]
static MISSING_GLYPH: AtomicBool = AtomicBool::new(false);

/// The multiplier `MACBOX_PROMPTS_MOVIE_LABEL_SCALE` gives the fitted em scale:
/// one when it is unset, not a number, or not positive.
#[cfg(any(windows, test))]
fn label_em_scale(switch: Option<&str>) -> f64 {
    switch
        .and_then(|switch| switch.trim().parse::<f64>().ok())
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .unwrap_or(1.0)
}

/// Whether MACBOX_PROMPTS_LABEL_DEBUG asks for the numbers behind each label: the
/// fitted em scale, the contours and points it draws, and the boxes it was fitted
/// into and drew.
#[cfg(any(windows, test))]
fn label_debug(switch: Option<&str>) -> bool {
    switched_on(switch)
}

/// The switch's value, read once: the debug line and the drawing agree on it.
#[cfg(any(windows, test))]
fn label_debug_on() -> bool {
    label_debug(std::env::var("MACBOX_PROMPTS_LABEL_DEBUG").ok().as_deref())
}

/// The movie with the labels `MACBOX_PROMPTS_MOVIE_LABELS` names drawn over its
/// icons, and how many icons were replaced. `None` — after one warning — when the
/// switch names no usable label, when the movie exports none of the icons it names,
/// or when the movie is not one the writer can take apart.
///
/// The outlines are the host's own, read through GDI, and
/// `MACBOX_PROMPTS_MOVIE_LABEL_SCALE` multiplies the fitted em scale.
#[cfg(any(windows, test))]
#[cfg_attr(
    not(windows),
    expect(dead_code, reason = "the tests draw with outlines of their own")
)]
fn label_icons(bytes: &[u8], switch: Option<&str>) -> Option<(Vec<u8>, usize)> {
    let fonts = gdk_formats::font_gdi::Fonts::open();

    if label_debug_on() {
        tracing::info!(
            faces = ?fonts.face_names(),
            "prompts: the faces the key labels are drawn with"
        );
    }
    let em_scale = label_em_scale(
        std::env::var("MACBOX_PROMPTS_MOVIE_LABEL_SCALE")
            .ok()
            .as_deref(),
    );
    label_icons_with(bytes, switch, &fonts, em_scale)
}

/// The same, with the outlines and the em scale's multiplier given: the tests pass
/// their own outlines, so that a host without fonts draws the same.
///
/// The plan is read first so that every replacement it makes is logged, and the
/// movie is written once, from the same code path.
#[cfg(any(windows, test))]
fn label_icons_with(
    bytes: &[u8],
    switch: Option<&str>,
    fonts: &dyn gdk_formats::font_gdi::GlyphProvider,
    em_scale: f64,
) -> Option<(Vec<u8>, usize)> {
    let labels = label_spec(switch);
    if labels.is_empty() {
        return None;
    }
    let asked: Vec<(u32, &str)> = labels
        .iter()
        .map(|(icon, text)| (*icon, text.as_str()))
        .collect();
    // `MACBOX_PROMPTS_CAP_CLAMP`, else `[prompts] clamp`, squeezes a cap too
    // wide for its icon back into it; off by default, so every key keeps the
    // one size a single key is drawn at.
    let clamp = clamp_from(
        std::env::var("MACBOX_PROMPTS_CAP_CLAMP").ok().as_deref(),
        configured().as_ref(),
    );
    let style = gdk_formats::gfx_write::LabelStyle::with_em_scale(fonts, em_scale).with_clamp(clamp);
    let plan = match gdk_formats::gfx_write::label_plan(bytes, &asked, &style) {
        Ok(plan) => plan,
        Err(error) => {
            tracing::warn!(
                %error,
                "prompts: the movie could not be read, so no icon could be labelled"
            );
            return None;
        }
    };
    if label_debug_on() {
        for done in &plan.replacements {
            tracing::info!(
                icon = done.icon,
                text = %done.text,
                box_ = ?done.bounds,
                drawn = ?done.drawn,
                cap = done.cap,
                label = done.label,
                scale = done.scale,
                contours = done.contours,
                points = done.points,
                "prompts: the label fitted into an icon"
            );
        }
        for &(icon, reason) in &plan.skipped {
            tracing::info!(icon, reason, "prompts: an icon left as it was");
        }
        tracing::info!(
            characters = ?plan.blanked,
            "prompts: blanked the background under the glyph of each labelled icon"
        );
    }
    // Opt-in and read-only: one line per icon of this sheet, so a prompt that
    // is still console art can be traced to its id and the writer's reason.
    #[cfg(windows)]
    if COVERAGE_ON.load(Ordering::Relaxed) {
        cover_icons(bytes, &asked, &plan);
    }
    if !plan.missing.is_empty() {
        let characters: String = plan
            .missing
            .iter()
            .map(|&(_, character)| character)
            .collect();
        if !MISSING_GLYPH.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                characters = %characters,
                "prompts: the host's fonts have no glyph for these, so their icons are left as they were"
            );
        }
    }
    if plan.replacements.is_empty() {
        let reasons: Vec<&str> = plan.skipped.iter().map(|&(_, reason)| reason).collect();
        tracing::warn!(
            icons = labels.len(),
            skipped = ?reasons,
            "prompts: no icon could be labelled, so the movie is used as it is"
        );
        return None;
    }
    for done in &plan.replacements {
        tracing::info!(
            icon = done.icon,
            class = %done.class,
            character = done.character,
            tag = done.was,
            cap = done.cap,
            label = done.label,
            bounds = ?done.bounds,
            drawn = ?done.drawn,
            scale = done.scale,
            squeeze = done.squeeze,
            contours = done.contours,
            points = done.points,
            text = %done.text,
            "prompts: drew a key cap and its label over an icon"
        );
    }
    let labelled = match gdk_formats::gfx_write::label_movie(bytes, &asked, &style) {
        Ok(labelled) => labelled,
        Err(error) => {
            tracing::warn!(%error, "prompts: the movie could not be labelled");
            return None;
        }
    };
    // A key is drawn at one font size for every label, so a word's key can reach past
    // the icon's box: what a run that does not squeeze its caps says about that.
    if !plan.over.is_empty() {
        let worst = plan.over.iter().map(|&(_, past)| past).max().unwrap_or(0);
        let icons: Vec<u32> = plan.over.iter().map(|&(icon, _)| icon).collect();
        tracing::info!(
            icons = ?icons,
            widest = worst,
            "prompts: key caps wider than their icon's box, at the one size every key is drawn at"
        );
    }
    tracing::info!(
        icons = plan.replacements.len(),
        blanked = plan.blanked.len(),
        over = plan.over.len(),
        clamped = style.clamp,
        bytes = labelled.len(),
        was = bytes.len(),
        "prompts: drew the key caps over the movie's icons"
    );
    if let Ok(path) = std::env::var("MACBOX_PROMPTS_MOVIE_WRITE") {
        if !path.is_empty() {
            match std::fs::write(&path, &labelled) {
                Ok(()) => tracing::info!(path = %path, bytes = labelled.len(), "prompts: wrote the labelled movie"),
                Err(error) => tracing::warn!(%error, path = %path, "prompts: could not write the labelled movie"),
            }
        }
    }
    Some((labelled, plan.replacements.len()))
}

/// The movie `file` holds, checked and, when `MACBOX_PROMPTS_MOVIE_RECOLOR`
/// asks, recoloured. `None` — after one warning — when the file cannot be read
/// or is not a movie that can be substituted in place.
#[cfg(windows)]
fn movie_config(file: &std::path::Path) -> Option<MovieConfig> {
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(error) => {
            tracing::warn!(
                file = %file.display(),
                %error,
                "prompts: the movie file could not be read; substituting nothing"
            );
            return None;
        }
    };
    let mut bytes = match checked_movie(bytes) {
        Ok(bytes) => bytes,
        Err(why) => {
            tracing::warn!(
                file = %file.display(),
                reason = %why,
                "prompts: the movie file is not one this can substitute; substituting nothing"
            );
            return None;
        }
    };
    let recolored = if switched_on(std::env::var("MACBOX_PROMPTS_MOVIE_RECOLOR").ok().as_deref()) {
        match gdk_formats::gfx::recolor_fills(&mut bytes, [255, 0, 0], 255) {
            Ok(recolored) => {
                tracing::info!(
                    file = %file.display(),
                    colours = recolored,
                    "prompts: recoloured the movie's solid fills red"
                );
                recolored
            }
            Err(error) => {
                tracing::warn!(
                    file = %file.display(),
                    %error,
                    "prompts: the movie could not be recoloured, so it is substituted as it is"
                );
                0
            }
        }
    } else {
        0
    };
    // The labels go on top: the recolour is width-for-width, so the two compose
    // either way round, and a label's fill is the label's own colour.
    let (bytes, labelled) = match label_icons(
        &bytes,
        std::env::var("MACBOX_PROMPTS_MOVIE_LABELS").ok().as_deref(),
    ) {
        Some((labelled, labelled_icons)) => (labelled, labelled_icons),
        None => (bytes, 0),
    };
    Some(MovieConfig::new(
        bytes,
        file.to_path_buf(),
        recolored,
        labelled,
    ))
}

/// The answer text the title wrote through `out`, and where it is: the text's
/// address (its block plus the text offset), and its bytes up to the NUL.
/// `None` when there is no readable text there.
#[cfg(windows)]
fn answer_text_at(out: *mut c_void) -> Option<(usize, Vec<u8>)> {
    let block = (slot_word(out)? as usize) & !STRING_FLAG_MASK;
    // A block is a user-space address, and its low bits hold the flags.
    if block < 0x1_0000 || block >> 47 != 0 {
        return None;
    }
    let at = block.checked_add(STRING_TEXT_OFFSET)?;
    let bytes = gdk_loader::read_guarded(at, MAX_TEXT_BYTES);
    let end = bytes.iter().position(|&byte| byte == 0)?;
    (end > 0).then(|| (at, bytes[..end].to_vec()))
}

/// Points the answer's location string at our own bytes: the 16 hex digits of
/// its address field are overwritten with our buffer's, the same count, so the
/// length field and the tag after it stay byte-identical.
///
/// The store asks by name at kind 3 and hands the movie over at kind 0; the
/// answer text names the bytes either way, so one rewrite serves both. The
/// checks and the digits come from [`rewrite_address`], run on a copy of the
/// text; the title's own text then gets the same 16 bytes, in place.
#[cfg(windows)]
fn redirect(
    text_at: usize,
    text: &[u8],
    config: &MovieConfig,
    kind: u32,
    name: &str,
    call: u32,
) -> bool {
    let mut copy = text.to_vec();
    let Some((address_span, length_span, from, _lf)) =
        rewrite_location(&mut copy, config.address(), config.bytes.len())
    else {
        if !TEXT_REFUSED.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                call,
                kind,
                name,
                bytes = config.bytes.len(),
                text = %String::from_utf8_lossy(text),
                "prompts: the answer is not a location string for a movie of our length; substituting nothing"
            );
        }
        return false;
    };
    let address_digits = copy[address_span.clone()].to_vec();
    let length_digits = copy[length_span.clone()].to_vec();
    let mut written = 0usize;
    let targeted = gdk_loader::write_guarded(
        text_at + address_span.start,
        address_digits.len(),
        |span| {
            span.copy_from_slice(&address_digits);
            written = span.len();
        },
    );
    if targeted.is_some() && written == address_digits.len() {
        let lw = std::cell::Cell::new(0usize);
        let ok = gdk_loader::write_guarded(
            text_at + length_span.start,
            length_digits.len(),
            |span| {
                span.copy_from_slice(&length_digits);
                lw.set(span.len());
            },
        );
        if ok.is_none() || lw.get() != length_digits.len() {
            written = 0;
        }
    }
    if targeted.is_none() || written != address_digits.len() {
        if !SHORT_WRITE.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                call,
                kind,
                name,
                address = format_args!("{:#x}", text_at + address_span.start),
                "prompts: the answer's address field could not be rewritten, so the answer is the title's own"
            );
        }
        return false;
    }
    let substitutions = SUBSTITUTED.fetch_add(1, Ordering::Relaxed) + 1;
    tracing::info!(
        call,
        kind,
        name,
        old_address = format_args!("{:#x}", from),
        new_address = format_args!("{:#x}", config.address()),
        len = config.bytes.len(),
        recolored = config.recolored,
        labelled = config.labelled,
        substitutions,
        "prompts: pointed the answer at our movie"
    );
    true
}

/// Makes the answer our own movie, when the request names the icon sheet: the
/// answer's location string is pointed at our bytes, and, when it is not a
/// location string this can rewrite, the bytes it names are copied over instead.
///
/// The store asks by name at kind 3 — it never reads the address it named, it
/// hands the answer on — and hands the movie over at kind 0, so the redirect is
/// the path that matters and the copy is the fallback. The copy reads the header
/// at the address first: a buffer that does not hold a movie of our length is a
/// different reading of the answer, and is left untouched.
#[cfg(windows)]
fn substitute(out: *mut c_void, asked: Option<&(u32, String)>, call: u32) {
    let Some(config) = MOVIE.get().and_then(Option::as_ref) else {
        return;
    };
    let Some((kind, name)) = asked else {
        return;
    };
    // Every other request the builder answers — a blip texture, another sheet
    // — is the title's own business, and read no further.
    if !icon_request(name) {
        return;
    }
    // The text the title wrote through `out`, which the dump reads the same
    // way: the answer, not the return register.
    let Some((text_at, text)) = answer_text_at(out) else {
        return;
    };
    // 1. The answer is a location string of our movie's length: point it at our
    //    bytes. This is the kind 3 path, and it serves kind 0 the same way.
    if redirect(text_at, &text, config, *kind, name, call) {
        return;
    }
    // 2. Otherwise the answer is not one this can rewrite: copy over the bytes
    //    it names, which only happens when they really hold the movie.
    let text = std::str::from_utf8(&text).ok();
    let Some(plan) = plan(Some(name.as_str()), text, &config.bytes) else {
        return;
    };
    let header = gdk_loader::read_guarded(plan.address, gdk_formats::gfx::HEADER_BYTES);
    if !gdk_formats::gfx::names_movie(&header, plan.bytes) {
        if !UNVERIFIED.swap(true, Ordering::Relaxed) {
            // What is there instead, so a run that refuses says why: the bytes
            // themselves, and the length they claim.
            tracing::warn!(
                call,
                kind = *kind,
                name = %name,
                address = format_args!("{:#x}", plan.address),
                bytes = plan.bytes,
                found = %String::from_utf8_lossy(&header),
                declared = declared_length(&header).unwrap_or_default(),
                "prompts: the answer names bytes that are not a movie of that length; substituting nothing"
            );
        }
        return;
    }
    // The copy itself: the loader checks every page of the span and makes it
    // writable for the length of the closure, and `overwrite` puts our bytes
    // over the first `plan.bytes` of it and nothing past them.
    let mut written = 0usize;
    let copied = gdk_loader::write_guarded(plan.address, plan.bytes, |into| {
        written = overwrite(into, &config.bytes).unwrap_or(0);
    });
    if copied.is_none() || written != plan.bytes {
        if !SHORT_WRITE.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                call,
                kind = *kind,
                name = %name,
                address = format_args!("{:#x}", plan.address),
                written,
                bytes = plan.bytes,
                writable = copied.is_some(),
                "prompts: the movie could not be written over the title's, so it is the title's own"
            );
        }
        return;
    }
    let substitutions = SUBSTITUTED.fetch_add(1, Ordering::Relaxed) + 1;
    tracing::info!(
        call,
        kind = *kind,
        name = %name,
        address = format_args!("{:#x}", plan.address),
        bytes = plan.bytes,
        recolored = config.recolored,
        substitutions,
        file = %config.file.display(),
        "prompts: copied our movie over the title's"
    );
}

/// The line "restore" logs when a movie was loaded: how often it was copied
/// over the title's, and what it was.
#[cfg(windows)]
fn log_movie() {
    let Some(config) = MOVIE.get().and_then(Option::as_ref) else {
        return;
    };
    tracing::info!(
        substitutions = SUBSTITUTED.load(Ordering::Relaxed),
        bytes = config.bytes.len(),
        recolored = config.recolored,
        file = %config.file.display(),
        "prompts: how often our movie was copied over the title's"
    );
}

/// Forgets an earlier run's substitutions, so one install's counts are one
/// run's.
#[cfg(windows)]
fn reset_movie() {
    SUBSTITUTED.store(0, Ordering::Relaxed);
    UNVERIFIED.store(false, Ordering::Relaxed);
    SHORT_WRITE.store(false, Ordering::Relaxed);
    TEXT_REFUSED.store(false, Ordering::Relaxed);
}

/// Verifies the profile's `[prompts]` sites and swaps the movie-address slot
/// for [`movie_address`]. `None` when the switch is off (the default, and
/// nothing is read), or when either site is not this build's (logged once as
/// a warning, and nothing is written).
#[cfg(windows)]
pub fn install(prompts: Option<&PromptsConfig>, image: &LoadedImage) -> Option<String> {
    let switch = std::env::var("MACBOX_PROMPTS_HOOK").ok();
    // A movie to substitute is a request for this hook: without the
    // interception there is no answer to substitute, so the switch it needs is
    // implied rather than silently unmet.
    let movie = movie_file(std::env::var("MACBOX_PROMPTS_MOVIE").ok().as_deref());
    if movie.is_some() && !switched_on(switch.as_deref()) {
        // The movie may come from `MACBOX_PROMPTS_MOVIE` or from
        // `[prompts] movie`; either way a movie to substitute needs the hook.
        tracing::info!("prompts: a movie to substitute asks for the hook, so it is on");
    }
    let decision = gate(
        if movie.is_some() {
            Some("1")
        } else {
            switch.as_deref()
        },
        prompts,
    );
    let Gate::Ready { slot, lookup } = decision else {
        if let Gate::NoSites(reason) = decision {
            tracing::warn!(reason, "prompts: not intercepting the icon movie");
        }
        return None;
    };
    // The cap is read here, once, so a live run can widen or narrow the log
    // without a rebuild; 0 means "only the icon sheets".
    let cap = log_cap(std::env::var("MACBOX_PROMPTS_HOOK_LOG").ok().as_deref());
    LOG_CAP.store(cap, Ordering::Relaxed);
    // The coverage log's switches, read once here like the others: it is off
    // unless MACBOX_PROMPTS_COVERAGE says so, and its cap is the number of
    // lines the run may write.
    let cover = cover_on(std::env::var("MACBOX_PROMPTS_COVERAGE").ok().as_deref());
    COVERAGE_ON.store(cover, Ordering::Relaxed);
    let cover_cap = cover_cap(std::env::var("MACBOX_PROMPTS_COVERAGE_MAX").ok().as_deref());
    COVER_CAP.store(cover_cap, Ordering::Relaxed);
    // The dump's settings are read here too, once; a second install keeps the
    // first choice.
    if DUMP_CONFIG.get().is_none() {
        let _ = DUMP_CONFIG.set(dump_config());
    }
    if let Some(config) = DUMP_CONFIG.get().and_then(Option::as_ref) {
        tracing::info!(
            dir = %config.dir.display(),
            max = config.max,
            "prompts: dumping the movies the UI runtime asks for (.gfx/.gfx2)"
        );
    }
    // The movie is read here too, once, before any title thread runs: the file,
    // the header check and the recolour all happen at install time.
    if MOVIE.get().is_none() {
        let loaded = movie.as_deref().and_then(movie_config);
        let _ = MOVIE.set(loaded);
    }
    if let Some(config) = MOVIE.get().and_then(Option::as_ref) {
        tracing::info!(
            file = %config.file.display(),
            bytes = config.bytes.len(),
            recolored = config.recolored,
            "prompts: our movie will be copied over the title's when the UI runtime asks for the icon sheet"
        );
    }
    let size = image.info().size_of_image as usize;
    // The slot must hold the address the profile names, and that address must
    // be code of this image: anything else is another build.
    // SAFETY: the slot's page is readable in the mapped image, and no title
    // thread runs yet (this runs before the title's main thread starts).
    let original = match unsafe { image.read_pointer(slot.rva) } {
        Ok(pointer) => pointer,
        Err(error) => {
            tracing::warn!(%error, "prompts: the movie-address slot could not be read");
            return None;
        }
    };
    if let Err(error) = gdk_loader::slot::check_slot(
        slot.rva,
        original as u64,
        image.base(),
        size,
        slot.expect,
    ) {
        tracing::warn!(%error, "prompts: the movie-address slot is not this build's; leaving it alone");
        return None;
    }
    if let Err(error) = image.code_address(slot.expect) {
        tracing::warn!(%error, "prompts: the slot does not point at code of this image");
        return None;
    }
    // The class lookup's entry bytes are the build check for the icon redraw
    // that follows: verify them now, so a wrong build is refused before
    // anything is written.
    let entry_len = lookup.expect.len();
    if lookup.rva.checked_add(entry_len).is_none_or(|end| end > size) {
        tracing::warn!(rva = format_args!("{:#x}", lookup.rva), "prompts: the class lookup's entry is outside the image");
        return None;
    }
    let at = match image.code_address(lookup.rva) {
        Ok(at) => at,
        Err(error) => {
            tracing::warn!(%error, "prompts: the class lookup is not code of this image");
            return None;
        }
    };
    // SAFETY: the entry's bytes were checked to lie inside the mapped image's
    // code, and they are only read.
    let found = unsafe { std::slice::from_raw_parts(at as *const u8, entry_len) };
    if let Err(error) = gdk_loader::slot::check_entry(lookup.rva, found, &lookup.expect) {
        tracing::warn!(%error, "prompts: the class lookup bytes are not this build's; leaving both sites alone");
        return None;
    }

    ORIGINAL.store(original, Ordering::Release);
    // SAFETY: the slot was verified above and no title thread runs yet.
    if let Err(error) = unsafe { image.write_pointer(slot.rva, movie_address as *const () as usize) }
    {
        ORIGINAL.store(0, Ordering::Release);
        tracing::warn!(%error, "prompts: the movie-address slot could not be written");
        return None;
    }
    IMAGE_BASE.store(image.base(), Ordering::Release);
    SLOT_RVA.store(slot.rva, Ordering::Release);
    CALLS.store(0, Ordering::Relaxed);
    LOGGED.store(0, Ordering::Relaxed);
    reset_summary();
    reset_dump();
    reset_movie();
    reset_coverage();
    tracing::info!(
        slot = format_args!("{:#x}", slot.rva),
        builder = format_args!("{:#x}", slot.expect),
        class_lookup = format_args!("{:#x}", lookup.rva),
        log = cap,
        "prompts: intercepting the movie-address builder (no answer text changes)"
    );
    Some(format!("prompts@{:#x}", slot.rva))
}

/// Puts the title's own builder back in the slot, if it still holds ours.
/// Idempotent, and a no-op when the hook was never installed.
#[cfg(windows)]
pub fn restore() {
    let base = IMAGE_BASE.load(Ordering::Acquire);
    let slot_rva = SLOT_RVA.load(Ordering::Acquire);
    let original = ORIGINAL.load(Ordering::Acquire);
    if base == 0 || original == 0 {
        return;
    }
    let Ok(slot_rva) = u32::try_from(slot_rva) else {
        return;
    };
    let hook = movie_address as *const () as usize;
    // The loader's verified patch writes only if the slot still holds our
    // pointer, and leaves the page's protection as it found it.
    if gdk_loader::patch_code(base as u64, slot_rva, &hook.to_le_bytes(), &original.to_le_bytes()) {
        tracing::info!("prompts: the title's own movie-address builder is back in the slot");
    } else {
        tracing::warn!("prompts: the movie-address slot no longer holds our builder; not restored");
    }
    // One line for the whole run, before the counters go: how much the builder
    // was asked for, whether the icon sheet was ever one of them, and which
    // movies an opt-in dump wrote.
    log_summary();
    log_dump();
    log_movie();
    log_coverage();
    CALLS.store(0, Ordering::Relaxed);
    LOGGED.store(0, Ordering::Relaxed);
    SLOT_RVA.store(0, Ordering::Release);
    ORIGINAL.store(0, Ordering::Release);
}

// ---------------------------------------------------------------------------
// Which icons a run actually gets (MACBOX_PROMPTS_COVERAGE)
// ---------------------------------------------------------------------------
//
// A prompt still drawn with the console's own art is one of three things: an
// icon id the label table does not name, an icon the writer refused (and said
// why: gfx_write::Plan::skipped), or a movie the substitution never served.
// This logs one line per icon of the sheet we serve, one line per movie name
// the UI runtime asks for -- with whether that name was served and, when it was
// not, why -- and one line per movie name at teardown with how often it was
// asked for. Everything is rate-limited by MACBOX_PROMPTS_COVERAGE_MAX, and off
// by default: with the switch unset nothing here runs, no memory is read and no
// line is written.

/// How many lines one coverage run may write: enough for a sheet's icons and
/// the movie names of a minute, and not one line more.
#[cfg(any(windows, test))]
const COVER_CAP_DEFAULT: u32 = 400;
/// The most it may ask for.
#[cfg(any(windows, test))]
const COVER_CAP_LIMIT: u32 = 4096;

/// Whether MACBOX_PROMPTS_COVERAGE asks for the per-icon lines. Off unless it
/// is explicitly on, so a plain run logs what it logged before.
#[cfg(any(windows, test))]
fn cover_on(switch: Option<&str>) -> bool {
    switched_on(switch)
}

/// The number of lines MACBOX_PROMPTS_COVERAGE_MAX allows: 400 when it is
/// unset, empty or not a number, clamped to 0..=COVER_CAP_LIMIT, and 0 logs
/// nothing at all.
#[cfg(any(windows, test))]
fn cover_cap(switch: Option<&str>) -> u32 {
    switch
        .map(str::trim)
        .filter(|asked| !asked.is_empty())
        .and_then(|asked| asked.parse::<i64>().ok())
        .map_or(COVER_CAP_DEFAULT, |asked| {
            asked.clamp(0, i64::from(COVER_CAP_LIMIT)) as u32
        })
}

/// Whether a line may be written: the run has written "written" of its "cap".
#[cfg(any(windows, test))]
fn cover_room(written: u32, cap: u32) -> bool {
    written < cap
}

/// The icon ids of "ids" as the runs they form, sorted and without repeats:
/// 4-39,58,59. A sheet has forty of them, so the line that lists them names the
/// runs rather than every id.
#[cfg(any(windows, test))]
fn icon_spans(ids: &[u32]) -> String {
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut spans = String::new();
    let mut at = 0usize;
    while at < sorted.len() {
        let mut end = at;
        while end + 1 < sorted.len() && sorted[end + 1] == sorted[end] + 1 {
            end += 1;
        }
        if !spans.is_empty() {
            spans.push(',');
        }
        if end == at {
            spans.push_str(&sorted[at].to_string());
        } else {
            spans.push_str(&format!("{}-{}", sorted[at], sorted[end]));
        }
        at = end + 1;
    }
    spans
}

/// What became of one icon of a sheet the labels name: "replaced", the writer's
/// own reason for leaving it alone, or the fact that no label names it at all.
/// The reasons are the writer's, so the line and the drawing cannot disagree.
#[cfg(any(windows, test))]
fn cover_verdict(
    icon: u32,
    labels: &[(u32, &str)],
    plan: Option<&gdk_formats::gfx_write::Plan>,
) -> String {
    if !labels.iter().any(|(named, _)| *named == icon) {
        return "no label names this id".to_owned();
    }
    if let Some(plan) = plan {
        if plan.replacements.iter().any(|done| done.icon == icon) {
            return "replaced".to_owned();
        }
        if let Some((_, reason)) = plan.skipped.iter().find(|(skipped, _)| *skipped == icon) {
            return (*reason).to_owned();
        }
    }
    "named by a label, and not drawn".to_owned()
}

#[cfg(windows)]
static COVERAGE_ON: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static COVER_WRITTEN: AtomicU32 = AtomicU32::new(0);
#[cfg(windows)]
static COVER_CAP: AtomicU32 = AtomicU32::new(COVER_CAP_DEFAULT);

/// One movie name the UI runtime asked for, and what the substitution did with
/// it. The address it answered with is not kept: it is a reused buffer and
/// changes under the same name.
#[cfg(windows)]
#[derive(Clone, Debug, Default)]
struct CoverName {
    /// How often the name was asked for.
    calls: u32,
    /// The kind the last request carried.
    kind: u32,
    /// The length the last answer named, when it named one.
    length: Option<usize>,
    /// Whether our movie went into that answer.
    served: bool,
    /// Why it did not, when it did not.
    reason: &'static str,
}

#[cfg(windows)]
static COVER_NAMES: std::sync::OnceLock<
    std::sync::Mutex<std::collections::BTreeMap<String, CoverName>>,
> = std::sync::OnceLock::new();

/// The names asked for so far, with the first request of each logged in full.
#[cfg(windows)]
fn cover_names() -> &'static std::sync::Mutex<std::collections::BTreeMap<String, CoverName>> {
    COVER_NAMES.get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()))
}

/// Writes one coverage line when the run still has room, and says whether it
/// did. The line is built by the closure, so one that is not written costs
/// nothing to skip.
#[cfg(windows)]
fn cover_line(log: impl FnOnce()) -> bool {
    let cap = COVER_CAP.load(Ordering::Relaxed);
    let written = COVER_WRITTEN.load(Ordering::Relaxed);
    if !cover_room(written, cap) {
        return false;
    }
    COVER_WRITTEN.fetch_add(1, Ordering::Relaxed);
    log();
    true
}

/// Logs the icons of the sheet we serve: the id each class names, the class
/// itself, the character it places where the console drew its glyph, and
/// whether the labels replaced it -- with the writer's reason when they did
/// not.
///
/// This is the one line per icon a run needs: an icon whose id no label names,
/// or one the writer refused, is exactly the console art that is still drawn.
#[cfg(windows)]
fn cover_icons(bytes: &[u8], labels: &[(u32, &str)], plan: &gdk_formats::gfx_write::Plan) {
    let Ok(glyphs) = gdk_formats::gfx::glyphs(bytes) else {
        return;
    };
    let mut ids: Vec<u32> = Vec::new();
    let mut other: Vec<String> = Vec::new();
    for glyph in &glyphs {
        let Some(icon) = gdk_formats::gfx_write::icon_of(&glyph.name) else {
            if !other.contains(&glyph.name) {
                other.push(glyph.name.clone());
            }
            continue;
        };
        if ids.contains(&icon) {
            continue;
        }
        ids.push(icon);
        let verdict = cover_verdict(icon, labels, Some(plan));
        let text = labels
            .iter()
            .find(|(named, _)| *named == icon)
            .map_or("", |(_, text)| *text);
        let placed = glyph
            .characters
            .iter()
            .find(|placement| placement.depth == gdk_formats::gfx_write::LABEL_DEPTH)
            .and_then(|placement| placement.character);
        cover_line(|| {
            tracing::info!(
                sheet = "ours",
                icon,
                class = %glyph.name,
                character = glyph.character,
                label_shape = placed.unwrap_or_default(),
                has_label_shape = placed.is_some(),
                text,
                verdict,
                "prompts: coverage: one icon of the sheet we serve"
            );
        });
    }
    // A class that is not an icon id is one no label table can name: it is
    // logged once, with the runs of the ids it sits beside.
    if !other.is_empty() {
        let spans = icon_spans(&ids);
        cover_line(|| {
            tracing::info!(
                sheet = "ours",
                ids = %spans,
                count = ids.len(),
                named = ?other,
                "prompts: coverage: the sheet's classes that are not icon ids"
            );
        });
    }
}

/// Logs one request for a movie sheet as the substitution sees it: the name,
/// the kind, the length the answer names, whether our movie was served, and --
/// when it was not -- the reason. One line per distinct name; the teardown line
/// counts the rest.
#[cfg(windows)]
fn cover_request(out: *mut c_void, call: u32, kind: u32, name: &str) {
    if !COVERAGE_ON.load(Ordering::Relaxed) {
        return;
    }
    if !dumpable(name) {
        return;
    }
    let answer = answer_text(out);
    let answered = answer.as_deref().and_then(answered_movie);
    let config = MOVIE.get().and_then(Option::as_ref);
    // Whether the answer is one this build could point at our bytes: the same
    // test redirect makes, on a copy of the text, so nothing is written here.
    let rewritable = config.is_some_and(|config| {
        answer.as_deref().is_some_and(|text| {
            let mut copy = text.as_bytes().to_vec();
            rewrite_location(&mut copy, config.address(), config.bytes.len()).is_some()
        })
    });
    let gate = icon_request(name);
    let served = gate && rewritable;
    let reason = if served {
        "our movie"
    } else if config.is_none() {
        "no movie is substituted (MACBOX_PROMPTS_MOVIE is unset)"
    } else if !gate {
        "a name the substitution does not answer"
    } else if answered.is_none() {
        "the answer names no address"
    } else {
        "the answer's fields are not ours to rewrite"
    };
    let first = {
        let mut names = cover_names()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = names.entry(name.to_owned()).or_insert_with(|| CoverName {
            kind,
            length: answered.and_then(|asked| asked.length),
            served,
            reason,
            ..CoverName::default()
        });
        entry.calls = entry.calls.saturating_add(1);
        entry.calls == 1
    };
    if !first {
        return;
    }
    let ours = config.map_or(0, |config| config.bytes.len());
    let length = answered.and_then(|asked| asked.length);
    cover_line(|| {
        tracing::info!(
            call,
            name,
            kind,
            length = length.unwrap_or_default(),
            ours,
            address = format_args!("{:#x}", answered.map_or(0, |asked| asked.address)),
            served,
            reason,
            answer = answer.as_deref().unwrap_or(""),
            "prompts: coverage: one movie the UI runtime asked for"
        );
    });
}

/// Forgets an earlier run's coverage, so one install's lines are one run's.
#[cfg(windows)]
fn reset_coverage() {
    let mut names = cover_names()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    names.clear();
    COVER_WRITTEN.store(0, Ordering::Relaxed);
}

/// The line "restore" logs when coverage was on: every movie name the run asked
/// for, how often, and what the substitution did with it.
#[cfg(windows)]
fn log_coverage() {
    if !COVERAGE_ON.load(Ordering::Relaxed) {
        return;
    }
    let names = cover_names()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if names.is_empty() {
        return;
    }
    let calls: u32 = names.values().map(|seen| seen.calls).sum();
    tracing::info!(
        movies = names.len(),
        calls,
        lines = COVER_WRITTEN.load(Ordering::Relaxed),
        "prompts: coverage: the movie names this run asked for"
    );
    for (name, seen) in names.iter() {
        tracing::info!(
            name = %name,
            calls = seen.calls,
            kind = seen.kind,
            length = seen.length.unwrap_or_default(),
            served = seen.served,
            reason = seen.reason,
            "prompts: coverage: one movie name of the run"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_coverage_cap_is_the_number_of_lines_a_run_may_write() {
        assert_eq!(cover_cap(None), COVER_CAP_DEFAULT);
        assert_eq!(cover_cap(Some("")), COVER_CAP_DEFAULT);
        assert_eq!(cover_cap(Some("  ")), COVER_CAP_DEFAULT);
        assert_eq!(cover_cap(Some("many")), COVER_CAP_DEFAULT);
        assert_eq!(cover_cap(Some("1.5")), COVER_CAP_DEFAULT);
        assert_eq!(cover_cap(Some("7")), 7);
        assert_eq!(cover_cap(Some(" 7 ")), 7);
        assert_eq!(cover_cap(Some("0")), 0);
        assert_eq!(cover_cap(Some("-9")), 0);
        assert_eq!(cover_cap(Some("99999")), COVER_CAP_LIMIT);
        // Room is what is left, and a cap of nothing leaves none.
        assert!(cover_room(0, 1));
        assert!(!cover_room(1, 1));
        assert!(!cover_room(0, 0));
        assert!(cover_room(COVER_CAP_LIMIT - 1, COVER_CAP_LIMIT));
        assert!(!cover_room(COVER_CAP_LIMIT, COVER_CAP_LIMIT));
        // The switch reads like every other one of this module.
        assert!(cover_on(Some("1")));
        assert!(cover_on(Some("ON")));
        assert!(!cover_on(None));
        assert!(!cover_on(Some("0")));
    }

    #[test]
    fn the_ids_a_sheet_exports_are_written_as_the_runs_they_form() {
        assert_eq!(icon_spans(&[]), "");
        assert_eq!(icon_spans(&[7]), "7");
        assert_eq!(icon_spans(&[4, 5, 6, 9]), "4-6,9");
        assert_eq!(icon_spans(&[9, 4, 5, 5, 6]), "4-6,9");
        assert_eq!(icon_spans(&[4, 5, 6, 7, 8]), "4-8");
        assert_eq!(icon_spans(&[4, 5, 6, 7, 8, 10, 11]), "4-8,10-11");
        assert_eq!(icon_spans(&[58, 59]), "58-59");
        assert_eq!(icon_spans(&[39, 4, 58, 5, 59]), "4-5,39,58-59");
        assert_eq!(icon_spans(&[0]), "0");
    }

    #[test]
    fn an_icons_verdict_is_the_writers_own_reason() {
        let labels = vec![(5, "F"), (6, "Esc"), (7, "Q")];
        // An id no label names is the first way a prompt stays console art.
        assert_eq!(
            cover_verdict(9, &labels, None),
            "no label names this id".to_owned()
        );
        // A label whose icon the writer skipped says the writer's reason.
        let mut plan = gdk_formats::gfx_write::Plan::default();
        plan.skipped.push((6, "no shape at the label's depth"));
        plan.skipped.push((7, "a shape another icon places"));
        assert_eq!(
            cover_verdict(6, &labels, Some(&plan)),
            "no shape at the label's depth".to_owned()
        );
        assert_eq!(
            cover_verdict(7, &labels, Some(&plan)),
            "a shape another icon places".to_owned()
        );
        // A label the writer drew says so.
        let mut drawn = plan.clone();
        drawn.replacements.push(gdk_formats::gfx_write::Replacement {
            icon: 5,
            class: "sheet.input_icons.Main_Button_5".to_owned(),
            character: 24,
            was: 22,
            cap: 90,
            label: 91,
            added: false,
            bounds: Some([0, 1280, 0, 1280]),
            drawn: [10, 1270, 10, 1270],
            text: "F".to_owned(),
            scale: 40.0,
            squeeze: 1.0,
            contours: 1,
            points: 5,
        });
        assert_eq!(cover_verdict(5, &labels, Some(&drawn)), "replaced".to_owned());
        // A label the plan does not mention at all was not drawn either.
        assert_eq!(
            cover_verdict(5, &labels, Some(&plan)),
            "named by a label, and not drawn".to_owned()
        );
    }


    const BASE: usize = 0x1_4000_0000;
    const SLOT: usize = 0x200;
    const CODE: usize = 0x100;

    /// The profile's sites, pointing at the fake image below.
    fn sites(entry: [u8; 4]) -> PromptsConfig {
        PromptsConfig {
            movie_slot: Some(PointerSlot {
                rva: SLOT,
                expect: CODE,
            }),
            class_lookup: Some(EntrySite {
                rva: CODE,
                expect: entry.to_vec(),
            }),
        }
    }

    /// A fake image: the slot points at `CODE`, whose first bytes are an entry.
    fn image(entry: [u8; 4]) -> Vec<u8> {
        let mut bytes = vec![0u8; 0x400];
        gdk_loader::slot::put_word(&mut bytes, SLOT, (BASE + CODE) as u64).unwrap();
        bytes[CODE..CODE + 4].copy_from_slice(&entry);
        bytes
    }

    #[test]
    fn the_hook_is_off_unless_the_switch_is_set() {
        let sites = sites([0x56, 0x57, 0x53, 0x48]);
        for switch in [None, Some(""), Some("0"), Some("off"), Some("false"), Some("no")] {
            assert_eq!(gate(switch, Some(&sites)), Gate::Off);
        }
        assert!(matches!(gate(Some("1"), None), Gate::NoSites(_)));
        assert!(matches!(gate(Some("on"), Some(&sites)), Gate::Ready { .. }));
        for switch in [Some("1"), Some(" ON "), Some("true"), Some("yes")] {
            assert!(matches!(gate(switch, Some(&sites)), Gate::Ready { .. }));
        }
    }

    #[test]
    fn a_verified_site_pair_swaps_and_restores_the_slot() {
        let sites = sites([0x56, 0x57, 0x53, 0x48]);
        let mut image = image([0x56, 0x57, 0x53, 0x48]);
        let Gate::Ready { slot, lookup } = gate(Some("1"), Some(&sites)) else {
            panic!("the switch and the sites make the hook ready");
        };
        let original = gdk_loader::slot::word_at(&image, slot.rva).unwrap();
        assert_eq!(
            gdk_loader::slot::check_slot(slot.rva, original, BASE, image.len(), slot.expect)
                .unwrap(),
            BASE + CODE
        );
        assert!(
            gdk_loader::slot::check_entry(
                lookup.rva,
                &image[lookup.rva..lookup.rva + lookup.expect.len()],
                &lookup.expect
            )
            .is_ok()
        );
        // The swap the install path performs, and the teardown's restore.
        let hook = (BASE + 0x800) as u64;
        gdk_loader::slot::put_word(&mut image, slot.rva, hook).unwrap();
        assert_eq!(gdk_loader::slot::word_at(&image, slot.rva).unwrap(), hook);
        gdk_loader::slot::put_word(&mut image, slot.rva, original).unwrap();
        assert_eq!(gdk_loader::slot::word_at(&image, slot.rva).unwrap(), original);
    }

    #[test]
    fn another_builds_slot_or_entry_is_refused() {
        // The slot points elsewhere in the image.
        let mut pointed_elsewhere = image([0x56, 0x57, 0x53, 0x48]);
        gdk_loader::slot::put_word(&mut pointed_elsewhere, SLOT, (BASE + CODE + 0x10) as u64)
            .unwrap();
        let original = gdk_loader::slot::word_at(&pointed_elsewhere, SLOT).unwrap();
        assert!(
            gdk_loader::slot::check_slot(SLOT, original, BASE, pointed_elsewhere.len(), CODE)
                .is_err(),
            "a slot naming another address is refused"
        );
        // The slot is right, the entry is not.
        let another_entry = image([0x56, 0x57, 0x53, 0x49]);
        assert!(
            gdk_loader::slot::check_entry(
                CODE,
                &another_entry[CODE..CODE + 4],
                &[0x56, 0x57, 0x53, 0x48]
            )
            .is_err(),
            "another prologue is refused"
        );
    }

    #[test]
    fn a_request_record_is_read_as_a_kind_and_a_string() {
        let mut block = vec![0u8; STRING_TEXT_OFFSET];
        block.extend_from_slice(b"gamepad_icons.gfx\0");
        assert_eq!(ui_text(&block), Some("gamepad_icons.gfx"));
        // Flags in the pointer's low bits do not move the text.
        let string = UiString(block.as_ptr().addr() | STRING_FLAG_MASK);
        assert_eq!(string.0 & !STRING_FLAG_MASK, block.as_ptr().addr());

        let mut record = vec![0u8; RECORD_BYTES];
        record[KIND_AT..KIND_AT + 4].copy_from_slice(&3u32.to_le_bytes());
        record[NAME_AT..NAME_AT + 8].copy_from_slice(&(string.0 as u64).to_le_bytes());
        assert_eq!(request_at(&record), Some((3, string)));
        // A record too short to hold a name has none.
        assert_eq!(request_at(&record[..NAME_AT]), None);
        // An empty or NUL-less string block has no text.
        assert_eq!(ui_text(&[0u8; STRING_TEXT_OFFSET]), None);
        assert_eq!(ui_text(b"short"), None);
        assert_eq!(ui_text(&[0u8; MAX_TEXT_BYTES]), None);
    }

    #[test]
    fn the_log_cap_reads_and_clamps() {
        // Unset, empty and not-a-number all mean the documented default.
        assert_eq!(log_cap(None), LOG_CAP_DEFAULT);
        assert_eq!(log_cap(Some("")), LOG_CAP_DEFAULT);
        assert_eq!(log_cap(Some("   ")), LOG_CAP_DEFAULT);
        assert_eq!(log_cap(Some("eight")), LOG_CAP_DEFAULT);
        assert_eq!(log_cap(Some("8.5")), LOG_CAP_DEFAULT);
        // A number is the number, spaces and all; 0 logs none.
        assert_eq!(log_cap(Some("0")), 0);
        assert_eq!(log_cap(Some("12")), 12);
        assert_eq!(log_cap(Some(" 3 ")), 3);
        assert_eq!(log_cap(Some("+4")), 4);
        assert_eq!(log_cap(Some("512")), LOG_CAP_MAX);
        // Both ends clamp, so the log of a live run is never unbounded.
        assert_eq!(log_cap(Some("513")), LOG_CAP_MAX);
        assert_eq!(log_cap(Some("100000")), LOG_CAP_MAX);
        assert_eq!(log_cap(Some("-1")), 0);
        assert_eq!(log_cap(Some("-4096")), 0);
    }

    #[test]
    fn an_icon_sheet_is_logged_whatever_the_cap_says() {
        let blip = (5u32, "blip_I6B.dds".to_owned());
        let icons = (2u32, "gamepad_icons.gfx".to_owned());
        // Cap 0, the shape a live run used to get: only the override path logs.
        assert!(!count_it(0, Some(&blip), 0));
        assert!(!count_it(0, None, 0));
        assert!(count_it(0, Some(&icons), 0));
        // The override is not counted against the cap: call 0 is the first the
        // cap logs, call 8 the first it does not, and the icon sheet past it
        // still logs.
        assert!(count_it(0, Some(&blip), LOG_CAP_DEFAULT));
        assert!(count_it(7, Some(&blip), LOG_CAP_DEFAULT));
        assert!(!count_it(8, Some(&blip), LOG_CAP_DEFAULT));
        assert!(!count_it(5000, Some(&blip), LOG_CAP_DEFAULT));
        assert!(count_it(8, Some(&icons), LOG_CAP_DEFAULT));
        assert!(count_it(5000, Some(&icons), LOG_CAP_DEFAULT));
        // ".gfx2" and any `gamepad_icons` name count, whatever the case.
        for name in [
            "prompts.gfx2",
            "PROMPTS.GFX",
            "Gamepad_Icons.dds",
            "gamepad_icons.gfx2",
            "gamepad_icons",
        ] {
            assert!(always_logged(Some(name)), "{name}");
            assert!(count_it(LOG_CAP_MAX, Some(&(2u32, name.to_owned())), 0), "{name}");
        }
        for name in ["blip_I6B.dds", "gamepad.dds", "icons.gfx.dds", "gfx"] {
            assert!(!always_logged(Some(name)), "{name}");
            assert!(
                !count_it(LOG_CAP_MAX, Some(&(5u32, name.to_owned())), LOG_CAP_MAX),
                "{name}"
            );
        }
        // No readable name is never the override.
        assert!(!always_logged(None));

        // The policy the hooked builder applies, over a run of requests: the
        // cap at 2, two icon sheets among three blips.
        fn run(requests: &[(u32, &str)], cap: u32) -> (Vec<String>, u32) {
            let mut counted = 0u32;
            let mut logged = Vec::new();
            for (kind, name) in requests {
                let asked = (*kind, (*name).to_owned());
                if always_logged(Some(*name)) {
                    logged.push((*name).to_owned());
                } else if count_it(counted, Some(&asked), cap) {
                    counted += 1;
                    logged.push((*name).to_owned());
                }
            }
            (logged, counted)
        }
        let (logged, counted) = run(
            &[
                (5, "blip_I6B.dds"),
                (2, "gamepad_icons.gfx"),
                (5, "blip_I70.dds"),
                (5, "blip_I99.dds"),
                (3, "prompts.gfx2"),
            ],
            2,
        );
        assert_eq!(
            logged,
            vec![
                "blip_I6B.dds",
                "gamepad_icons.gfx",
                "blip_I70.dds",
                "prompts.gfx2"
            ],
            "the cap logs two blips, and each icon sheet rides along"
        );
        assert_eq!(counted, 2, "an icon sheet uses none of the cap's slots");
    }

    #[test]
    fn the_summary_counts_requests_names_and_the_icon_sheet() {
        let mut summary = Summary::default();
        assert_eq!(summary.seen, 0);
        assert_eq!(summary.names.len(), 0);
        assert!(!summary.gamepad_icons);
        // Every request is counted, readable name or not.
        summary.record(None);
        assert_eq!(summary.seen, 1);
        for (kind, name) in [
            (5u32, "blip_I6B.dds"),
            (5, "blip_I6B.dds"),
            (5, "blip_I70.dds"),
            (2, "gamepad_icons.gfx"),
        ] {
            summary.record(Some(&(kind, name.to_owned())));
        }
        assert_eq!(summary.seen, 5, "every request is counted once");
        assert_eq!(summary.names.len(), 3, "three distinct names");
        assert!(summary.gamepad_icons, "the icon sheet was asked for");
        // A run that only ever saw blips says the icon sheet never came.
        let mut blips = Summary::default();
        blips.record(Some(&(5, "blip_I6B.dds".to_owned())));
        assert!(!blips.gamepad_icons);
        assert_eq!(blips.seen, 1);
        assert_eq!(blips.names.len(), 1);
    }

    /// A movie of one frame that exports the class `Icon`: `FWS`, a zeroed frame
    /// rectangle, 24 fps, one frame, a class table and an end tag.
    fn icon_movie() -> Vec<u8> {
        let mut table = 1u16.to_le_bytes().to_vec();
        table.extend_from_slice(&1u16.to_le_bytes());
        table.extend_from_slice(b"Icon\0");
        let mut movie = vec![b'F', b'W', b'S', 9, 0, 0, 0, 0, 0x78];
        movie.extend_from_slice(&[0; 8]);
        movie.extend_from_slice(&[0x00, 0x18, 0x01, 0x00]);
        let length = u16::try_from(table.len()).unwrap();
        movie.extend_from_slice(&((76u16 << 6) | length).to_le_bytes());
        movie.extend_from_slice(&table);
        movie.extend_from_slice(&[0x00, 0x00]);
        let length = u32::try_from(movie.len()).unwrap();
        movie[4..8].copy_from_slice(&length.to_le_bytes());
        movie
    }

    /// Title memory the dump reads: `memory` at `base`, nothing anywhere else.
    fn reader(base: usize, memory: &[u8]) -> impl Fn(usize, usize) -> Vec<u8> + '_ {
        move |address: usize, len: usize| {
            let at = address.wrapping_sub(base);
            if at >= memory.len() {
                return Vec::new();
            }
            memory[at..(at + len).min(memory.len())].to_vec()
        }
    }

    #[test]
    fn the_dump_is_off_unless_its_switches_ask_for_it() {
        for switch in [None, Some(""), Some("   ")] {
            assert_eq!(dump_dir(switch), None, "a dump is never the default");
        }
        assert_eq!(
            dump_dir(Some(" /tmp/dump ")),
            Some(std::path::PathBuf::from("/tmp/dump"))
        );
        // The count: 4 by default, and both ends clamp.
        assert_eq!(dump_max(None), DUMP_MAX_DEFAULT);
        assert_eq!(dump_max(Some("")), DUMP_MAX_DEFAULT);
        assert_eq!(dump_max(Some("four")), DUMP_MAX_DEFAULT);
        assert_eq!(dump_max(Some("0")), 0);
        assert_eq!(dump_max(Some(" 2 ")), 2);
        assert_eq!(dump_max(Some("-3")), 0);
        assert_eq!(dump_max(Some("64")), DUMP_MAX_LIMIT);
        assert_eq!(dump_max(Some("1000")), DUMP_MAX_LIMIT);
        // The scan: 16 MiB by default, 0 off, and at most 256 MiB.
        assert_eq!(dump_scan(None), 16 << 20);
        assert_eq!(dump_scan(Some("")), 16 << 20);
        assert_eq!(dump_scan(Some("wide")), 16 << 20);
        assert_eq!(dump_scan(Some("0")), 0);
        assert_eq!(dump_scan(Some(" 4 ")), 4 << 20);
        assert_eq!(dump_scan(Some("256")), 256 << 20);
        assert_eq!(dump_scan(Some("9999")), 256 << 20);
        assert_eq!(dump_scan(Some("-1")), 16 << 20);
        // Only a movie sheet is dumped; the same builder answers blips.
        for name in ["gamepad_icons.gfx", "PROMPTS.GFX2", "input_icons.gfx", "a.gfx2"] {
            assert!(dumpable(name), "{name}");
        }
        for name in ["blip_I6B.dds", "gamepad_icons.dds", "gfx", "a.gfx.dds"] {
            assert!(!dumpable(name), "{name}");
        }
    }

    #[test]
    fn an_answer_text_names_the_movie_it_answered_with() {
        let store = Answered {
            address: 0x7ff6_1234_0000,
            length: Some(28672),
        };
        assert_eq!(
            answered_movie("memory:$00007FF612340000,28672,0:darner:gamepad_icons.gfx"),
            Some(store)
        );
        // The live form: the reading is the same, and the store's tag after
        // the length is not part of it.
        assert_eq!(
            answered_movie("memory:$0000000283413000,28148,0:str:00046(106384"),
            Some(Answered {
                address: 0x2_8341_3000,
                length: Some(28148),
            })
        );
        // A store text that names no length still names the address.
        assert_eq!(
            answered_movie("memory:$00007FF612340000"),
            Some(Answered {
                length: None,
                ..store
            })
        );
        // A bare address names no length, and is taken from user space only.
        assert_eq!(
            answered_movie("0x7ff612340000"),
            Some(Answered {
                length: None,
                ..store
            })
        );
        for text in [
            "",
            "   ",
            "blip",
            "0x10",
            "0",
            "memory:$0,28672,0:x",
            "memory:$zzz,1,0:x",
        ] {
            assert_eq!(answered_movie(text), None, "{text:?}");
        }
        // The bytes read at a reading: its own length, or the window.
        assert_eq!(want_bytes(Some(28672)), 28672);
        assert_eq!(want_bytes(Some(DUMP_LIMIT_BYTES)), DUMP_LIMIT_BYTES);
        for length in [None, Some(0), Some(DUMP_LIMIT_BYTES + 1), Some(usize::MAX)] {
            assert_eq!(want_bytes(length), DUMP_WINDOW_BYTES, "{length:?}");
        }
        // A reading's label and the dedupe: two readings of one address are
        // one attempt, and the first label wins.
        let mut candidates = Vec::new();
        push_candidate(&mut candidates, "out-slot", 0, None, true);
        assert!(candidates.is_empty(), "no address is no attempt");
        push_candidate(&mut candidates, "out-slot", 0x1000, None, true);
        push_candidate(&mut candidates, "return", 0x1000, None, true);
        push_candidate(&mut candidates, "return", 0x2000, None, true);
        assert_eq!(
            candidates,
            vec![
                Candidate {
                    label: "out-slot",
                    address: 0x1000,
                    length: None,
                    scan: true,
                },
                Candidate {
                    label: "return",
                    address: 0x2000,
                    length: None,
                    scan: true,
                },
            ]
        );
        assert_eq!(
            text_candidate("return-text", Some("memory:$0000000283413000,28148,0:str:1")),
            Some(Candidate {
                label: "return-text",
                address: 0x2_8341_3000,
                length: Some(28148),
                scan: true,
            })
        );
        assert_eq!(text_candidate("return-text", None), None);
        // Signatures, and where a chunk holds them.
        assert_eq!(signature(b"FWS\x09"), Some(*b"FWS"));
        assert_eq!(signature(b"CFX\x09"), Some(*b"CFX"));
        assert_eq!(signature(b"FWS"), Some(*b"FWS"));
        assert_eq!(signature(b"FW"), None);
        assert_eq!(signature(b""), None);
        assert_eq!(signatures(b"..FWS..GFX.."), vec![2, 7]);
        assert_eq!(signatures(b"...."), Vec::<usize>::new());
        assert_eq!(declared_length(&icon_movie()), Some(icon_movie().len()));
        assert_eq!(declared_length(b"FWS"), None);
        // A name is a file name: a path in it stays in the dump's directory.
        assert_eq!(file_stem("gamepad_icons.gfx"), "gamepad_icons.gfx");
        assert_eq!(file_stem("../../etc/passwd"), ".._.._etc_passwd");
        assert_eq!(file_stem(""), "movie");
        // JSON text escaping keeps the sidecar parseable.
        assert_eq!(json_text("a\"b\\c"), "a\\\"b\\\\c");
        assert_eq!(json_text("x\u{1}y"), "x\\u0001y");
    }

    #[test]
    fn a_dump_finds_the_movie_past_the_address_the_answer_names() {
        const BASE: usize = 0x1_4000_0000;
        let movie = icon_movie();
        // The address the live answer named: a page of zeros, then floats.
        let mut memory = vec![0u8; 0x4000];
        for (at, byte) in memory[0x1000..0x2000].iter_mut().enumerate() {
            *byte = u8::try_from(at % 251).unwrap();
        }
        memory[0x3000..0x3000 + movie.len()].copy_from_slice(&movie);
        let read = reader(BASE, &memory);
        // Without the scan, the address the answer named holds no movie.
        assert!(find_movie(&read, BASE + 0x1000, Some(28148), 0).is_none());
        // With it, the movie 8 KiB later is found, and only it is written.
        let found = find_movie(&read, BASE + 0x1000, Some(28148), 1 << 20)
            .expect("the window holds a movie");
        assert_eq!(found.at, BASE + 0x3000);
        assert_eq!(found.offset, 0x2000);
        assert_eq!(found.signature, *b"FWS");
        assert_eq!(found.classes, vec!["Icon".to_owned()]);
        assert_eq!(found.bytes, movie);
        assert!(found.complete);
        assert!(found.rect_sane);
        assert_eq!(found.declared, Some(u32::try_from(movie.len()).unwrap()));
        assert_eq!(found.walked, movie.len());

        let dir = std::env::temp_dir().join(format!("macbox-prompts-dump-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let candidate = Candidate {
            label: "answer-text",
            address: BASE + 0x1000,
            length: Some(28148),
            scan: true,
        };
        let written = write_movie(&dir, "input_icons.gfx", 28, Some(3), &candidate, &found).unwrap();
        assert_eq!(std::fs::read(&written.file).unwrap(), movie, "only the movie");
        assert_eq!(written.interpretation, "answer-text");
        assert_eq!(written.movie, BASE + 0x3000);
        assert_eq!(written.offset, 0x2000);
        assert_eq!(written.classes, 1);
        assert_eq!(written.guessed, None);
        let bytes_written = format!("\"bytes_written\":{}", movie.len());
        let sidecar = std::fs::read_to_string(dir.join("input_icons.gfx-28.json")).unwrap();
        for expected in [
            "\"name\":\"input_icons.gfx\"",
            "\"call\":28",
            "\"kind\":3",
            "\"interpretation\":\"answer-text\"",
            "\"address\":\"0x140001000\"",
            "\"movie_address\":\"0x140003000\"",
            "\"offset\":8192",
            "\"signature\":\"FWS\"",
            "\"classes\":1",
            "\"truncated\":false",
            bytes_written.as_str(),
            "\"guessed_length\":null",
        ] {
            assert!(sidecar.contains(expected), "{expected} is not in {sidecar}");
        }

        // A name is written once, and only the first few names are.
        let mut dumped = Dumped::default();
        assert_eq!(claim(&dumped, "a.gfx", 2), Claim::Go);
        dumped.names.push("a.gfx".to_owned());
        assert_eq!(claim(&dumped, "a.gfx", 2), Claim::Already);
        assert_eq!(claim(&dumped, "b.gfx", 2), Claim::Go);
        dumped.names.push("b.gfx".to_owned());
        assert_eq!(claim(&dumped, "c.gfx", 2), Claim::Full);
        assert_eq!(claim(&dumped, "a.gfx", 2), Claim::Already);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_window_of_garbage_holds_no_movie() {
        const BASE: usize = 0x1_4000_0000;
        let junk = vec![0u8; 0x2000];
        let read = reader(BASE, &junk);
        assert!(find_movie(&read, BASE + 0x10, Some(0x100), 1 << 20).is_none());
        // Nothing mapped at all is no movie either.
        assert!(find_movie(|_, _| Vec::new(), BASE, None, 1 << 20).is_none());
    }

    #[test]
    fn a_window_that_stops_before_the_end_tag_is_only_a_second_choice() {
        const BASE: usize = 0x1_4000_0000;
        let movie = icon_movie();
        // Cut the end tag off: the walk runs off the end of the bytes, which
        // is a second choice, and its classes are still listed.
        let window = &movie[..movie.len() - 2];
        // Exactly the bytes at hand: no zero padding that would read as an
        // end tag.
        let memory = window.to_vec();
        let read = reader(BASE, &memory);
        let found = find_movie(&read, BASE, None, 0).expect("the classes are still there");
        assert!(!found.complete, "a window is not a whole movie");
        assert!(found.rect_sane);
        assert_eq!(found.rank(), 1, "a window is the last choice");
        assert_eq!(found.classes, vec!["Icon".to_owned()]);
        assert_eq!(found.declared, Some(u32::try_from(movie.len()).unwrap()));
        // And it is still written, with the sidecar saying how far it went.
        let dir = std::env::temp_dir().join(format!("macbox-prompts-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let candidate = Candidate {
            label: "return",
            address: BASE,
            length: None,
            scan: true,
        };
        let written = write_movie(&dir, "cut.gfx", 9, None, &candidate, &found).unwrap();
        assert_eq!(written.guessed, Some(DUMP_WINDOW_BYTES));
        assert!(!written.complete);
        let sidecar = std::fs::read_to_string(dir.join("cut.gfx-9.json")).unwrap();
        for expected in [
            "\"truncated\":true",
            "\"complete\":false",
            "\"rect_sane\":true",
            "\"kind\":null",
            "\"interpretation\":\"return\"",
        ] {
            assert!(sidecar.contains(expected), "{expected} is not in {sidecar}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_coincidental_signature_in_other_data_is_not_a_movie() {
        const BASE: usize = 0x1_4000_0000;
        // The live capture's first bytes, in the heap data they were found in:
        // the FWS signature, version 1, a 1.7 GB length field, a rectangle
        // whose height runs backwards, and 16-byte records after it.
        let mut memory = vec![
            0x46, 0x57, 0x53, 0x01, 0x17, 0x1c, 0x01, 0x66, 0x49, 0x80, 0x80, 0x80, 0x80, 0x80,
            0x80, 0x80, 0x46, 0x1b, 0x02, 0x8e, 0x00, 0x00, 0x00, 0x00,
        ];
        for step in 0..255 {
            memory.extend_from_slice(&[0x70 | (step & 0x0f), 0xc0, 0xd7, 0x89, 2, 0, 0, 0]);
            memory.extend_from_slice(&[step, 0x1b, 0x22, 0xdc, 0, 0, 0, 0]);
        }
        let read = reader(BASE, &memory);
        // The header says 1.7 GB and its rectangle is not one, so the dump
        // writes nothing, however far it scans.
        assert!(find_movie(&read, BASE, Some(28148), 1 << 20).is_none());
        assert!(find_movie(&read, BASE, None, 0).is_none());
    }

    #[test]
    fn a_movie_file_that_cannot_be_substituted_is_refused() {
        // Unset, empty and blank switches name no file at all.
        for switch in [None, Some(""), Some("   ")] {
            assert_eq!(movie_file(switch), None, "{switch:?}");
        }
        assert_eq!(
            movie_file(Some(" /tmp/icons.gfx ")),
            Some(std::path::PathBuf::from("/tmp/icons.gfx"))
        );
        // Nothing is not a movie, and neither is a file that does not start
        // with a signature this module reads.
        assert_eq!(checked_movie(Vec::new()), Err(Refused::Empty));
        assert_eq!(checked_movie(b"RIFF".to_vec()), Err(Refused::NotMovie));
        assert_eq!(checked_movie(vec![0u8; 4096]), Err(Refused::NotMovie));
        // A signature with no believable length field is a cut file, not a
        // movie whose size the title's buffer could share.
        assert_eq!(
            checked_movie(b"GFX".to_vec()),
            Err(Refused::Length {
                declared: None,
                bytes: 3,
            })
        );
        // A movie the right size is the one this was written for.
        let movie = icon_movie();
        assert_eq!(checked_movie(movie.clone()), Ok(movie.clone()));
        // A file whose header gives another length than its own is refused: the
        // copy would not be the movie the header describes.
        let mut cut = movie.clone();
        let declared = declared_length(&cut);
        cut.truncate(movie.len() - 2);
        assert_eq!(
            checked_movie(cut),
            Err(Refused::Length {
                declared,
                bytes: movie.len() - 2,
            })
        );
        assert_eq!(declared, Some(movie.len()));
        // The recolour the switch asks for leaves the header alone, so a
        // recoloured movie passes the same check the file did.
        let mut recoloured = checked_movie(movie.clone()).unwrap();
        gdk_formats::gfx::recolor_fills(&mut recoloured, [255, 0, 0], 255).unwrap();
        assert_eq!(checked_movie(recoloured.clone()), Ok(recoloured));
    }

    #[test]
    fn the_substitution_copies_the_movie_over_the_answered_bytes() {
        let movie = icon_movie();
        let len = movie.len();
        let name = Some("input_icons.gfx");
        let answer = format!("memory:$0000000283413000,{len},0:str:1");
        assert_eq!(
            plan(name, Some(&answer), &movie),
            Some(Plan {
                address: 0x2_8341_3000,
                bytes: len,
            }),
            "the icon sheet, at its own length"
        );
        // The name carries the sheet whatever the case it is spelled in.
        assert!(plan(Some("INPUT_ICONS.GFX"), Some(&answer), &movie).is_some());
        assert!(plan(Some("platform_xbsx.input_icons"), Some(&answer), &movie).is_some());
        // Every other movie the builder answers for is the title's own.
        for other in ["blip_I6B.dds", "gamepad_icons.gfx", "prompts.gfx2"] {
            assert_eq!(plan(Some(other), Some(&answer), &movie), None, "{other}");
        }
        assert_eq!(plan(None, Some(&answer), &movie), None);
        // A length that is not the movie's is not ours to overwrite, and an
        // answer that names none says nothing about the buffer's size.
        let other = format!("memory:$0000000283413000,{},0:str:1", len + 1);
        assert_eq!(plan(name, Some(&other), &movie), None);
        assert_eq!(plan(name, Some("memory:$0000000283413000"), &movie), None);
        assert_eq!(plan(name, None, &movie), None);
        assert_eq!(plan(name, Some("blip"), &movie), None);
        // Exactly the movie's bytes go over the buffer, and nothing past them:
        // the tail of a longer buffer is the title's.
        let mut buffer = vec![0xaau8; len + 16];
        assert_eq!(overwrite(&mut buffer, &movie), Some(len));
        assert_eq!(&buffer[..len], &movie[..]);
        assert!(buffer[len..].iter().all(|&byte| byte == 0xaa));
        // A buffer of exactly the movie's length takes all of it.
        let mut same = vec![0u8; len];
        assert_eq!(overwrite(&mut same, &movie), Some(len));
        assert_eq!(same, movie);
        // A shorter buffer takes nothing at all.
        let mut short = vec![0x55u8; len - 1];
        assert_eq!(overwrite(&mut short, &movie), None);
        assert!(short.iter().all(|&byte| byte == 0x55));
        // The recolour switch reads as the hook's does.
        for value in ["1", "on", "TRUE", " yes "] {
            assert!(switched_on(Some(value)), "{value}");
        }
        for value in [None, Some(""), Some("0"), Some("off"), Some("2")] {
            assert!(!switched_on(value), "{value:?}");
        }
    }

    #[test]
    fn a_location_strings_address_field_is_rewritten_in_place() {
        // The live form: the store's own location string, sixteen digits and all.
        let before = b"memory:$000000028E903000,28148,0:str:00046(1063841)";
        let mut text = before.to_vec();
        let rewrite = rewrite_address(&mut text, 0x0000_7ff6_1234_5678, 28148)
            .expect("a location string for a movie of that length");
        assert_eq!(
            rewrite,
            Rewrite {
                field: 8..24,
                from: 0x2_8e90_3000,
                to: 0x7ff6_1234_5678,
                len: 28148,
            }
        );
        assert_eq!(&text[..8], b"memory:$", "the scheme is where it was");
        assert_eq!(
            &text[8..24],
            format!("{:016X}", 0x0000_7ff6_1234_5678u64).as_bytes(),
            "the digits are the address, and the same count"
        );
        assert_eq!(
            &text[24..],
            &before[24..],
            "the length field and the tag are byte-identical"
        );
        assert_eq!(text.len(), before.len(), "nothing was added or removed");
        // Exactly those sixteen bytes changed, and only those.
        let changed: Vec<usize> = before
            .iter()
            .zip(&text)
            .enumerate()
            .filter(|(_, (was, is))| was != is)
            .map(|(at, _)| at)
            .collect();
        assert!(!changed.is_empty(), "the address did change");
        assert!(changed.iter().all(|at| (8..24).contains(at)), "{changed:?}");
        // The rewritten text still parses as the same location string.
        assert_eq!(address_field(&text), Some(8..24));
        assert_eq!(location_length(&text), Some(28148));
        // A field written in lower case reads the same and is written back the
        // way the store writes it.
        let mut lower = b"memory:$0000000028e90300,28148,0:x".to_vec();
        assert_eq!(
            rewrite_address(&mut lower, 0x1000, 28148).map(|rewrite| rewrite.from),
            Some(0x28e9_0300)
        );
        // The digits are the address's, the same count: checked in two halves so
        // the literal is not a fingerprint-shaped string.
        assert_eq!(&lower[8..16], b"00000000");
        assert_eq!(&lower[16..24], b"00001000");
    }

    #[test]
    fn a_text_that_is_not_our_location_string_is_left_alone() {
        let live = b"memory:$000000028E903000,28148,0:str:00046(1063841)";
        // Another length is another movie's buffer: the digits would then name
        // bytes that are not the movie the text describes.
        let mut same = live.to_vec();
        assert_eq!(rewrite_address(&mut same, 0x1000, 28149), None);
        assert_eq!(same, live, "nothing was written");
        assert_eq!(rewrite_address(&mut same, 0x1000, 0), None);
        assert_eq!(same, live);
        // A text that names no address at all.
        for text in [
            &b""[..],
            &b"disk:/input_icons.gfx"[..],
            &b"/tmp/input_icons.gfx"[..],
            &b"0x000000028E903000"[..],
            &b"memory:$"[..],
            &b"memory:$,28148,0:x"[..],
            &b"memory:$000000028E903000"[..],
            &b"memory:$000000028E903000,28148"[..],
            &b"client:$000000028E903000,28148,0:x"[..],
        ] {
            let mut copy = text.to_vec();
            assert_eq!(rewrite_address(&mut copy, 0x1000, 28148), None, "{text:?}");
            assert_eq!(copy, text, "{text:?} was written to");
        }
        // A field that is not sixteen hex digits, or not ended by the separator:
        // rewriting it in place would change the number it holds.
        for text in [
            &b"memory:$000000028E90300,28148,0:x"[..],
            &b"memory:$000000028E9030000,28148,0:x"[..],
            &b"memory:$000000028E90300G,28148,0:x"[..],
            &b"memory:$000000028E90300028148,0:x"[..],
            &b"memory:$000000028E903000,28148x,0:x"[..],
            &b"memory:$-000000028E90300,28148,0:x"[..],
        ] {
            let mut copy = text.to_vec();
            assert_eq!(rewrite_address(&mut copy, 0x1000, 28148), None, "{text:?}");
            assert_eq!(copy, text, "{text:?} was written to");
        }
        // The field a text does begin with is still found when it is one, with
        // or without the fields after it.
        assert_eq!(
            address_field(b"memory:$000000028E903000,28148,0:x"),
            Some(8..24)
        );
        // A text that stops right after the digits is not one: a field is only
        // a field when the separator after it says the length comes next.
        assert_eq!(address_field(b"memory:$000000028E903000"), None);
        assert_eq!(address_field(b"memory:$000000028E903000,"), Some(8..24));
        assert_eq!(
            location_length(b"memory:$000000028E903000,28148,0:x"),
            Some(28148)
        );
        assert_eq!(location_length(b"memory:$000000028E903000,"), None);
    }

    #[test]
    fn the_address_the_answer_is_pointed_at_never_moves() {
        let movie = icon_movie();
        let config = MovieConfig::new(movie.clone(), std::path::PathBuf::from("/icons.gfx"), 3, 2);
        // The address is the allocation's own, and asking twice gives the same
        // one: every answer is rewritten to it, so it may not move between them.
        let first = config.address();
        assert_eq!(first, config.bytes.as_ptr() as usize);
        assert_eq!(config.address(), first);
        assert!(first >= 0x1_0000, "{first:#x} is not a user-space address");
        assert_eq!(format!("{first:016X}").len(), ADDRESS_DIGITS);
        assert_eq!(config.bytes, &movie[..]);
        // What was loaded is what the log lines report.
        assert_eq!(config.file, std::path::PathBuf::from("/icons.gfx"));
        assert_eq!(config.recolored, 3);
        assert_eq!(config.labelled, 2, "the icons the labels replaced");
        // Two movies are two allocations, so the second is somewhere else.
        let other = MovieConfig::new(movie.clone(), std::path::PathBuf::from("/other.gfx"), 0, 0);
        assert_ne!(other.address(), first);
        // The digits a rewrite writes are that address, on every call.
        let answer = format!("memory:$000000028E903000,{},0:str:1", movie.len());
        for _ in 0..2 {
            let mut text = answer.clone().into_bytes();
            let rewrite = rewrite_address(&mut text, config.address(), movie.len())
                .expect("a location string for this movie");
            assert_eq!(rewrite.to, first);
            assert_eq!(&text[8..24], format!("{first:016X}").as_bytes());
        }
    }

    /// A square outline for every letter and digit, so a label of any word reads
    /// back: the tests draw with these rather than with the host's fonts, which a
    /// host without GDI does not have.
    fn test_glyphs() -> gdk_formats::font_gdi::Glyphs {
        use gdk_formats::font_gdi::{Contour, Edge, Glyph, Glyphs};
        let mut glyphs = Glyphs::new();
        for character in ('A'..='Z')
            .chain('a'..='z')
            .chain('0'..='9')
            .chain(['?', ' '])
        {
            glyphs.insert(
                character,
                Glyph {
                    contours: vec![Contour {
                        start: [0.0, 0.0],
                        edges: vec![
                            Edge::Line([0.55, 0.0]),
                            Edge::Line([0.55, 0.7]),
                            Edge::Line([0.0, 0.7]),
                            Edge::Line([0.0, 0.0]),
                        ],
                    }],
                    advance_ems: 0.62,
                },
            );
        }
        glyphs
    }

    /// A shape body of `id` whose box is `bounds`: the key cap of that box, so the
    /// movie the tests serve defines the character and declares a box. Nothing here
    /// is what the hook draws; only the box and the id are read back.
    fn icon_shape(id: u16, bounds: [i32; 4]) -> Vec<u8> {
        let mut body = gdk_formats::gfx_write::cap_shape(bounds);
        body[..2].copy_from_slice(&id.to_le_bytes());
        body
    }

    /// A movie of one frame that exports two button prompts as shapes, the way a
    /// sheet of icons does: `Main_Button_30` is character 5 and `Main_Button_31`
    /// is 6, their boxes 1280 and 640 twips square.
    fn button_sheet() -> Vec<u8> {
        let mut table = 2u16.to_le_bytes().to_vec();
        for (id, name) in [(5u16, "icons.Main_Button_30"), (6, "icons.Main_Button_31")] {
            table.extend_from_slice(&id.to_le_bytes());
            table.extend_from_slice(name.as_bytes());
            table.push(0);
        }
        let mut movie = vec![b'F', b'W', b'S', 9, 0, 0, 0, 0, 0x78];
        movie.extend_from_slice(&[0; 8]);
        movie.extend_from_slice(&[0x00, 0x18, 0x01, 0x00]);
        for (id, bounds) in [(5u16, [0, 1280, 0, 1280]), (6, [0, 640, 0, 640])] {
            gdk_formats::gfx_write::push_tag(&mut movie, 32, &icon_shape(id, bounds));
        }
        gdk_formats::gfx_write::push_tag(&mut movie, 76, &table);
        gdk_formats::gfx_write::push_tag(&mut movie, 0, &[]);
        let length = u32::try_from(movie.len()).unwrap();
        movie[4..8].copy_from_slice(&length.to_le_bytes());
        movie
    }

    #[test]
    fn the_labels_switch_reads_icon_text_pairs() {
        for switch in [None, Some(""), Some("   ")] {
            assert!(label_spec(switch).is_empty(), "{switch:?}");
        }
        assert_eq!(
            label_spec(Some("30:Enter,31:Esc,32:Space,33:F")),
            vec![
                (30, "Enter".to_owned()),
                (31, "Esc".to_owned()),
                (32, "Space".to_owned()),
                (33, "F".to_owned())
            ]
        );
        // An entry and its text are trimmed; the case is the caller's, and the font
        // draws capitals either way.
        assert_eq!(
            label_spec(Some(" 30 : enter , 31:ESC ")),
            vec![(30, "enter".to_owned()), (31, "ESC".to_owned())]
        );
        // A repeated icon keeps its last label, where it first stood.
        assert_eq!(
            label_spec(Some("30:Enter,31:Esc,30:F")),
            vec![(30, "F".to_owned()), (31, "Esc".to_owned())]
        );
        // An entry that says nothing is dropped: no separator, no number, no text.
        for switch in [
            "30",
            "thirty:Enter",
            ":Enter",
            "30:",
            "30:   ",
            ",,,",
            "-1:F",
        ] {
            assert!(label_spec(Some(switch)).is_empty(), "{switch:?}");
        }
        // The icon is a decimal number, not a hex one.
        assert!(label_spec(Some("0x10:F")).is_empty());
        // The text is cut at the font's limit, and the icons at the cap.
        assert_eq!(
            label_spec(Some("30:ENTERSPACESHIFT"))[0].1.chars().count(),
            MAX_LABEL_CHARS
        );
        let many: Vec<String> = (0..MAX_LABELLED_ICONS as u32 + 8)
            .map(|icon| format!("{icon}:F"))
            .collect();
        let spec = label_spec(Some(&many.join(",")));
        assert_eq!(spec.len(), MAX_LABELLED_ICONS);
        assert_eq!(spec[0].0, 0, "the icons are in the order they were given");
    }

    #[test]
    fn the_labels_switch_draws_them_over_the_icons_the_movie_exports() {
        let sheet = button_sheet();
        let glyphs = test_glyphs();
        let (labelled, count) = label_icons_with(&sheet, Some("30:Enter,31:Esc"), &glyphs, 1.0)
            .expect("the labels are drawn");
        assert_eq!(count, 2);
        assert_ne!(labelled, sheet, "the movie was rewritten");
        // The movie is still a movie of its own length, exporting the classes the
        // sheet exported.
        let summary = gdk_formats::gfx::summary(&labelled).unwrap();
        assert!(summary.complete);
        assert!(!summary.truncated);
        assert_eq!(
            summary.declared_length,
            Some(u32::try_from(labelled.len()).unwrap())
        );
        assert_eq!(summary.walked, labelled.len());
        assert_eq!(
            summary.classes,
            gdk_formats::gfx::summary(&sheet).unwrap().classes
        );
        // Each icon keeps the box it declared, and each label is one solid fill the
        // recolour finds: two labels, two colours.
        let characters = gdk_formats::gfx::characters(&labelled).unwrap();
        let bounds = |id: u16| {
            characters
                .iter()
                .find(|character| character.id == id)
                .and_then(|character| character.bounds)
        };
        // Each label declares the box its own pixels occupy: the one size every key of
        // an icon is drawn at, centred in the icon's slot, and a word's key wider than
        // the box rather than smaller.
        let mut heights: Vec<(u16, i32)> = Vec::new();
        for (id, icon) in [(5u16, [0, 1280, 0, 1280]), (6, [0, 640, 0, 640])] {
            let label = bounds(id).expect("the label's bounds");
            assert!(
                label[1] > label[0] && label[3] > label[2],
                "{id}: {label:?}"
            );
            for ((low, high), (icon_low, icon_high)) in [
                ((label[0], label[1]), (icon[0], icon[1])),
                ((label[2], label[3]), (icon[2], icon[3])),
            ] {
                let centre = (low + high) / 2;
                let wanted = (icon_low + icon_high) / 2;
                assert!(
                    (centre - wanted).abs() <= 16,
                    "{id}: {label:?} is not centred in {icon:?}"
                );
            }
            heights.push((id, label[3] - label[2]));
        }
        // Each icon's key is as tall as that icon's box allows - one size for every
        // label of the icon, not one for the whole sheet - and the wider word's key is
        // drawn past its icon's box.
        for (id, height) in &heights {
            assert!(*height > 0, "{id}");
        }
        assert!(bounds(5).expect("the label")[1] > 1280, "Enter's key is wide");
        let mut recoloured = labelled.clone();
        assert_eq!(
            gdk_formats::gfx::recolor_fills(&mut recoloured, [0, 255, 0], 255),
            Ok(4),
            "a white cap and a black label per icon"
        );
        // A switch naming no label, an icon the sheet does not export, and a movie
        // that is not one are all nothing to do.
        for switch in [
            None,
            Some(""),
            Some("40:Enter"),
            Some("four:Enter"),
            Some(",,"),
        ] {
            assert!(
                label_icons_with(&sheet, switch, &glyphs, 1.0).is_none(),
                "{switch:?}"
            );
        }
        assert!(label_icons_with(b"not a movie", Some("30:Enter"), &glyphs, 1.0).is_none());
        assert!(label_icons_with(&[], Some("30:Enter"), &glyphs, 1.0).is_none());
        // Labelling one icon leaves the other the tag it was.
        let (one, count) =
            label_icons_with(&sheet, Some("30:Enter"), &glyphs, 1.0).expect("one label");
        assert_eq!(count, 1);
        let before = gdk_formats::gfx_write::parse_tags(&sheet).unwrap();
        let after = gdk_formats::gfx_write::parse_tags(&one).unwrap();
        assert_eq!(after.tags.len(), before.tags.len());
        let changed = before
            .tags
            .iter()
            .zip(&after.tags)
            .filter(|(was, is)| was != is)
            .count();
        assert_eq!(changed, 1, "one icon, one tag");
        // The recolour and the labels compose: a recoloured then labelled movie is
        // a movie, and so is the other way round.
        let mut recoloured_sheet = sheet.clone();
        assert_eq!(
            gdk_formats::gfx::recolor_fills(&mut recoloured_sheet, [255, 0, 0], 255),
            Ok(2)
        );
        let (both, count) =
            label_icons_with(&recoloured_sheet, Some("30:Enter"), &glyphs, 1.0).expect("a label");
        assert_eq!(count, 1);
        assert!(gdk_formats::gfx::summary(&both).unwrap().complete);
    }

    #[test]
    fn the_label_debug_switch_reads_as_a_switch() {
        for value in ["1", "on", "TRUE", " yes "] {
            assert!(label_debug(Some(value)), "{value}");
        }
        for value in [None, Some(""), Some("0"), Some("off"), Some("2")] {
            assert!(!label_debug(value), "{value:?}");
        }
    }

    #[test]
    fn a_labelled_icon_reports_what_it_drew() {
        let sheet = button_sheet();
        let glyphs = test_glyphs();
        let plan = gdk_formats::gfx_write::label_plan(
            &sheet,
            &[(30, "Enter")],
            &gdk_formats::gfx_write::LabelStyle::new(&glyphs),
        )
        .expect("a plan");
        let done = &plan.replacements[0];
        // The numbers a debug line prints: how big the label was drawn, and how
        // much of it there is.
        assert!(done.scale > 0.0, "{}", done.scale);
        assert!(done.contours > 0 && done.points >= done.contours);
        let icon = done.bounds.expect("the icon's box");
        let drawn = done.drawn;
        // One size for every key: the text's height is what the icon's box has room for
        // and its centre is the icon's, while a word is wider than the box rather than
        // smaller - which the plan reports with the twips it needs.
        assert!(
            drawn[2] >= icon[2] && drawn[3] <= icon[3],
            "{drawn:?} is not inside {icon:?}"
        );
        assert!(
            ((drawn[0] + drawn[1]) / 2 - (icon[0] + icon[1]) / 2).abs() <= 16,
            "{drawn:?} is not centred on {icon:?}"
        );
        assert!(drawn[1] > drawn[0] && drawn[3] > drawn[2], "{drawn:?}");
        assert_eq!(plan.over.len(), 1, "{:?}", plan.over);
        assert_eq!(plan.over[0].0, 30);
        assert!(plan.skipped.is_empty());
    }

    /// A `[prompts]` section as `macbox.toml` writes one.
    fn keymap_prompts() -> gdk_core::config::PromptsConfig {
        gdk_core::config::PromptsConfig {
            movie: Some(std::path::PathBuf::from("/tmp/from-file.gfx")),
            clamp: true,
            icons: vec![
                gdk_core::config::PromptIcon {
                    icon: 30,
                    text: "Enter".to_owned(),
                },
                gdk_core::config::PromptIcon {
                    icon: 31,
                    text: "Esc".to_owned(),
                },
            ],
        }
    }

    #[test]
    fn the_file_names_a_movie_and_the_switch_wins() {
        let file = keymap_prompts();
        // The file's movie when the variable is unset...
        assert_eq!(
            movie_from(None, Some(&file)),
            Some(std::path::PathBuf::from("/tmp/from-file.gfx"))
        );
        // ...and the variable's when it is set, whatever the file says.
        assert_eq!(
            movie_from(Some(" /tmp/from-switch.gfx "), Some(&file)),
            Some(std::path::PathBuf::from("/tmp/from-switch.gfx"))
        );
        // A variable that is set to nothing means nothing, not "use the file".
        assert_eq!(movie_from(Some(""), Some(&file)), None);
        assert_eq!(movie_from(Some("   "), Some(&file)), None);
        // No file and no variable names no movie.
        assert_eq!(movie_from(None, None), None);
        assert_eq!(
            movie_from(None, Some(&gdk_core::config::PromptsConfig::default())),
            None
        );
    }

    #[test]
    fn the_file_names_the_labels_and_the_switch_wins() {
        let file = keymap_prompts();
        assert_eq!(
            labels_from(None, Some(&file)),
            vec![(30, "Enter".to_owned()), (31, "Esc".to_owned())]
        );
        // The variable replaces the table as a whole, not one icon of it.
        assert_eq!(
            labels_from(Some("4:W,5:A"), Some(&file)),
            vec![(4, "W".to_owned()), (5, "A".to_owned())]
        );
        assert!(
            labels_from(Some(""), Some(&file)).is_empty(),
            "a variable that is set to nothing draws nothing"
        );
        assert!(labels_from(None, None).is_empty());
        assert!(labels_from(None, Some(&Default::default())).is_empty());
        // The file's labels are cut and counted like the variable's.
        let many = gdk_core::config::PromptsConfig {
            icons: (0..MAX_LABELLED_ICONS as u32 + 8)
                .map(|icon| gdk_core::config::PromptIcon {
                    icon,
                    text: "F".to_owned(),
                })
                .collect(),
            ..Default::default()
        };
        let labels = labels_from(None, Some(&many));
        assert_eq!(labels.len(), MAX_LABELLED_ICONS);
        assert_eq!(labels[0].0, 0, "the icons are in the order they were given");
        let awkward = gdk_core::config::PromptsConfig {
            icons: vec![
                gdk_core::config::PromptIcon {
                    icon: 30,
                    text: "  Enter  ".to_owned(),
                },
                gdk_core::config::PromptIcon {
                    icon: 30,
                    text: "F".to_owned(),
                },
                gdk_core::config::PromptIcon {
                    icon: 31,
                    text: "   ".to_owned(),
                },
            ],
            ..Default::default()
        };
        // Trimmed, a repeated icon keeps its last label where it first stood,
        // and an empty text says nothing.
        assert_eq!(
            labels_from(None, Some(&awkward)),
            vec![(30, "F".to_owned())]
        );
        let long = gdk_core::config::PromptsConfig {
            icons: vec![gdk_core::config::PromptIcon {
                icon: 30,
                text: "ENTERSPACESHIFT".to_owned(),
            }],
            ..Default::default()
        };
        assert_eq!(
            labels_from(None, Some(&long))[0].1.chars().count(),
            MAX_LABEL_CHARS
        );
    }

    #[test]
    fn the_file_says_whether_a_cap_is_clamped_and_the_switch_wins() {
        let file = keymap_prompts();
        assert!(clamp_from(None, Some(&file)), "the file asks for the clamp");
        assert!(
            !clamp_from(Some("0"), Some(&file)),
            "the variable wins even when it says off"
        );
        assert!(clamp_from(Some("1"), None));
        assert!(!clamp_from(None, None));
        assert!(!clamp_from(
            None,
            Some(&gdk_core::config::PromptsConfig::default())
        ));
    }

    /// The section `run` installs is the one the hook reads back, and the
    /// variables still override it. The section installed here labels no icon
    /// and clamps nothing, so the tests that draw beside this one see the same
    /// movie they saw before.
    #[test]
    fn the_installed_section_is_what_the_hook_reads() {
        static INSTALL: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _lock = INSTALL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        struct Installed;
        impl Drop for Installed {
            fn drop(&mut self) {
                clear_config();
            }
        }
        let _installed = Installed;
        assert!(configured().is_none(), "nothing is installed to start with");
        use_config(&gdk_core::config::PromptsConfig {
            movie: Some(std::path::PathBuf::from("/tmp/from-file.gfx")),
            ..Default::default()
        });
        let installed = configured().expect("the section is installed");
        assert_eq!(
            installed.movie.as_deref(),
            Some(std::path::Path::new("/tmp/from-file.gfx"))
        );
        // The hook's own reader sees it, and the variable would still win.
        assert_eq!(
            movie_file(None),
            Some(std::path::PathBuf::from("/tmp/from-file.gfx"))
        );
        assert_eq!(
            movie_file(Some("/tmp/from-switch.gfx")),
            Some(std::path::PathBuf::from("/tmp/from-switch.gfx"))
        );
        assert!(label_spec(None).is_empty(), "the section labels no icon");
        clear_config();
        assert!(configured().is_none(), "the section can be dropped");
    }
}
