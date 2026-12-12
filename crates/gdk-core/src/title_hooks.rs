//! Data-driven runtime title hook profile schema (`MACBOX_TITLE_HOOKS`).

use std::collections::BTreeMap;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct HookSite {
    pub rva: usize,
    pub entry: Vec<u8>,
    #[serde(default)]
    pub rip_relative: Vec<usize>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UiPoolPatch {
    pub rva: u32,
    pub stock: Vec<u8>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FieldPatch {
    #[serde(default)]
    pub name: String,
    pub offset: usize,
    #[serde(default)]
    pub bool_val: Option<bool>,
    #[serde(default)]
    pub u32_val: Option<u32>,
    #[serde(default)]
    pub i32_val: Option<i32>,
    #[serde(default)]
    pub f32_val: Option<f32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PresetConfig {
    #[serde(default)]
    pub output_resolution: Option<[u32; 2]>,
    #[serde(default)]
    pub upscaler_scale: Option<String>,
    #[serde(default)]
    pub frame_rate: Option<u32>,
    #[serde(default)]
    pub texture_drop: Option<u32>,
    #[serde(default)]
    pub lod_scale: Option<f32>,
    #[serde(default)]
    pub fields: Vec<FieldPatch>,
}

/// An 8-byte pointer slot in a non-executable section of the image holding
/// the address of `expect`, an RVA of code: the pointer the UI runtime calls
/// to learn where a movie lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct PointerSlot {
    pub rva: usize,
    pub expect: usize,
}

/// A code entry identified by its first bytes, checked before anything is
/// read through or placed at it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EntrySite {
    pub rva: usize,
    pub expect: Vec<u8>,
}

/// The button-prompt icon hook's sites (`[prompts]`), empty when the profile
/// does not know the build's prompts.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PromptsConfig {
    /// The pointer slot the UI runtime takes every movie's address from:
    /// swapped for ours, which answers as the title would (opt-in only).
    #[serde(default)]
    pub movie_slot: Option<PointerSlot>,
    /// The UI runtime's class lookup: verified here, and where the icon
    /// redraw will place its detour later.
    #[serde(default)]
    pub class_lookup: Option<EntrySite>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TitleHooksFile {
    pub blake3: String,
    #[serde(default)]
    pub default_preset: Option<String>,
    #[serde(default = "default_block_size")]
    pub settings_block_size: usize,
    #[serde(default)]
    pub output_size_offsets: Option<[usize; 2]>,
    #[serde(default)]
    pub legacy_ui_offsets: Option<[usize; 3]>,
    #[serde(default)]
    pub ui_pool_series_s: Option<UiPoolPatch>,
    #[serde(default)]
    pub ui_pool_series_x: Option<UiPoolPatch>,
    #[serde(default)]
    pub lod_scale_rva: Option<usize>,
    #[serde(default)]
    pub lod_scale_field_offset: Option<usize>,
    #[serde(default)]
    pub frame_rate_field_offsets: Vec<usize>,
    #[serde(default)]
    pub upscaler_pick_mode: Option<HookSite>,
    #[serde(default)]
    pub upscaler_caps_rva: Option<usize>,
    #[serde(default)]
    pub upscaler_render_size: Option<HookSite>,
    #[serde(default)]
    pub settings_apply: Option<HookSite>,
    #[serde(default)]
    pub settings_needs_update: Option<HookSite>,
    #[serde(default)]
    pub stream_band: Option<HookSite>,
    /// Button-prompt icon sites; read by `MACBOX_PROMPTS_HOOK` only.
    #[serde(default)]
    pub prompts: Option<PromptsConfig>,
    #[serde(default)]
    pub presets: BTreeMap<String, PresetConfig>,
    /// The read-only UI-state probe groups (`apps/gdk-run/src/ui_state.rs`).
    #[serde(default)]
    pub ui_state: UiStateSwitches,
}

fn default_block_size() -> usize {
    0x6F8
}

/// Which read-only UI-state probe groups `apps/gdk-run/src/ui_state.rs` may
/// read (the `[ui_state]` section): a group that is off is never read, and one
/// that is on still needs the switches (`MACBOX_UI_STATE_LOG`,
/// `MACBOX_INPUT_CONTEXT`) before a single byte is touched.
#[derive(Debug, Clone, Deserialize)]
pub struct UiStateSwitches {
    #[serde(default = "on")]
    pub wheel: bool,
    #[serde(default = "on")]
    pub shop: bool,
    #[serde(default = "on")]
    pub pause: bool,
    #[serde(default = "on")]
    pub cutscene: bool,
    #[serde(default = "on")]
    pub in_vehicle: bool,
}

fn on() -> bool {
    true
}

impl Default for UiStateSwitches {
    fn default() -> Self {
        UiStateSwitches {
            wheel: on(),
            shop: on(),
            pause: on(),
            cutscene: on(),
            in_vehicle: on(),
        }
    }
}

impl TitleHooksFile {
    pub fn parse_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::TitleHooksFile;

    /// The two opt-in sections belong to one profile and one parser: 3a's
    /// `[ui_state]` and 4a's `[prompts]` must be readable together, and each
    /// must stay optional on its own.
    #[test]
    fn both_opt_in_sections_parse_together() {
        let text = r#"
blake3 = "ab"

[prompts]
class_lookup = { rva = 0x1000, expect = [0x48, 0x89] }

[prompts.movie_slot]
rva = 0x2000
expect = 0x3000

[ui_state]
cutscene = false
in_vehicle = false
"#;
        let doc = TitleHooksFile::parse_toml(text).expect("a profile with both sections");
        let prompts = doc.prompts.as_ref().expect("the prompts section");
        assert_eq!(prompts.class_lookup.as_ref().expect("class_lookup").rva, 0x1000);
        assert_eq!(prompts.movie_slot.as_ref().expect("movie_slot").rva, 0x2000);
        assert!(!doc.ui_state.cutscene);
        assert!(!doc.ui_state.in_vehicle);
        assert!(doc.ui_state.wheel, "the groups the section does not name stay on");
    }

    #[test]
    fn each_section_is_optional_on_its_own() {
        let ui_only = TitleHooksFile::parse_toml("blake3 = \"ab\"\n\n[ui_state]\nshop = false\n")
            .expect("a ui_state-only profile");
        assert!(ui_only.prompts.is_none());
        assert!(!ui_only.ui_state.shop);
        let prompts_only = TitleHooksFile::parse_toml(
            "blake3 = \"ab\"\n\n[prompts.movie_slot]\nrva = 0x10\nexpect = 0x20\n",
        )
        .expect("a prompts-only profile");
        assert!(prompts_only.prompts.is_some());
        assert!(prompts_only.ui_state.pause, "the groups default to on");
    }
}
