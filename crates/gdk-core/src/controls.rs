//! Unified 1:1 key/mouse-to-action controls and prompt label derivation.
//!
//! One declarative table ([`CONTROLS`]) drives:
//! 1. User configuration (`[controls]` in `macbox.toml`, e.g. `enter_vehicle = "F"`),
//! 2. Runtime input mapping in `gdk-hle` (`gameinput.rs`),
//! 3. In-game prompt icon labels in `gdk-run` (`prompts_hook.rs`).

use std::collections::BTreeMap;

use serde::Deserialize;

/// A keyboard or mouse input source that can be bound to an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputCode {
    /// Windows virtual-key code (`VK_*`).
    Key(u8),
    /// Left mouse button (`LMB`).
    MouseLeft,
    /// Right mouse button (`RMB`).
    MouseRight,
    /// Middle mouse button (`MMB`).
    MouseMiddle,
    /// Mouse wheel scroll up.
    MouseWheelUp,
    /// Mouse wheel scroll down.
    MouseWheelDown,
}

/// Gameplay context in which a binding applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Context {
    Any,
    OnFoot,
    InVehicle,
    Menu,
}

/// Internal Xbox gamepad target emitted to the title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PadTarget {
    Menu,
    View,
    A,
    B,
    X,
    Y,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
    LeftShoulder,
    RightShoulder,
    LeftStick,
    RightStick,
    LeftTrigger,
    RightTrigger,
    LeftStickUp,
    LeftStickDown,
    LeftStickLeft,
    LeftStickRight,
    RightStickUp,
    RightStickDown,
    RightStickLeft,
    RightStickRight,
    WalkModifier,
}

/// Declarative metadata for one semantic in-game action.
#[derive(Debug, Clone, Copy)]
pub struct ControlMeta {
    pub action: &'static str,
    pub description: &'static str,
    pub target: PadTarget,
    pub context: Context,
    pub default_keys: &'static [&'static str],
}

/// Single source of truth for all configurable 1:1 actions (GTA V PC-style defaults).
pub const CONTROLS: &[ControlMeta] = &[
    // --- Vehicle ---
    ControlMeta {
        action: "enter_vehicle",
        description: "Enter or exit a vehicle",
        target: PadTarget::Y,
        context: Context::Any,
        default_keys: &["F"],
    },
    ControlMeta {
        action: "vehicle_accelerate",
        description: "Engage vehicle engine / accelerate (gas)",
        target: PadTarget::RightTrigger,
        context: Context::InVehicle,
        default_keys: &["W"],
    },
    ControlMeta {
        action: "vehicle_brake",
        description: "Vehicle brake / reverse",
        target: PadTarget::LeftTrigger,
        context: Context::InVehicle,
        default_keys: &["S"],
    },
    ControlMeta {
        action: "vehicle_steer_left",
        description: "Steer vehicle left",
        target: PadTarget::LeftStickLeft,
        context: Context::InVehicle,
        default_keys: &["A"],
    },
    ControlMeta {
        action: "vehicle_steer_right",
        description: "Steer vehicle right",
        target: PadTarget::LeftStickRight,
        context: Context::InVehicle,
        default_keys: &["D"],
    },
    ControlMeta {
        action: "handbrake",
        description: "Vehicle handbrake",
        target: PadTarget::A,
        context: Context::InVehicle,
        default_keys: &["Space"],
    },
    ControlMeta {
        action: "horn",
        description: "Vehicle horn (L3)",
        target: PadTarget::LeftStick,
        context: Context::InVehicle,
        default_keys: &["E"],
    },
    ControlMeta {
        action: "headlights",
        description: "Toggle vehicle headlights (D-Pad Right)",
        target: PadTarget::DPadRight,
        context: Context::InVehicle,
        default_keys: &["H"],
    },
    // --- On-foot movement & combat ---
    ControlMeta {
        action: "move_forward",
        description: "Move forward / map up",
        target: PadTarget::LeftStickUp,
        context: Context::Any,
        default_keys: &["W"],
    },
    ControlMeta {
        action: "move_backward",
        description: "Move backward / map down",
        target: PadTarget::LeftStickDown,
        context: Context::Any,
        default_keys: &["S"],
    },
    ControlMeta {
        action: "move_left",
        description: "Move left / map left",
        target: PadTarget::LeftStickLeft,
        context: Context::Any,
        default_keys: &["A"],
    },
    ControlMeta {
        action: "move_right",
        description: "Move right / map right",
        target: PadTarget::LeftStickRight,
        context: Context::Any,
        default_keys: &["D"],
    },
    ControlMeta {
        action: "walk",
        description: "Walk slowly modifier",
        target: PadTarget::WalkModifier,
        context: Context::Any,
        default_keys: &["AltLeft"],
    },
    ControlMeta {
        action: "sprint",
        description: "Sprint on foot / reset camera in photo mode (L3)",
        target: PadTarget::LeftStick,
        context: Context::Any,
        default_keys: &["ShiftLeft", "ShiftRight"],
    },
    ControlMeta {
        action: "jump",
        description: "Jump / climb (A)",
        target: PadTarget::A,
        context: Context::Any,
        default_keys: &["Space"],
    },
    ControlMeta {
        action: "melee",
        description: "Melee attack / X in menus (X)",
        target: PadTarget::X,
        context: Context::Any,
        default_keys: &["X"],
    },
    ControlMeta {
        action: "reload",
        description: "Reload weapon (B)",
        target: PadTarget::B,
        context: Context::Any,
        default_keys: &["R"],
    },
    ControlMeta {
        action: "crouch",
        description: "Crouch / stealth (B)",
        target: PadTarget::B,
        context: Context::Any,
        default_keys: &["ControlLeft", "C"],
    },
    ControlMeta {
        action: "cover",
        description: "Take cover (RB)",
        target: PadTarget::RightShoulder,
        context: Context::Any,
        default_keys: &["Q"],
    },
    ControlMeta {
        action: "shoot",
        description: "Fire weapon / zoom in photo mode (RT)",
        target: PadTarget::RightTrigger,
        context: Context::Any,
        default_keys: &["MouseLeft"],
    },
    ControlMeta {
        action: "aim",
        description: "Aim weapon / zoom out photo mode (LT)",
        target: PadTarget::LeftTrigger,
        context: Context::Any,
        default_keys: &["MouseRight"],
    },
    // --- General & Menu ---
    ControlMeta {
        action: "interact",
        description: "Context interact (D-Pad Right)",
        target: PadTarget::DPadRight,
        context: Context::Any,
        default_keys: &["E"],
    },
    ControlMeta {
        action: "weapon_wheel",
        description: "Open weapon / item wheel (LB)",
        target: PadTarget::LeftShoulder,
        context: Context::Any,
        default_keys: &["Tab"],
    },
    ControlMeta {
        action: "look_behind",
        description: "Look behind (R3)",
        target: PadTarget::RightStick,
        context: Context::Any,
        default_keys: &["Z", "MouseMiddle"],
    },
    ControlMeta {
        action: "camera",
        description: "Switch camera view (View)",
        target: PadTarget::View,
        context: Context::Any,
        default_keys: &["V"],
    },
    ControlMeta {
        action: "pause",
        description: "Pause / menu (Menu)",
        target: PadTarget::Menu,
        context: Context::Any,
        default_keys: &["Escape", "P"],
    },
    ControlMeta {
        action: "confirm",
        description: "Confirm in menus (A)",
        target: PadTarget::A,
        context: Context::Any,
        default_keys: &["Enter"],
    },
    ControlMeta {
        action: "cancel",
        description: "Cancel / back in menus (B)",
        target: PadTarget::B,
        context: Context::Any,
        default_keys: &["Backspace", "R"],
    },
    ControlMeta {
        action: "menu_prev_tab",
        description: "Previous tab in menus (LB)",
        target: PadTarget::LeftShoulder,
        context: Context::Menu,
        default_keys: &["Q"],
    },
    ControlMeta {
        action: "menu_next_tab",
        description: "Next tab in menus (RB)",
        target: PadTarget::RightShoulder,
        context: Context::Menu,
        default_keys: &["E"],
    },
    ControlMeta {
        action: "dpad_up",
        description: "D-Pad up",
        target: PadTarget::DPadUp,
        context: Context::Any,
        default_keys: &["Up"],
    },
    ControlMeta {
        action: "dpad_down",
        description: "D-Pad down",
        target: PadTarget::DPadDown,
        context: Context::Any,
        default_keys: &["Down"],
    },
    ControlMeta {
        action: "dpad_left",
        description: "D-Pad left",
        target: PadTarget::DPadLeft,
        context: Context::Any,
        default_keys: &["Left"],
    },
    ControlMeta {
        action: "dpad_right",
        description: "D-Pad right",
        target: PadTarget::DPadRight,
        context: Context::Any,
        default_keys: &["Right"],
    },
    ControlMeta {
        action: "camera_up",
        description: "Look / camera up (keyboard)",
        target: PadTarget::RightStickUp,
        context: Context::Any,
        default_keys: &["I"],
    },
    ControlMeta {
        action: "camera_down",
        description: "Look / camera down (keyboard)",
        target: PadTarget::RightStickDown,
        context: Context::Any,
        default_keys: &["K"],
    },
    ControlMeta {
        action: "camera_left",
        description: "Look / camera left (keyboard)",
        target: PadTarget::RightStickLeft,
        context: Context::Any,
        default_keys: &["J"],
    },
    ControlMeta {
        action: "camera_right",
        description: "Look / camera right (keyboard)",
        target: PadTarget::RightStickRight,
        context: Context::Any,
        default_keys: &["L"],
    },
    ControlMeta {
        action: "wheel_prev",
        description: "Previous weapon / radio (scroll up)",
        target: PadTarget::LeftShoulder,
        context: Context::Any,
        default_keys: &["MouseWheelUp"],
    },
    ControlMeta {
        action: "wheel_next",
        description: "Next weapon / radio (scroll down)",
        target: PadTarget::RightShoulder,
        context: Context::Any,
        default_keys: &["MouseWheelDown"],
    },
];

/// A single key name or a list of key names in TOML (`"F"` or `["F", "E"]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum KeySpec {
    One(String),
    Many(Vec<String>),
}

impl KeySpec {
    #[must_use]
    pub fn as_slice(&self) -> Vec<&str> {
        match self {
            Self::One(s) => vec![s.as_str()],
            Self::Many(v) => v.iter().map(String::as_str).collect(),
        }
    }
}

/// `[controls]` section in `macbox.toml`: direct 1:1 `action = "Key"` (or `["Key1", "Key2"]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ControlsConfig {
    #[serde(flatten)]
    pub bindings: BTreeMap<String, KeySpec>,
}

impl ControlsConfig {
    /// Validates every configured action name and key name against [`CONTROLS`].
    pub fn validate(&self, file: &std::path::Path) -> anyhow::Result<()> {
        for (action, spec) in &self.bindings {
            if find_control(action).is_none() {
                anyhow::bail!(
                    "{}: [controls] unknown action {:?}",
                    file.display(),
                    action
                );
            }
            for key in spec.as_slice() {
                let trimmed = key.trim();
                if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
                    continue;
                }
                if parse_input_code(trimmed).is_none() {
                    anyhow::bail!(
                        "{}: [controls] {} = {:?} is not a known key or mouse input",
                        file.display(),
                        action,
                        key
                    );
                }
            }
        }
        Ok(())
    }

    /// Resolves `[controls]` on top of [`CONTROLS`] defaults.
    #[must_use]
    pub fn resolve(&self) -> ResolvedControls {
        let mut entries = Vec::with_capacity(CONTROLS.len());
        for meta in CONTROLS {
            let keys = match self.bindings.get(meta.action) {
                Some(spec) => spec
                    .as_slice()
                    .into_iter()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
                    .filter_map(parse_input_code)
                    .collect(),
                None => meta
                    .default_keys
                    .iter()
                    .filter_map(|s| parse_input_code(s))
                    .collect(),
            };
            entries.push(ResolvedBinding { meta, keys });
        }
        ResolvedControls { entries }
    }
}

/// One resolved action and its active input codes.
#[derive(Debug, Clone)]
pub struct ResolvedBinding {
    pub meta: &'static ControlMeta,
    pub keys: Vec<InputCode>,
}

/// Complete resolved control table shared by input execution and prompt rendering.
#[derive(Debug, Clone)]
pub struct ResolvedControls {
    pub entries: Vec<ResolvedBinding>,
}

impl Default for ResolvedControls {
    fn default() -> Self {
        ControlsConfig::default().resolve()
    }
}

impl ResolvedControls {
    /// Returns the resolved keys for `action`.
    #[must_use]
    pub fn keys_for(&self, action: &str) -> &[InputCode] {
        self.entries
            .iter()
            .find(|e| e.meta.action == action)
            .map_or(&[], |e| e.keys.as_slice())
    }

    /// Returns whether `binding` is active in `ctx`.
    ///
    /// When `ctx == Context::Any` (no live context detector), `OnFoot`, `Menu`,
    /// and `Any` bindings are active, while `InVehicle` overrides stay gated
    /// until `ctx == Context::InVehicle`.
    #[must_use]
    pub fn is_active(binding_ctx: Context, current_ctx: Context) -> bool {
        match (binding_ctx, current_ctx) {
            (Context::Any, _) => true,
            (c, cur) if c == cur => true,
            (Context::OnFoot | Context::Menu, Context::Any) => true,
            _ => false,
        }
    }

    /// Derives `(icon_id, label)` pairs for `input_icons.gfx` (`Main_Button_<n>`)
    /// directly from the resolved bindings.
    #[must_use]
    pub fn prompt_labels(&self) -> Vec<(u32, String)> {
        const ICON_ACTIONS: &[(u32, &[&str])] = &[
            (4, &["dpad_up"]),
            (5, &["dpad_down"]),
            (6, &["dpad_left"]),
            (7, &["dpad_right"]),
            (8, &["dpad_up"]),
            (9, &["dpad_right"]),
            (10, &["dpad_up"]),
            (11, &["dpad_right"]),
            (12, &["move_forward", "vehicle_accelerate"]),
            (13, &["move_backward", "vehicle_brake"]),
            (14, &["move_left", "vehicle_steer_left"]),
            (15, &["move_right", "vehicle_steer_right"]),
            (16, &["sprint", "horn"]),
            (17, &["move_forward", "vehicle_accelerate"]),
            (18, &["move_forward", "vehicle_accelerate"]),
            (19, &["move_left", "vehicle_steer_left"]),
            (20, &["move_forward", "vehicle_accelerate"]),
            (21, &["camera_up"]),
            (22, &["camera_down"]),
            (23, &["camera_left"]),
            (24, &["camera_right"]),
            (25, &["look_behind"]),
            (26, &["camera_up"]),
            (27, &["camera_up"]),
            (28, &["camera_left"]),
            (29, &["camera_up"]),
            (30, &["confirm", "jump", "handbrake"]),
            (31, &["reload", "crouch", "cancel"]),
            (32, &["melee"]),
            (33, &["enter_vehicle"]),
            (34, &["weapon_wheel"]),
            (35, &["aim", "vehicle_brake"]),
            (36, &["cover"]),
            (37, &["shoot", "vehicle_accelerate"]),
            (38, &["pause"]),
            (39, &["camera"]),
            (58, &["sprint", "horn"]),
            (59, &["look_behind"]),
        ];

        ICON_ACTIONS
            .iter()
            .filter_map(|&(icon, actions)| {
                let label = actions
                    .iter()
                    .flat_map(|act| self.keys_for(act).iter().copied())
                    .find_map(input_code_label)?;
                Some((icon, label))
            })
            .collect()
    }
}

/// Finds a [`ControlMeta`] by canonical action name.
#[must_use]
pub fn find_control(action: &str) -> Option<&'static ControlMeta> {
    CONTROLS.iter().find(|c| c.action == action)
}

/// Parses a human-readable key or mouse input name into an [`InputCode`].
#[must_use]
pub fn parse_input_code(name: &str) -> Option<InputCode> {
    let s = name.trim();
    if s.is_empty() {
        return None;
    }
    if s.len() == 1 {
        let b = s.as_bytes()[0];
        if b.is_ascii_alphanumeric() {
            return Some(InputCode::Key(b.to_ascii_uppercase()));
        }
    }
    let lower = s.to_ascii_lowercase();
    Some(match lower.as_str() {
        "mouseleft" | "lmb" | "mouse1" => InputCode::MouseLeft,
        "mouseright" | "rmb" | "mouse2" => InputCode::MouseRight,
        "mousemiddle" | "mmb" | "mouse3" => InputCode::MouseMiddle,
        "mousewheelup" | "wheelup" | "scrollup" => InputCode::MouseWheelUp,
        "mousewheeldown" | "wheeldown" | "scrolldown" => InputCode::MouseWheelDown,
        "enter" | "return" => InputCode::Key(0x0D),
        "esc" | "escape" => InputCode::Key(0x1B),
        "space" | "spacebar" => InputCode::Key(0x20),
        "tab" => InputCode::Key(0x09),
        "backspace" | "back" => InputCode::Key(0x08),
        "capslock" | "caps" => InputCode::Key(0x14),
        "shift" | "shiftleft" | "lshift" => InputCode::Key(0xA0),
        "shiftright" | "rshift" => InputCode::Key(0xA1),
        "ctrl" | "control" | "controlleft" | "lctrl" => InputCode::Key(0xA2),
        "controlright" | "rctrl" => InputCode::Key(0xA3),
        "alt" | "altleft" | "lalt" => InputCode::Key(0xA4),
        "altright" | "ralt" => InputCode::Key(0xA5),
        "up" | "arrowup" => InputCode::Key(0x26),
        "down" | "arrowdown" => InputCode::Key(0x28),
        "left" | "arrowleft" => InputCode::Key(0x25),
        "right" | "arrowright" => InputCode::Key(0x27),
        "insert" | "ins" => InputCode::Key(0x2D),
        "delete" | "del" => InputCode::Key(0x2E),
        "home" => InputCode::Key(0x24),
        "end" => InputCode::Key(0x23),
        "pageup" | "pgup" => InputCode::Key(0x21),
        "pagedown" | "pgdn" => InputCode::Key(0x22),
        "f1" => InputCode::Key(0x70),
        "f2" => InputCode::Key(0x71),
        "f3" => InputCode::Key(0x72),
        "f4" => InputCode::Key(0x73),
        "f5" => InputCode::Key(0x74),
        "f6" => InputCode::Key(0x75),
        "f7" => InputCode::Key(0x76),
        "f8" => InputCode::Key(0x77),
        "f9" => InputCode::Key(0x78),
        "f10" => InputCode::Key(0x79),
        "f11" => InputCode::Key(0x7A),
        "f12" => InputCode::Key(0x7B),
        _ => return None,
    })
}

/// Returns the vector-font / key-cap label for `code`.
#[must_use]
pub fn input_code_label(code: InputCode) -> Option<String> {
    Some(match code {
        InputCode::MouseLeft => "\u{e001}".to_owned(),
        InputCode::MouseRight => "\u{e002}".to_owned(),
        InputCode::MouseMiddle => "MMB".to_owned(),
        InputCode::MouseWheelUp => "WHL\u{2191}".to_owned(),
        InputCode::MouseWheelDown => "WHL\u{2193}".to_owned(),
        InputCode::Key(0x0D) => "\u{21b5}".to_owned(),
        InputCode::Key(0x20) => "\u{23b5}".to_owned(),
        InputCode::Key(0x09) => "TAB".to_owned(),
        InputCode::Key(0x1B) => "ESC".to_owned(),
        InputCode::Key(0x08) => "BKSP".to_owned(),
        InputCode::Key(0x10 | 0xA0 | 0xA1) => "Shift".to_owned(),
        InputCode::Key(0x11 | 0xA2 | 0xA3) => "Ctrl".to_owned(),
        InputCode::Key(0x12 | 0xA4 | 0xA5) => "Alt".to_owned(),
        InputCode::Key(0x14) => "Caps".to_owned(),
        InputCode::Key(0x26) => "\u{2191}".to_owned(),
        InputCode::Key(0x28) => "\u{2193}".to_owned(),
        InputCode::Key(0x25) => "\u{2190}".to_owned(),
        InputCode::Key(0x27) => "\u{2192}".to_owned(),
        InputCode::Key(0x21) => "PgUp".to_owned(),
        InputCode::Key(0x22) => "PgDn".to_owned(),
        InputCode::Key(0x23) => "End".to_owned(),
        InputCode::Key(0x24) => "Home".to_owned(),
        InputCode::Key(0x2D) => "Ins".to_owned(),
        InputCode::Key(0x2E) => "Del".to_owned(),
        InputCode::Key(vk @ 0x70..=0x7B) => format!("F{}", vk - 0x6F),
        InputCode::Key(vk) if vk.is_ascii_alphanumeric() => (vk as char).to_string(),
        InputCode::Key(_) => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_controls_produce_expected_prompt_labels() {
        let resolved = ResolvedControls::default();
        let labels = resolved.prompt_labels();
        let find = |id: u32| labels.iter().find(|(i, _)| *i == id).map(|(_, s)| s.as_str());
        assert_eq!(find(33), Some("F"));
        assert_eq!(find(30), Some("\u{21b5}"));
        assert_eq!(find(32), Some("X"));
        assert_eq!(find(34), Some("TAB"));
        assert_eq!(find(35), Some("\u{e002}"));
        assert_eq!(find(37), Some("\u{e001}"));
        assert_eq!(find(38), Some("ESC"));
        assert_eq!(find(16), Some("Shift"));
    }

    #[test]
    fn rebinding_enter_vehicle_updates_both_keys_and_prompt_label() {
        let mut cfg = ControlsConfig::default();
        cfg.bindings
            .insert("enter_vehicle".to_owned(), KeySpec::One("G".to_owned()));
        let resolved = cfg.resolve();
        assert_eq!(resolved.keys_for("enter_vehicle"), &[InputCode::Key(b'G')]);
        let labels = resolved.prompt_labels();
        let y_label = labels.iter().find(|(i, _)| *i == 33).map(|(_, s)| s.as_str());
        assert_eq!(y_label, Some("G"));
    }

    #[test]
    fn validation_rejects_unknown_action_and_key() {
        let mut bad_action = ControlsConfig::default();
        bad_action
            .bindings
            .insert("fly_plane_now".to_owned(), KeySpec::One("F".to_owned()));
        assert!(bad_action.validate(std::path::Path::new("macbox.toml")).is_err());

        let mut bad_key = ControlsConfig::default();
        bad_key
            .bindings
            .insert("enter_vehicle".to_owned(), KeySpec::One("NotAKey".to_owned()));
        assert!(bad_key.validate(std::path::Path::new("macbox.toml")).is_err());
    }
}
