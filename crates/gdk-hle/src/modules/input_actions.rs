//! Context-scoped keyboard actions: the stand-in gamepad's layouts as data.
//!
//! A title reads 14 pad bits and 4 axes and nothing else, so "one key, two
//! meanings" can only be a bit that is live in one game state and dead in the
//! other. Each `Binding` carries the `Context` mask it is live in; `resolve`
//! folds the live ones into a `PadState` the same way `gameinput` always has.
//!
//! Until something installs a context source everything runs in `Context::ANY`,
//! so the tables below reproduce the old const tables bit for bit. `collision`
//! refuses a layout where two bindings that are live together write the same
//! pad target, so splitting a key across contexts cannot land two actions on
//! one bit by accident.
//!
//! Resolution order: the base table (`PC_BUTTONS` / `FALLBACK_BUTTONS`, or those
//! tables with the config's `[input.map]` entries folded in), or the layout a
//! `MACBOX_INPUT_MAP` section replaces it with for that context, then the
//! installed override layers lowest first. A layer takes over the pad targets it
//! writes, which is the shape a driving/flight override port needs.
//!
//! The MENU/focus derivation in `base_context` is only the lowest context tier:
//! it is there so a title-memory source, or a layer guard, can replace it
//! without touching the resolver, and it stays off unless
//! `MACBOX_INPUT_CONTEXT=1`.
// A key list is VK codes, not text: `&[0x1B, b'P']` keeps Esc next to P, so
// no byte-string suggestions here.
#![allow(clippy::byte_char_slices)]

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, PoisonError};

use super::{
    A, B, DOWN, KeyState, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER,
    RIGHT_STICK, UP, VIEW, X, Y,
};

/// The game states a binding can be scoped to: a `u8` bitmask, one bit per
/// state, `Context::ANY` for a binding that is always live.
pub struct Context;

impl Context {
    /// On foot.
    pub const ON_FOOT: u8 = 0x1;
    /// In a vehicle (driver or passenger).
    pub const IN_VEHICLE: u8 = 0x2;
    /// A menu is up (pause, weapon wheel, map).
    pub const MENU: u8 = 0x4;
    /// A cutscene is playing.
    pub const CUTSCENE: u8 = 0x8;
    /// Every context at once: today's unscoped behaviour, and the default.
    pub const ANY: u8 = Self::ON_FOOT | Self::IN_VEHICLE | Self::MENU | Self::CUTSCENE;
}

/// A gamepad button bit (`A`, `Y`, `LEFT_SHOULDER`, ...; stick clicks are
/// buttons of their own).
type Button = u32;

/// A stick axis a binding writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Axis {
    LeftX,
    LeftY,
    RightX,
    RightY,
}

impl Axis {
    /// The left stick, which a layout's walk modifier scales down.
    fn left(self) -> bool {
        matches!(self, Axis::LeftX | Axis::LeftY)
    }

    /// The field of a `PadState` this axis names.
    fn of(self, pad: &mut PadState) -> &mut f32 {
        match self {
            Axis::LeftX => &mut pad.left_x,
            Axis::LeftY => &mut pad.left_y,
            Axis::RightX => &mut pad.right_x,
            Axis::RightY => &mut pad.right_y,
        }
    }
}

/// Where a binding writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PadTarget {
    /// A button bit.
    Button(Button),
    /// One stick axis, pushed by the binding's `scale` in one direction.
    Axis { axis: Axis, positive: bool },
    /// A trigger (`left` = LT, `right` = RT).
    Trigger { right: bool },
}

/// One action: any of `keys` held writes `pad` while the context is live.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Binding {
    /// The action's name; only `collision` and logs read it.
    action: &'static str,
    /// The `Context` mask the action is live in.
    contexts: u8,
    /// Virtual keys (VK codes); any one of them fires the action.
    keys: &'static [u8],
    /// What the action writes.
    pad: PadTarget,
    /// Deflection while held: `1.0` for a plain key.
    scale: f32,
}

/// One keyboard layout: its bindings, plus the walk modifier that scales the
/// left stick down (the pc keymap walks with `LAlt`).
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    bindings: &'static [Binding],
    /// The held modifier, `None` when the layout has no walk.
    walk: Option<u8>,
    /// Left-stick scale while `walk` is held.
    walk_scale: f32,
}

/// `LAlt`: walk instead of run in the pc keymap.
const WALK: u8 = 0xA4;
/// Left-stick scale while `LAlt` is held.
const WALK_SCALE: f32 = 0.42;

/// A binding live everywhere: any of `keys` presses `bit`.
const fn button(action: &'static str, keys: &'static [u8], bit: Button) -> Binding {
    Binding {
        action,
        contexts: Context::ANY,
        keys,
        pad: PadTarget::Button(bit),
        scale: 1.0,
    }
}

/// A binding live everywhere: any of `keys` pushes `axis` toward `positive`.
const fn axis(action: &'static str, keys: &'static [u8], at: Axis, positive: bool) -> Binding {
    Binding {
        action,
        contexts: Context::ANY,
        keys,
        pad: PadTarget::Axis { axis: at, positive },
        scale: 1.0,
    }
}

/// A binding live everywhere: any of `keys` pulls a trigger to `1.0`.
const fn trigger(action: &'static str, keys: &'static [u8], right: bool) -> Binding {
    Binding {
        action,
        contexts: Context::ANY,
        keys,
        pad: PadTarget::Trigger { right },
        scale: 1.0,
    }
}

/// Legacy stand-in gamepad layout (`MACBOX_KEYMAP=legacy`, `docs/macos.md`).
/// Sticks: W/A/S/D left, I/J/K/L (or mouse) right; triggers Z/RMB and C/LMB.
pub(crate) const FALLBACK_BUTTONS: &[Binding] = &[
    button("pause", &[0x09], MENU),      // Tab
    button("camera", &[b'V'], VIEW),     // V
    button("confirm", &[0x0D, 0x20], A), // Enter, Space
    button("cancel", &[0x1B, 0x08], B),  // Esc, Backspace
    button("jump", &[b'X'], X),          // X
    button("enter_vehicle", &[b'Y'], Y), // Y
    button("dpad_up", &[0x26], UP),      // arrows
    button("dpad_down", &[0x28], DOWN),
    button("dpad_left", &[0x25], LEFT),
    button("dpad_right", &[0x27], RIGHT),
    button("cover", &[b'Q'], LEFT_SHOULDER),     // Q
    button("interact", &[b'E'], RIGHT_SHOULDER), // E
    button("crouch", &[b'F'], LEFT_STICK),       // F
    button("look_behind", &[b'H'], RIGHT_STICK), // H
    trigger("fire", &[b'Z'], false),             // Z -> LT
    trigger("aim", &[b'C'], true),               // C -> RT
    axis("move_left", &[b'A'], Axis::LeftX, false),
    axis("move_right", &[b'D'], Axis::LeftX, true),
    axis("move_back", &[b'S'], Axis::LeftY, false),
    axis("move_forward", &[b'W'], Axis::LeftY, true),
    axis("look_left", &[b'J'], Axis::RightX, false),
    axis("look_right", &[b'L'], Axis::RightX, true),
    axis("look_down", &[b'K'], Axis::RightY, false),
    axis("look_up", &[b'I'], Axis::RightY, true),
];

/// PC-ergonomic stand-in gamepad layout (`MACBOX_KEYMAP=pc`, default in
/// `run.sh`): WASD move/steer (`LAlt` walks), `LShift`/Enter=A
/// (sprint/confirm), Space=X (jump/handbrake), `F`=Y (enter vehicle),
/// `R`/Backspace=B (reload/cancel), `Tab`=LB (weapon wheel), `Q`/`E`=RB
/// (cover/interact), `LCtrl`/`C`=L3 (crouch/horn), `Z`/MMB=R3 (look behind),
/// `V`=View (camera), `Esc`/`P`=Menu (pause), Arrows=D-Pad, LMB=RT, RMB=LT.
pub(crate) const PC_BUTTONS: &[Binding] = &[
    button("pause", &[0x1B, b'P'], MENU), // Esc, P -> Pause
    button("camera", &[b'V'], VIEW),      // V -> Camera view
    // LShift, RShift, Enter -> Sprint / Confirm
    button("sprint", &[0xA0, 0xA1, 0x0D], A),
    button("cancel", &[b'R', 0x08], B), // R, Backspace -> Reload / Cancel
    button("jump", &[0x20], X),         // Space -> Jump / Handbrake
    button("enter_vehicle", &[b'F'], Y), // F -> Enter / Exit vehicle
    button("weapon_wheel", &[0x09], LEFT_SHOULDER), // Tab -> Weapon wheel / LB
    // Q, E -> Cover / Interact
    button("interact", &[b'Q', b'E'], RIGHT_SHOULDER),
    // LCtrl, C -> Crouch / Horn (L3)
    button("crouch", &[0xA2, b'C'], LEFT_STICK),
    button("look_behind", &[b'Z'], RIGHT_STICK), // Z -> Look behind (R3)
    button("dpad_up", &[0x26], UP),              // arrows -> D-Pad
    button("dpad_down", &[0x28], DOWN),
    button("dpad_left", &[0x25], LEFT),
    button("dpad_right", &[0x27], RIGHT),
    axis("move_left", &[b'A'], Axis::LeftX, false),
    axis("move_right", &[b'D'], Axis::LeftX, true),
    axis("move_back", &[b'S'], Axis::LeftY, false),
    axis("move_forward", &[b'W'], Axis::LeftY, true),
    axis("look_left", &[b'J'], Axis::RightX, false),
    axis("look_right", &[b'L'], Axis::RightX, true),
    axis("look_down", &[b'K'], Axis::RightY, false),
    axis("look_up", &[b'I'], Axis::RightY, true),
];

/// The legacy layout.
pub(crate) const FALLBACK_LAYOUT: Layout = Layout {
    bindings: FALLBACK_BUTTONS,
    walk: None,
    walk_scale: 1.0,
};

/// The pc layout.
pub(crate) const PC_LAYOUT: Layout = Layout {
    bindings: PC_BUTTONS,
    walk: Some(WALK),
    walk_scale: WALK_SCALE,
};

/// The base tables with the config's `[input.map]` entries folded in, once
/// `gdk-run` has installed them ([`use_config`]).
static CONFIGURED: Mutex<Option<&'static Configured>> = Mutex::new(None);

/// The pc base table, built from one config. The legacy table is not
/// rebuilt: the entries describe pc bindings, and its own actions (`confirm`,
/// `cover`) share the pc pads, so folding one into the other would only
/// collide.
struct Configured {
    pc: &'static [Binding],
}

/// Installs the `[input.map]` section of `macbox.toml` as the base tables.
///
/// An entry takes over the binding of the action it names, and adds one the
/// table does not have; every action the file does not name keeps the built-in
/// binding, so a file that remaps three keys does not lose walking. A table
/// that would fire two actions on one pad target in one context is refused
/// whole — logged once, with today's table left in place — because a
/// half-applied layout could silently shadow it.
pub fn use_config(input: &gdk_core::config::InputConfig) {
    if input.map.is_empty() {
        return;
    }
    let pc = merge(PC_BUTTONS, input);
    if let Some((first, second)) = clash_over_contexts(&pc) {
        tracing::warn!(
            first,
            second,
            "macbox.toml: two [input.map] entries write one pad target in one context; \
             keeping the built-in table"
        );
        return;
    }
    let configured: &'static Configured = Box::leak(Box::new(Configured {
        pc: Box::leak(pc.into_boxed_slice()),
    }));
    *CONFIGURED.lock().unwrap_or_else(PoisonError::into_inner) = Some(configured);
    tracing::info!(
        entries = input.map.len(),
        "input map: the [input.map] bindings of macbox.toml are the base tables"
    );
}

/// Drops the configured tables (tests).
#[cfg(test)]
fn clear_config() {
    *CONFIGURED.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// The first clash in any of the five contexts, for a table checked before it
/// is leaked.
fn clash_over_contexts(bindings: &[Binding]) -> Option<(&'static str, &'static str)> {
    [
        Context::ON_FOOT,
        Context::IN_VEHICLE,
        Context::MENU,
        Context::CUTSCENE,
        Context::ANY,
    ]
    .into_iter()
    .find_map(|ctx| clash(bindings, ctx))
}

/// `base` with `input`'s entries folded in: one entry per action, replacing the
/// binding of the action it names and adding one the table does not have.
///
/// An entry the loader would have refused (an unknown action, target or key) is
/// skipped here rather than guessed at: the config is checked when it is read,
/// so this only keeps a hand-built `InputConfig` from inventing a key.
fn merge(base: &[Binding], input: &gdk_core::config::InputConfig) -> Vec<Binding> {
    let mut bindings = base.to_vec();
    for entry in &input.map {
        let Some(action) = gdk_core::config::action(&entry.action) else {
            continue;
        };
        let Some(pad) = entry.target().and_then(pad) else {
            continue;
        };
        let virtual_keys = entry.virtual_keys();
        if virtual_keys.is_empty() {
            continue;
        }
        let binding = Binding {
            action,
            contexts: entry.context_mask().unwrap_or(Context::ANY),
            keys: Box::leak(virtual_keys.into_boxed_slice()),
            pad,
            scale: 1.0,
        };
        match bindings.iter_mut().find(|known| known.action == action) {
            Some(slot) => *slot = binding,
            None => bindings.push(binding),
        }
    }
    bindings
}

/// The base layout for the pc keymap (or the legacy one): the constants, or the
/// pc table `[input.map]` built once a config installed it. The legacy table
/// has no config: the entries describe the pc keymap.
fn base_layout(pc: bool) -> Layout {
    let mut layout = if pc { PC_LAYOUT } else { FALLBACK_LAYOUT };
    if pc
        && let Some(configured) = *CONFIGURED.lock().unwrap_or_else(PoisonError::into_inner)
    {
        layout.bindings = configured.pc;
    }
    layout
}

/// The context mask bindings are resolved in. `Context::ANY` until a context
/// source exists, so nothing changes by default.
static CONTEXT: AtomicU8 = AtomicU8::new(Context::ANY);

/// Sets the context mask `resolve` scopes bindings by. Bits outside
/// `Context::ANY` match no binding, which is the safe direction: a missing
/// game state costs a button, a guessed one presses the wrong action.
pub fn set_context(ctx: u8) {
    let was = CONTEXT.swap(ctx, Ordering::Relaxed);
    if was != ctx {
        tracing::debug!(context = ctx, was, "input context");
        // `MACBOX_LOG=debug` also dumps what the context resolves to, the data
        // the key-hint layer reads.
        log_effective(ctx);
    }
}

/// The context mask currently in force.
pub(crate) fn current_context() -> u8 {
    CONTEXT.load(Ordering::Relaxed)
}

/// MACBOX_INPUT_CONTEXT=1 asks for a context each poll (the installed source,
/// then the base tier: the stand-in pad's Menu bit and the foreground window).
/// Unset or 0 keeps Context::ANY, i.e. today's behaviour.
///
/// The switches are read per poll rather than cached: they are diagnostics,
/// two env lookups per 8 ms poll cost nothing, and a test can change one
/// variable at a time.
fn context_enabled() -> bool {
    matches!(
        std::env::var("MACBOX_INPUT_CONTEXT")
            .ok()
            .as_deref()
            .map(str::trim),
        Some("1" | "on" | "true")
    )
}

/// The context a name refers to: any, on_foot, in_vehicle, menu, cutscene
/// (dashes and underscores are interchangeable, case-insensitive).
pub(crate) fn context_from_name(name: &str) -> Option<u8> {
    gdk_core::config::context_mask(name)
}

/// A numeric context mask: `0x40`, `64`, or `mask = 0x40`, as a map file's
/// section header or its comment may carry one. Zero, and anything that does
/// not parse, is not a mask.
fn context_mask(text: &str) -> Option<u8> {
    let text = text
        .trim()
        .trim_start_matches("mask")
        .trim_start_matches(['=', ':', ' ']);
    let (digits, radix) = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => (hex, 16),
        None => (text, 10),
    };
    let mask = u8::from_str_radix(digits, radix).ok()?;
    (mask != 0).then_some(mask)
}

/// MACBOX_INPUT_CTX=<context or mask>: a hard override for testing, which wins
/// over the derived context and works with MACBOX_INPUT_CONTEXT=0 too.
fn context_override() -> Option<u8> {
    let value = std::env::var("MACBOX_INPUT_CTX").ok()?;
    let name = value.trim();
    if name.is_empty() {
        return None;
    }
    match context_from_name(name).or_else(|| context_mask(name)) {
        Some(ctx) => Some(ctx),
        None => {
            static WARNED: AtomicBool = AtomicBool::new(false);
            if !WARNED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    value = name,
                    "MACBOX_INPUT_CTX: unknown context, ignoring the override"
                );
            }
            None
        }
    }
}

/// The tiered context source: the stand-in pad as the base table would
/// produce it, and whether our process owns the foreground window, in; a
/// `Context` mask out.
///
/// The default source is the HLE-observable tier and nothing more: MENU from
/// the menu bit or a missing focus, ON_FOOT otherwise, with no pretence of
/// telling a vehicle from a pavement. A later source that reads the title's own
/// state (in-vehicle, weapon wheel, shop) installs itself with
/// [`install_context_source`] and needs no change here or in `resolve`.
pub(crate) type ContextSource = fn(&PadState, bool) -> u8;

/// The installed source: the HLE-observable tier until something replaces it.
static SOURCE: Mutex<ContextSource> = Mutex::new(base_context);

/// The title-memory provider `gdk-run` installs (`ui_state::derive_context`),
/// if any. Kept as a `fn() -> u8` beside the source so the caller needs no
/// `PadState`: it reads the title on its own 20 Hz thread and only reports the
/// mask here, on the input poll's 8 ms path.
static PROVIDER: Mutex<Option<fn() -> u8>> = Mutex::new(None);

/// Installs a context source, e.g. one that reads the title's in-vehicle flag
/// from memory. `set_context` stays the only writer of the context itself.
pub(crate) fn set_context_source(source: ContextSource) {
    let mut installed = SOURCE.lock().unwrap_or_else(PoisonError::into_inner);
    if std::ptr::fn_addr_eq(*installed, source) {
        return;
    }
    tracing::info!("input context source replaced");
    *installed = source;
}

/// The installed source.
fn context_source() -> ContextSource {
    *SOURCE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Installs `provider` as the authoritative context source: the 8 ms poll asks
/// it instead of the HLE-observable tier, so the mask `gdk-run` derives from the
/// title's own state is not overwritten by the next poll.
///
/// The caller installs it only while `MACBOX_INPUT_CONTEXT=1` is on, and
/// `derive_context` still gates on that switch, so with the switch off no
/// provider is installed and the cell stays `Context::ANY`: bit-identical to
/// the behaviour before this seam existed.
pub fn install_context_source(provider: fn() -> u8) {
    *PROVIDER.lock().unwrap_or_else(PoisonError::into_inner) = Some(provider);
    set_context_source(provider_source);
}

/// The installed provider seen as a [`ContextSource`]: the pad and the focus are
/// not what decides the context any more, so they are ignored. With no provider
/// installed this is the base tier, which is only reachable from a test that
/// cleared one.
fn provider_source(pad: &PadState, focused: bool) -> u8 {
    match *PROVIDER.lock().unwrap_or_else(PoisonError::into_inner) {
        Some(provider) => provider(),
        None => base_context(pad, focused),
    }
}

/// The fallback tier: a Menu bit held on the stand-in pad (Esc/P) or no
/// foreground window of ours is a menu, on foot otherwise. Telling a vehicle
/// from a pavement needs the title's own memory (increment 4), so `in_vehicle`
/// comes from MACBOX_INPUT_CTX until then.
fn base_context(pad: &PadState, focused: bool) -> u8 {
    if pad.buttons & MENU != 0 || !focused {
        Context::MENU
    } else {
        Context::ON_FOOT
    }
}

/// The context the next poll should install: `MACBOX_INPUT_CTX` first, then
/// the installed source while `MACBOX_INPUT_CONTEXT` is on, `Context::ANY`
/// otherwise (today's behaviour).
pub(crate) fn derive_context(pad: &PadState, focused: bool) -> u8 {
    if let Some(ctx) = context_override() {
        return ctx;
    }
    if !context_enabled() {
        return Context::ANY;
    }
    context_source()(pad, focused)
}

/// The stand-in pad the base table makes of `keys`, unconfigured and
/// unscoped: what a context source looks at, so a `MACBOX_INPUT_MAP` that
/// replaces a section cannot make the Menu bit it derives from disappear.
pub(crate) fn base_pad(keys: &[KeyState], pc: bool) -> PadState {
    apply(&base_layout(pc), keys, Context::ANY)
}

/// A guard on an override layer: the id of the source that decides it, and
/// the contexts it is live in today.
///
/// The shape a larp port needs: `apply_driving_overrides` /
/// `apply_flight_overrides` are ordered layers whose guard is the game state
/// (driving, flying, the weapon wheel open). The guard is a `Context` mask
/// here; a title-memory UI state fills the same slot later without changing
/// the resolver.
pub(crate) struct Predicate {
    /// Names the source the guard will read ("context" today, "ui_state"
    /// later). Logs and the diagnostics snapshot only.
    #[allow(dead_code)]
    pub(crate) id: &'static str,
    /// Live while the installed context intersects this mask.
    pub(crate) mask: u8,
}

impl Predicate {
    /// Whether the layer is live in `ctx`.
    fn live(&self, ctx: u8) -> bool {
        self.mask & ctx != 0
    }
}

/// One override layer: bindings that take over the pad targets they write
/// while its predicate holds. Later layers win over earlier ones, and every
/// layer wins over the base table and the MACBOX_INPUT_MAP layout.
///
/// This is the seam the driving/flight override port plugs into: the layer
/// list is ordered, so a driving layer can remap a button the base table gives
/// another meaning on foot, and a menu layer above it can take it away again.
pub(crate) struct Layer {
    /// For the diagnostics snapshot and logs.
    pub(crate) name: &'static str,
    /// What decides whether the layer is live.
    pub(crate) predicate: Predicate,
    /// Live in exactly the contexts the predicate allows.
    pub(crate) bindings: &'static [Binding],
}

/// The installed override layers, lowest priority first.
static LAYERS: Mutex<Vec<Layer>> = Mutex::new(Vec::new());

/// Installs an override layer above the ones already there.
#[allow(dead_code)] // no caller yet: the larp override port installs layers here
pub(crate) fn install_layer(layer: Layer) {
    debug_assert!(
        clash(layer.bindings, layer.predicate.mask).is_none(),
        "layer {} writes one pad target twice",
        layer.name
    );
    tracing::info!(
        layer = layer.name,
        predicate = layer.predicate.id,
        mask = layer.predicate.mask,
        "input override layer installed"
    );
    LAYERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(layer);
}

/// Drops every override layer (tests).
#[cfg(test)]
fn clear_layers() {
    LAYERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

/// Whether a live `layer` writes `pad` in `ctx`, i.e. whether it takes that
/// pad target over from what is underneath it.
fn takes(layer: &Layer, pad: PadTarget, ctx: u8) -> bool {
    layer.predicate.live(ctx)
        && layer
            .bindings
            .iter()
            .any(|binding| binding.pad == pad && binding.contexts & ctx != 0)
}

/// One binding as the resolver would use it: the data a diagnostics dump and
/// the key-hint layer read (pad control -> virtual key -> label).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Effective {
    pub(crate) action: &'static str,
    pub(crate) keys: &'static [u8],
    pub(crate) pad: PadTarget,
    /// The override layer that supplied it; `None` for the base table or the
    /// map file.
    pub(crate) layer: Option<&'static str>,
}

/// The effective bindings in `ctx` for the `pc` keymap, in resolution order,
/// with the bindings a live override layer takes over left out.
pub(crate) fn effective(ctx: u8, pc: bool) -> Vec<Effective> {
    let mut layout = base_layout(pc);
    if let Some(bindings) = mapped_layout(ctx) {
        layout.bindings = bindings;
    }
    let layers = LAYERS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out = Vec::new();
    for binding in layout.bindings {
        if binding.contexts & ctx == 0 || layers.iter().any(|layer| takes(layer, binding.pad, ctx))
        {
            continue;
        }
        out.push(Effective {
            action: binding.action,
            keys: binding.keys,
            pad: binding.pad,
            layer: None,
        });
    }
    for (index, layer) in layers.iter().enumerate() {
        if !layer.predicate.live(ctx) {
            continue;
        }
        for binding in layer.bindings {
            if binding.contexts & ctx == 0
                || layers[index + 1..]
                    .iter()
                    .any(|higher| takes(higher, binding.pad, ctx))
            {
                continue;
            }
            out.push(Effective {
                action: binding.action,
                keys: binding.keys,
                pad: binding.pad,
                layer: Some(layer.name),
            });
        }
    }
    out
}

/// Logs the effective bindings when `MACBOX_LOG=debug` is on: the same data
/// the key-hint layer will read, pad control -> virtual key -> label.
fn log_effective(ctx: u8) {
    if !tracing::enabled!(tracing::Level::DEBUG) {
        return;
    }
    // The keymap is the parent module's switch: the snapshot describes the
    // layout actually in force.
    for binding in effective(ctx, super::pc_keymap_enabled()) {
        let names: Vec<String> = binding
            .keys
            .iter()
            .map(|vk| key_label(*vk).unwrap_or_else(|| format!("{vk:#04x}")))
            .collect();
        tracing::debug!(
            action = binding.action,
            keys = ?names,
            pad = ?binding.pad,
            layer = binding.layer.unwrap_or("base"),
            "input binding"
        );
    }
}

/// The label a key hint shows for a virtual key: a letter, a digit, or a name.
pub(crate) fn key_label(vk: u8) -> Option<String> {
    Some(match vk {
        b'A'..=b'Z' | b'0'..=b'9' => char::from(vk).to_string(),
        0x0D => "Enter".to_owned(),
        0x20 => "Space".to_owned(),
        0x09 => "Tab".to_owned(),
        0x1B => "Esc".to_owned(),
        0x08 => "Backspace".to_owned(),
        0xA0 => "LShift".to_owned(),
        0xA1 => "RShift".to_owned(),
        0xA2 => "LCtrl".to_owned(),
        0xA3 => "RCtrl".to_owned(),
        0xA4 => "LAlt".to_owned(),
        0xA5 => "RAlt".to_owned(),
        0x25 => "Left".to_owned(),
        0x26 => "Up".to_owned(),
        0x27 => "Right".to_owned(),
        0x28 => "Down".to_owned(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        _ => return None,
    })
}

/// The stand-in pad for `keys` in context `ctx`, from the pc keymap (`pc`) or
/// the legacy one.
pub(crate) fn resolve(keys: &[KeyState], ctx: u8, pc: bool) -> PadState {
    let mut layout = base_layout(pc);
    if let Some(bindings) = mapped_layout(ctx) {
        layout.bindings = bindings;
    }
    let layers = LAYERS.lock().unwrap_or_else(PoisonError::into_inner);
    apply_layers(&layout, &layers, keys, ctx)
}

/// The configured bindings for `ctx`, if MACBOX_INPUT_MAP replaced the base
/// table there.
fn mapped_layout(ctx: u8) -> Option<&'static [Binding]> {
    layout_in(mapped()?, ctx)
}

/// [`mapped_layout`] against one parsed file, so tests can check a config
/// without touching the environment.
fn layout_in(mapped: &Mapped, ctx: u8) -> Option<&'static [Binding]> {
    mapped
        .sections
        .iter()
        .find(|(mask, _)| *mask == ctx)
        .map(|(_, bindings)| *bindings)
}

/// The parsed MACBOX_INPUT_MAP file: the bindings that replace the base table
/// in the context they configure.
///
/// A section replaces the base table for its exact context mask (`[any]`
/// included); a context with no section keeps the base table.
struct Mapped {
    /// One replacement layout per configured mask, in file order. The mask
    /// comes from the section name, or from a number in the name or in a
    /// comment, so a context the HLE cannot derive yet (a weapon wheel, a
    /// shop screen) can be configured before its source exists.
    sections: Vec<(u8, &'static [Binding])>,
}

/// The loaded file, keyed by its path: re-read when MACBOX_INPUT_MAP changes
/// (tests load one file per case; the path keeps them independent).
static MAPPED: Mutex<Option<(&'static str, Option<&'static Mapped>)>> = Mutex::new(None);

/// The bindings configured by MACBOX_INPUT_MAP, if any.
fn mapped() -> Option<&'static Mapped> {
    let path = std::env::var("MACBOX_INPUT_MAP").ok()?;
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    {
        let cache = MAPPED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((cached, mapped)) = *cache
            && cached == path
        {
            return mapped;
        }
    }
    let loaded: Option<&'static Mapped> =
        load(Path::new(path)).map(|mapped| &*Box::leak(Box::new(mapped)));
    let key: &'static str = Box::leak(path.to_owned().into_boxed_str());
    *MAPPED.lock().unwrap_or_else(PoisonError::into_inner) = Some((key, loaded));
    loaded
}

/// Reads and validates one map file; None means keep the base tables.
fn load(path: &Path) -> Option<Mapped> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            tracing::warn!(
                path = %path.display(),
                %error,
                "MACBOX_INPUT_MAP: cannot read the map, keeping the base tables"
            );
            return None;
        }
    };
    let mapped = parse(&text)?;
    // One line per process: the file is loaded once, and the message is the
    // pointer to where these bindings belong now.
    tracing::warn!(
        "MACBOX_INPUT_MAP is deprecated; move these bindings to [input.map] in macbox.toml"
    );
    tracing::info!(
        path = %path.display(),
        "MACBOX_INPUT_MAP: per-context bindings in use"
    );
    Some(mapped)
}

/// Parses the INI subset: [section] lines and `action = key, key` lines.
///
/// Every unknown section, action or key warns once (the file is parsed once)
/// and is skipped; two bindings on one pad target in one context warn and drop
/// the whole file, because a half-applied layout could silently shadow the
/// base table.
fn parse(text: &str) -> Option<Mapped> {
    let mut sections: Vec<(u8, Vec<Binding>)> = Vec::new();
    let mut at: Option<u8> = None;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        // A section may take its mask from the name or from a comment, e.g.
        // `[wheel] ; mask 0x10`, so a context the HLE cannot derive yet needs
        // no new grammar.
        let (line, comment) = match line.find([';', '#']) {
            Some(comment) => (line[..comment].trim(), line[comment + 1..].trim()),
            None => (line.trim(), ""),
        };
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            let name = name.trim();
            at = match context_from_name(name)
                .or_else(|| context_mask(name))
                .or_else(|| context_mask(comment))
            {
                Some(mask) if sections.iter().any(|(was, _)| *was == mask) => {
                    tracing::warn!(
                        line = number,
                        section = name,
                        mask,
                        "MACBOX_INPUT_MAP: section repeats a context, skipping it"
                    );
                    None
                }
                Some(mask) => {
                    if mask & !Context::ANY != 0 {
                        tracing::info!(
                            line = number,
                            section = name,
                            mask,
                            "MACBOX_INPUT_MAP: section targets a context no source reports yet"
                        );
                    }
                    Some(mask)
                }
                None => {
                    tracing::warn!(
                        line = number,
                        section = name,
                        "MACBOX_INPUT_MAP: unknown section, skipping it"
                    );
                    None
                }
            };
            continue;
        }
        let Some((action, keys)) = line.split_once('=') else {
            tracing::warn!(
                line = number,
                text = line,
                "MACBOX_INPUT_MAP: not `action = keys`, skipping the line"
            );
            continue;
        };
        let action = action.trim();
        let Some(mask) = at else {
            tracing::warn!(
                line = number,
                action,
                "MACBOX_INPUT_MAP: entry outside a section, skipping it"
            );
            continue;
        };
        let Some(pad) = target(action) else {
            tracing::warn!(
                line = number,
                action,
                "MACBOX_INPUT_MAP: unknown action, skipping it"
            );
            continue;
        };
        let mut vks = Vec::new();
        for name in keys.split(',') {
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            match key(name) {
                Some(vk) => vks.push(vk),
                None => tracing::warn!(
                    line = number,
                    key = name,
                    "MACBOX_INPUT_MAP: unknown key, skipping it"
                ),
            }
        }
        if vks.is_empty() {
            tracing::warn!(
                line = number,
                action,
                "MACBOX_INPUT_MAP: no usable keys, skipping the action"
            );
            continue;
        }
        let action: &'static str = Box::leak(action.to_owned().into_boxed_str());
        let keys: &'static [u8] = Box::leak(vks.into_boxed_slice());
        let binding = Binding {
            action,
            // Live in exactly the context the section configures, so a mask
            // that no `Context` name covers yet still fires.
            contexts: mask,
            keys,
            pad,
            scale: 1.0,
        };
        match sections.iter_mut().find(|(was, _)| *was == mask) {
            Some((_, list)) => list.push(binding),
            None => sections.push((mask, vec![binding])),
        }
    }

    let sections: Vec<(u8, &'static [Binding])> = sections
        .into_iter()
        .filter(|(_, bindings)| !bindings.is_empty())
        .map(|(mask, bindings)| {
            let bindings: &'static [Binding] = Box::leak(bindings.into_boxed_slice());
            (mask, bindings)
        })
        .collect();
    if sections.is_empty() {
        return None;
    }

    // A layout is usable only if it is unambiguous in the context it replaces;
    // one clash drops the whole file rather than half of it.
    for (mask, bindings) in &sections {
        if let Some((a, b)) = clash(bindings, *mask) {
            tracing::warn!(
                context = mask,
                first = a,
                second = b,
                "MACBOX_INPUT_MAP: two bindings share one pad target, keeping the base tables"
            );
            return None;
        }
    }
    Some(Mapped { sections })
}

/// The pad target the base tables give action `name`, so a configured key
/// keeps the meaning the title already expects of that action.
///
/// `menu`/`pause` and `view`/`camera` are one bit each in the two base tables;
/// `exit_vehicle` and `horn` are the vehicle halves of `enter_vehicle` (Y) and
/// `crouch` (L3) there. The vocabulary is `gdk_core::config`'s, which is also
/// what an `[input.map]` entry is checked against.
fn target(name: &str) -> Option<PadTarget> {
    pad(gdk_core::config::action_target(name)?)
}

/// The pad target a canonical name from `gdk_core::config::PAD_TARGETS` means:
/// the one place that knows what `a`, `menu` or `left_x-` writes.
fn pad(name: &str) -> Option<PadTarget> {
    let axis = |axis, positive| PadTarget::Axis { axis, positive };
    Some(match name {
        "a" => PadTarget::Button(A),
        "b" => PadTarget::Button(B),
        "x" => PadTarget::Button(X),
        "y" => PadTarget::Button(Y),
        "menu" => PadTarget::Button(MENU),
        "view" => PadTarget::Button(VIEW),
        "left_shoulder" => PadTarget::Button(LEFT_SHOULDER),
        "right_shoulder" => PadTarget::Button(RIGHT_SHOULDER),
        "left_stick" => PadTarget::Button(LEFT_STICK),
        "right_stick" => PadTarget::Button(RIGHT_STICK),
        "up" => PadTarget::Button(UP),
        "down" => PadTarget::Button(DOWN),
        "left" => PadTarget::Button(LEFT),
        "right" => PadTarget::Button(RIGHT),
        "lt" => PadTarget::Trigger { right: false },
        "rt" => PadTarget::Trigger { right: true },
        "left_x+" => axis(Axis::LeftX, true),
        "left_x-" => axis(Axis::LeftX, false),
        "left_y+" => axis(Axis::LeftY, true),
        "left_y-" => axis(Axis::LeftY, false),
        "right_x+" => axis(Axis::RightX, true),
        "right_x-" => axis(Axis::RightX, false),
        "right_y+" => axis(Axis::RightY, true),
        "right_y-" => axis(Axis::RightY, false),
        _ => return None,
    })
}

/// A key name from a map file as a virtual key, e.g. F, F5, LShift.
///
/// The parser is `gdk_core::config::key_vk`, the one the config is checked
/// with, so the two files spell a key the same way.
fn key(name: &str) -> Option<u8> {
    gdk_core::config::key_vk(name)
}

/// The first pair of bindings that write the same pad target while both are
/// live in `ctx`: two actions on one button bit, one stick axis in the same
/// direction, or one trigger. `None` when the layout is unambiguous there.
pub(crate) fn collision(layout: &Layout, ctx: u8) -> Option<(&'static str, &'static str)> {
    clash(layout.bindings, ctx)
}

/// [`collision`] over a bare binding list, so a layout built while parsing
/// MACBOX_INPUT_MAP can be checked before it is leaked.
fn clash(bindings: &[Binding], ctx: u8) -> Option<(&'static str, &'static str)> {
    for (i, a) in bindings.iter().enumerate() {
        if a.contexts & ctx == 0 {
            continue;
        }
        for b in &bindings[i + 1..] {
            if b.contexts & ctx != 0 && a.pad == b.pad {
                return Some((a.action, b.action));
            }
        }
    }
    None
}

/// Folds `layout` and then the live override layers into a pad: a binding is
/// skipped when a live layer writes its pad target, so a layer replaces a
/// button's meaning instead of adding a second meaning to it.
fn apply_layers(layout: &Layout, layers: &[Layer], keys: &[KeyState], ctx: u8) -> PadState {
    debug_assert!(
        collision(layout, ctx).is_none(),
        "two live bindings write one pad target in context {ctx:#x}: {:?}",
        collision(layout, ctx),
    );
    let on = |vk: u8| keys.iter().any(|k| k.virtual_key == vk);
    let walk = match layout.walk {
        Some(vk) if on(vk) => layout.walk_scale,
        _ => 1.0,
    };
    let mut pad = PadState::default();
    for binding in layout.bindings {
        if binding.contexts & ctx == 0
            || !binding.keys.iter().any(|vk| on(*vk))
            || layers.iter().any(|layer| takes(layer, binding.pad, ctx))
        {
            continue;
        }
        write(&mut pad, binding, walk);
    }
    for (index, layer) in layers.iter().enumerate() {
        if !layer.predicate.live(ctx) {
            continue;
        }
        for binding in layer.bindings {
            if binding.contexts & ctx == 0
                || !binding.keys.iter().any(|vk| on(*vk))
                || layers[index + 1..]
                    .iter()
                    .any(|higher| takes(higher, binding.pad, ctx))
            {
                continue;
            }
            write(&mut pad, binding, walk);
        }
    }
    pad
}

/// Folds one held binding into `pad`.
fn write(pad: &mut PadState, binding: &Binding, walk: f32) {
    match binding.pad {
        PadTarget::Button(bit) => pad.buttons |= bit,
        PadTarget::Trigger { right: true } => pad.right_trigger = binding.scale,
        PadTarget::Trigger { right: false } => pad.left_trigger = binding.scale,
        PadTarget::Axis { axis, positive } => {
            let scale = binding.scale * if axis.left() { walk } else { 1.0 };
            *axis.of(pad) += if positive { scale } else { -scale };
        }
    }
}

/// [`apply_layers`] with nothing above `layout`.
fn apply(layout: &Layout, keys: &[KeyState], ctx: u8) -> PadState {
    apply_layers(layout, &[], keys, ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(virtual_key: u8) -> KeyState {
        KeyState {
            scan_code: u32::from(virtual_key) + 0x100,
            virtual_key,
            ..Default::default()
        }
    }

    /// A binding for the synthetic layouts below.
    const fn scoped(
        action: &'static str,
        contexts: u8,
        keys: &'static [u8],
        pad: PadTarget,
    ) -> Binding {
        Binding {
            action,
            contexts,
            keys,
            pad,
            scale: 1.0,
        }
    }

    /// `fallback_with`'s body before the tables moved here: the folded const
    /// table, kept as the reference `resolve` must reproduce exactly.
    fn legacy_pc(keys: &[KeyState]) -> PadState {
        const TABLE: [(u8, u32); 20] = [
            (0x1B, MENU),
            (b'P', MENU),
            (b'V', VIEW),
            (0xA0, A),
            (0xA1, A),
            (0x0D, A),
            (b'R', B),
            (0x08, B),
            (0x20, X),
            (b'F', Y),
            (0x09, LEFT_SHOULDER),
            (b'Q', RIGHT_SHOULDER),
            (b'E', RIGHT_SHOULDER),
            (0xA2, LEFT_STICK),
            (b'C', LEFT_STICK),
            (b'Z', RIGHT_STICK),
            (0x26, UP),
            (0x28, DOWN),
            (0x25, LEFT),
            (0x27, RIGHT),
        ];
        let on = |vk: u8| {
            if keys.iter().any(|k| k.virtual_key == vk) {
                1.0
            } else {
                0.0
            }
        };
        let walk_scale = if on(0xA4) != 0.0 { 0.42 } else { 1.0 };
        PadState {
            buttons: TABLE
                .iter()
                .filter(|(vk, _)| on(*vk) != 0.0)
                .fold(0, |all, (_, bit)| all | bit),
            left_trigger: 0.0,
            right_trigger: 0.0,
            left_x: (on(b'D') - on(b'A')) * walk_scale,
            left_y: (on(b'W') - on(b'S')) * walk_scale,
            right_x: on(b'L') - on(b'J'),
            right_y: on(b'I') - on(b'K'),
        }
    }

    #[test]
    fn any_context_matches_legacy_pc_table() {
        // The switches are process-wide and the poll path writes the context
        // atomic from them, so this test holds the env lock while it asserts.
        let _env = Env::set(&[]);
        assert_eq!(current_context(), Context::ANY, "unscoped by default");

        // One key set, the bits spelled out from the pc table by hand:
        // LShift=A (sprint), F=Y, Q=RB (cover), Space=X, D=+left_x, LAlt=walk.
        let keys = [
            key(0xA0),
            key(b'F'),
            key(b'Q'),
            key(0x20),
            key(b'D'),
            key(0xA4),
        ];
        let pad = resolve(&keys, Context::ANY, true);
        assert_eq!(pad.buttons, A | Y | RIGHT_SHOULDER | X);
        assert_eq!(pad.left_trigger, 0.0);
        assert_eq!(pad.right_trigger, 0.0);
        assert_eq!(pad.left_x, WALK_SCALE);
        assert_eq!(pad.left_y, 0.0);
        assert_eq!((pad.right_x, pad.right_y), (0.0, 0.0));

        // Every pc binding still fires on each of its own keys, and the
        // multi-key folds (Esc/P, both Shifts/Enter, R/Backspace, Q/E,
        // LCtrl/C) still land on one bit.
        for binding in PC_BUTTONS {
            for vk in binding.keys {
                let one = resolve(&[key(*vk)], Context::ANY, true);
                let expected = match binding.pad {
                    PadTarget::Button(bit) => bit,
                    _ => 0,
                };
                assert_eq!(one.buttons, expected, "{vk:#x} presses {:?}", binding.pad);
            }
        }

        // Against the pre-move table, over key sets that exercise the folds,
        // the walk scale, the stick axes and the D-Pad.
        let sets: [&[u8]; 7] = [
            &[],
            &[b'W', b'A', b'S', b'D'],
            &[b'I', b'J', b'K', b'L'],
            &[0xA4, b'W', b'D'],
            &[0x1B, b'P', 0xA0, 0xA1, 0x0D, b'R', 0x08],
            &[0x20, b'F', 0x09, b'Q', b'E', 0xA2, b'C', b'Z'],
            &[0x26, 0x28, 0x25, 0x27, b'V'],
        ];
        for set in sets {
            let keys: Vec<KeyState> = set.iter().copied().map(key).collect();
            assert_eq!(
                resolve(&keys, Context::ANY, true),
                legacy_pc(&keys),
                "key set {set:?}"
            );
        }

        // The legacy table is untouched too: F is L3 there, and Z/C are
        // triggers rather than buttons, with no walk scale.
        let legacy = resolve(&[key(b'F'), key(b'Z'), key(b'W')], Context::ANY, false);
        assert_eq!(legacy.buttons, LEFT_STICK);
        assert_eq!(legacy.left_trigger, 1.0);
        assert_eq!(legacy.right_trigger, 0.0);
        assert_eq!(legacy.left_y, 1.0);
    }

    #[test]
    fn same_pad_bit_can_differ_per_context() {
        // F enters a vehicle on foot and sounds the horn in one.
        const SPLIT: Layout = Layout {
            bindings: &[
                scoped(
                    "enter_vehicle",
                    Context::ON_FOOT,
                    &[b'F'],
                    PadTarget::Button(Y),
                ),
                scoped(
                    "vehicle_horn",
                    Context::IN_VEHICLE,
                    &[b'F'],
                    PadTarget::Button(A),
                ),
            ],
            walk: None,
            walk_scale: 1.0,
        };
        let keys = [key(b'F')];
        let on_foot = apply(&SPLIT, &keys, Context::ON_FOOT);
        let driving = apply(&SPLIT, &keys, Context::IN_VEHICLE);
        assert_eq!(on_foot.buttons, Y);
        assert_eq!(driving.buttons, A);
        assert_ne!(on_foot, driving);
        // A context neither is live in presses nothing: the key is dead in a
        // menu rather than leaking into whichever action wins.
        assert_eq!(apply(&SPLIT, &keys, Context::MENU).buttons, 0);
        // ANY cannot tell the two apart: both bindings are live there, so one
        // key would press two bits at once. That is what `collision` reports,
        // and why a split layout must never be resolved in ANY.
        assert_eq!(apply(&SPLIT, &keys, Context::ANY).buttons, A | Y);
    }

    #[test]
    fn no_colliding_bits_in_a_context() {
        const CONTEXTS: [u8; 5] = [
            Context::ON_FOOT,
            Context::IN_VEHICLE,
            Context::MENU,
            Context::CUTSCENE,
            Context::ANY,
        ];
        for (name, layout) in [("pc", &PC_LAYOUT), ("legacy", &FALLBACK_LAYOUT)] {
            for ctx in CONTEXTS {
                assert_eq!(
                    collision(layout, ctx),
                    None,
                    "{name} layout: two live bindings on one pad target in context {ctx:#x}"
                );
            }
        }

        // The check bites: two bindings live together on one bit is reported,
        // and the same pair in disjoint contexts is not.
        const CLASH: Layout = Layout {
            bindings: &[
                scoped("a", Context::ANY, &[b'F'], PadTarget::Button(Y)),
                scoped("b", Context::ON_FOOT, &[b'G'], PadTarget::Button(Y)),
            ],
            walk: None,
            walk_scale: 1.0,
        };
        assert_eq!(collision(&CLASH, Context::ON_FOOT), Some(("a", "b")));
        assert_eq!(collision(&CLASH, Context::MENU), None);
        const APART: Layout = Layout {
            bindings: &[
                scoped("a", Context::ON_FOOT, &[b'F'], PadTarget::Button(Y)),
                scoped("b", Context::IN_VEHICLE, &[b'G'], PadTarget::Button(Y)),
            ],
            walk: None,
            walk_scale: 1.0,
        };
        assert_eq!(collision(&APART, Context::ON_FOOT), None);
        assert_eq!(collision(&APART, Context::ANY), Some(("a", "b")));
        // An empty layout is an unambiguous one.
        const EMPTY: Layout = Layout {
            bindings: &[],
            walk: None,
            walk_scale: 1.0,
        };
        assert_eq!(collision(&EMPTY, Context::ANY), None);
    }

    /// The process env is global: `MACBOX_INPUT_CONTEXT`, `MACBOX_INPUT_CTX`
    /// and `MACBOX_INPUT_MAP` are read by `poll_context`/`mapped`, and these
    /// tests run in parallel threads, so every test that touches them holds
    /// this lock and `Env` restores the previous values when it drops. The map
    /// cache is keyed by path, so one test never sees another test's file.
    static ENV: Mutex<()> = Mutex::new(());

    /// The three switches, cleared for one test and restored afterwards.
    struct Env {
        _lock: std::sync::MutexGuard<'static, ()>,
        saved: Vec<(&'static str, Option<String>)>,
    }

    const SWITCHES: [&str; 3] = [
        "MACBOX_INPUT_CONTEXT",
        "MACBOX_INPUT_CTX",
        "MACBOX_INPUT_MAP",
    ];

    impl Env {
        fn set(pairs: &[(&'static str, &str)]) -> Env {
            let lock = ENV.lock().unwrap_or_else(PoisonError::into_inner);
            let saved: Vec<_> = SWITCHES
                .iter()
                .map(|name| (*name, std::env::var(name).ok()))
                .collect();
            // SAFETY: the lock above serialises the tests that read these (see
            // ENV); production only ever reads them.
            unsafe {
                for name in SWITCHES {
                    std::env::remove_var(name);
                }
                for (name, value) in pairs {
                    std::env::set_var(name, value);
                }
            }
            Env { _lock: lock, saved }
        }
    }

    impl Drop for Env {
        fn drop(&mut self) {
            // SAFETY: as in `set`; still under the lock until `self` drops.
            unsafe {
                for (name, value) in &self.saved {
                    match value {
                        Some(value) => std::env::set_var(name, value),
                        None => std::env::remove_var(name),
                    }
                }
            }
            // A poll that ran with a switch set may have installed a context;
            // leave the process in its default state for the next test.
            set_context(Context::ANY);
        }
    }

    /// A map file for one test, removed when it drops.
    struct Map(std::path::PathBuf);

    impl Map {
        fn new(name: &str, text: &str) -> Map {
            let path = std::env::temp_dir().join(format!(
                "macbox-input-map-{}-{name}.ini",
                std::process::id()
            ));
            std::fs::write(&path, text).expect("write the map file");
            Map(path)
        }

        fn path(&self) -> &str {
            self.0.to_str().expect("utf-8 map path")
        }
    }

    impl Drop for Map {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// `resolve`'s body against one parsed map: the base layout, with the
    /// configured bindings in place for the context they configure.
    fn resolved(mapped: &Mapped, keys: &[KeyState], ctx: u8, pc: bool) -> PadState {
        let mut layout = if pc { PC_LAYOUT } else { FALLBACK_LAYOUT };
        if let Some(bindings) = layout_in(mapped, ctx) {
            layout.bindings = bindings;
        }
        apply(&layout, keys, ctx)
    }

    /// `[on_foot] enter_vehicle = F` / `[in_vehicle] exit_vehicle = Q`: one pad
    /// bit with two meanings, driven by the context.
    const SPLIT_MAP: &str = "[on_foot]\nenter_vehicle = F\n[in_vehicle]\nexit_vehicle = Q\n";

    #[test]
    fn default_behaviour_is_unchanged() {
        let _env = Env::set(&[]);
        assert_eq!(
            derive_context(&base_pad(&[key(0x1B)], true), false),
            Context::ANY,
            "no context switch, so no derivation"
        );
        let sets: [&[u8]; 6] = [
            &[],
            &[b'F'],
            &[0xA0, b'F', b'Q', 0x20, b'D', 0xA4],
            &[0x1B, b'P', 0xA0, 0xA1, 0x0D, b'R', 0x08],
            &[0x20, b'F', 0x09, b'Q', b'E', 0xA2, b'C', b'Z'],
            &[0x26, 0x28, 0x25, 0x27, b'V', b'W', b'S', b'A'],
        ];
        for set in sets {
            let keys: Vec<KeyState> = set.iter().copied().map(key).collect();
            assert_eq!(
                resolve(&keys, Context::ANY, true),
                legacy_pc(&keys),
                "pc keymap, key set {set:?}"
            );
        }
        // The legacy keymap is untouched as well: F is L3, Z/C are triggers.
        let legacy = resolve(&[key(b'F'), key(b'Z'), key(b'W')], Context::ANY, false);
        assert_eq!(legacy.buttons, LEFT_STICK);
        assert_eq!(legacy.left_trigger, 1.0);
        assert_eq!(legacy.left_y, 1.0);
    }

    #[test]
    fn context_override_splits_one_pad_bit() {
        let map = Map::new("split", SPLIT_MAP);
        let _env = Env::set(&[("MACBOX_INPUT_MAP", map.path())]);
        let f = [key(b'F')];
        let q = [key(b'Q')];
        // F enters a vehicle on foot and does nothing in one; Q the reverse.
        assert_eq!(resolve(&f, Context::ON_FOOT, true).buttons, Y);
        assert_eq!(resolve(&f, Context::IN_VEHICLE, true).buttons, 0);
        assert_eq!(resolve(&q, Context::IN_VEHICLE, true).buttons, Y);
        assert_eq!(resolve(&q, Context::ON_FOOT, true).buttons, 0);
        // A context the file does not configure, and ANY, keep the base
        // table: F still enters a vehicle, Q still interacts.
        assert_eq!(resolve(&f, Context::MENU, true).buttons, Y);
        assert_eq!(resolve(&f, Context::ANY, true).buttons, Y);
        assert_eq!(resolve(&q, Context::ANY, true).buttons, RIGHT_SHOULDER);
    }

    #[test]
    fn unknown_keys_and_actions_warn_and_skip() {
        let map = Map::new(
            "unknown",
            "[wibble]\nmenu = Esc\n[on_foot]\nenter_vehicle = Wibble\nnot_an_action = F\n",
        );
        let _env = Env::set(&[("MACBOX_INPUT_MAP", map.path())]);
        // Nothing usable is left, so no context is configured at all.
        assert_eq!(resolve(&[key(b'F')], Context::ON_FOOT, true).buttons, Y);
        assert_eq!(resolve(&[key(b'F')], Context::ANY, true).buttons, Y);
        assert_eq!(resolve(&[key(0x1B)], Context::ON_FOOT, true).buttons, MENU);
    }

    #[test]
    fn collision_in_config_falls_back_to_base() {
        // `sprint` and `confirm` are both the A bit: the file is dropped.
        let map = Map::new("clash", "[on_foot]\nsprint = F\nconfirm = E\n");
        let _env = Env::set(&[("MACBOX_INPUT_MAP", map.path())]);
        assert_eq!(resolve(&[key(b'F')], Context::ON_FOOT, true).buttons, Y);
        assert_eq!(resolve(&[key(0xA0)], Context::ON_FOOT, true).buttons, A);
        assert_eq!(resolve(&[key(b'F')], Context::IN_VEHICLE, true).buttons, Y);
    }

    #[test]
    fn env_override_selects_context() {
        let map = Map::new("override", SPLIT_MAP);
        // The override works with MACBOX_INPUT_CONTEXT unset (=0) and wins over
        // the derivation.
        let _env = Env::set(&[
            ("MACBOX_INPUT_MAP", map.path()),
            ("MACBOX_INPUT_CTX", "in_vehicle"),
        ]);
        let ctx = derive_context(&base_pad(&[key(0x1B)], true), false);
        assert_eq!(ctx, Context::IN_VEHICLE);
        assert_eq!(resolve(&[key(b'Q')], ctx, true).buttons, Y);
        assert_eq!(resolve(&[key(b'F')], ctx, true).buttons, 0);
    }

    #[test]
    fn context_follows_menu_bit_and_focus() {
        let _env = Env::set(&[("MACBOX_INPUT_CONTEXT", "1")]);
        let menu = base_pad(&[key(0x1B)], true);
        let idle = base_pad(&[], true);
        assert_eq!(derive_context(&menu, true), Context::MENU, "menu bit held");
        assert_eq!(derive_context(&idle, false), Context::MENU, "no focus");
        assert_eq!(derive_context(&idle, true), Context::ON_FOOT);
    }

    /// A stand-in context source: always a cutscene.
    fn cutscene(_: &PadState, _: bool) -> u8 {
        Context::CUTSCENE
    }

    /// A stand-in provider (the `gdk-run` shape): always a cutscene too.
    fn cutscene_provider() -> u8 {
        Context::CUTSCENE
    }

    /// Puts the default source and the empty provider slot back when a test
    /// drops.
    struct Source;

    impl Drop for Source {
        fn drop(&mut self) {
            *PROVIDER.lock().unwrap_or_else(PoisonError::into_inner) = None;
            set_context_source(base_context);
        }
    }

    #[test]
    fn installed_source_replaces_the_derivation() {
        let _env = Env::set(&[("MACBOX_INPUT_CONTEXT", "1")]);
        let _source = Source;
        set_context_source(cutscene);
        let idle = base_pad(&[], true);
        assert_eq!(derive_context(&idle, true), Context::CUTSCENE);
        // Half a second tier later: a source the HLE cannot feed yet is fine
        // to install, and the override still wins over it.
        drop(_env);
        let _env = Env::set(&[("MACBOX_INPUT_CTX", "menu")]);
        assert_eq!(derive_context(&idle, true), Context::MENU);
    }

    #[test]
    fn an_installed_provider_is_the_derivation() {
        let _env = Env::set(&[("MACBOX_INPUT_CONTEXT", "1")]);
        let _source = Source;
        install_context_source(cutscene_provider);
        let idle = base_pad(&[], true);
        // The provider wins over the base tier even on an idle, focused pad.
        assert_eq!(derive_context(&idle, true), Context::CUTSCENE);
        // The switch is still the gate: with it off the provider is not asked,
        // which is the bit-identical default.
        drop(_env);
        let _off = Env::set(&[]);
        assert_eq!(derive_context(&idle, true), Context::ANY);
        // And the override still beats both.
        drop(_off);
        let _ctx = Env::set(&[("MACBOX_INPUT_CONTEXT", "1"), ("MACBOX_INPUT_CTX", "menu")]);
        assert_eq!(derive_context(&idle, true), Context::MENU);
    }

    #[test]
    fn numeric_section_mask_configures_a_future_context() {
        // A context no source reports yet: the mask comes from the header, or
        // from a comment, so the grammar needs nothing new when it lands.
        let mapped = parse("[0x40]\nfire = G\n").expect("a config");
        let keys = [key(b'F'), key(b'G')];
        let pad = resolved(&mapped, &keys, 0x40, true);
        assert_eq!((pad.buttons, pad.left_trigger), (0, 1.0));
        // Every other context keeps the base table.
        assert_eq!(resolved(&mapped, &keys, Context::ON_FOOT, true).buttons, Y);
        let commented = parse("[wheel] ; mask 0x10\nfire = H\n").expect("a config");
        assert!(
            layout_in(&commented, 0x10).is_some(),
            "mask from the comment"
        );
        assert!(layout_in(&commented, 0x20).is_none());
    }

    /// The override layer the test below installs: `H` takes the Y bit away
    /// from `F` while the layer is live.
    const OVERRIDE: &[Binding] = &[scoped("exit_vehicle", 0x80, &[b'H'], PadTarget::Button(Y))];

    /// Drops every override layer when a test drops.
    struct Layers;

    impl Drop for Layers {
        fn drop(&mut self) {
            clear_layers();
        }
    }

    #[test]
    fn override_layer_takes_over_a_pad_target() {
        let _layers = Layers;
        install_layer(Layer {
            name: "test",
            predicate: Predicate {
                id: "test",
                mask: 0x80,
            },
            bindings: OVERRIDE,
        });
        // Live in its own context, the layer owns the Y bit: H presses it and
        // F no longer does, because the base binding is taken over.
        assert_eq!(resolve(&[key(b'H')], 0x80, true).buttons, Y);
        assert_eq!(resolve(&[key(b'F')], 0x80, true).buttons, 0);
        // Dead everywhere else, so the base table stands untouched.
        assert_eq!(resolve(&[key(b'F')], Context::ON_FOOT, true).buttons, Y);
        // The snapshot names the layer that supplied a binding, which is the
        // data the key-hint layer reads.
        let bindings = effective(0x80, true);
        assert!(
            bindings
                .iter()
                .any(|b| b.layer == Some("test") && b.action == "exit_vehicle")
        );
        assert!(!bindings.iter().any(|b| b.action == "enter_vehicle"));
        assert!(
            effective(Context::ON_FOOT, true)
                .iter()
                .any(|b| b.action == "enter_vehicle" && b.layer.is_none())
        );
    }

    /// The sample from the increment's brief, verbatim.
    const BRIEF_MAP: &str =
        "[on_foot]\nenter_vehicle = F\n\n[in_vehicle]\nexit_vehicle = F\nhorn = H\n";

    #[test]
    fn brief_sample_parses() {
        let mapped = parse(BRIEF_MAP).expect("the documented sample");
        // On foot F still enters a vehicle (Y); in one the same key leaves it,
        // and H leans on the horn (L3, the bit the base table calls crouch).
        assert_eq!(
            resolved(&mapped, &[key(b'F')], Context::ON_FOOT, true).buttons,
            Y
        );
        assert_eq!(
            resolved(&mapped, &[key(b'F')], Context::IN_VEHICLE, true).buttons,
            Y
        );
        assert_eq!(
            resolved(&mapped, &[key(b'H')], Context::IN_VEHICLE, true).buttons,
            LEFT_STICK
        );
        assert_eq!(
            resolved(&mapped, &[key(b'H')], Context::ON_FOOT, true).buttons,
            0
        );
    }

    #[test]
    fn any_section_replaces_the_any_context() {
        // `[any]` configures the ANY context, i.e. what runs while context
        // detection is off or MACBOX_INPUT_CTX=any: it replaces the base table
        // there, the way a section does for its own context.
        let mapped = parse("[any]\nfire = G\n").expect("a config");
        let keys = [key(b'F'), key(b'G')];
        let pad = resolved(&mapped, &keys, Context::ANY, true);
        assert_eq!(
            pad.buttons, 0,
            "the base table is replaced, so F does nothing"
        );
        assert_eq!(pad.left_trigger, 1.0, "G fires");
        // A context the file does not configure keeps the base table.
        assert_eq!(resolved(&mapped, &keys, Context::ON_FOOT, true).buttons, Y);
    }

    /// A config entry, spelled the way the file spells one, for the tests
    /// below; the loader checks the same words when it reads the file.
    fn entry(
        action: &str,
        keys: &[&str],
        pad: &str,
        contexts: &[&str],
    ) -> gdk_core::config::InputEntry {
        gdk_core::config::InputEntry {
            action: action.to_owned(),
            keys: keys.iter().map(|key| (*key).to_owned()).collect(),
            pad: pad.to_owned(),
            contexts: contexts.iter().map(|word| (*word).to_owned()).collect(),
        }
    }

    fn config(entries: Vec<gdk_core::config::InputEntry>) -> gdk_core::config::InputConfig {
        gdk_core::config::InputConfig { map: entries }
    }

    /// The name `[input.map]» gives a pad target, so a test can spell the
    /// built-in table out as a config and compare the two.
    fn pad_name(target: PadTarget) -> &'static str {
        match target {
            PadTarget::Button(bit) => match bit {
                A => "a",
                B => "b",
                X => "x",
                Y => "y",
                MENU => "menu",
                VIEW => "view",
                LEFT_SHOULDER => "left_shoulder",
                RIGHT_SHOULDER => "right_shoulder",
                LEFT_STICK => "left_stick",
                RIGHT_STICK => "right_stick",
                UP => "up",
                DOWN => "down",
                LEFT => "left",
                RIGHT => "right",
                _ => panic!("no config name for button {bit:#x}"),
            },
            PadTarget::Trigger { right: false } => "lt",
            PadTarget::Trigger { right: true } => "rt",
            PadTarget::Axis { axis: Axis::LeftX, positive: true } => "left_x+",
            PadTarget::Axis { axis: Axis::LeftX, positive: false } => "left_x-",
            PadTarget::Axis { axis: Axis::LeftY, positive: true } => "left_y+",
            PadTarget::Axis { axis: Axis::LeftY, positive: false } => "left_y-",
            PadTarget::Axis { axis: Axis::RightX, positive: true } => "right_x+",
            PadTarget::Axis { axis: Axis::RightX, positive: false } => "right_x-",
            PadTarget::Axis { axis: Axis::RightY, positive: true } => "right_y+",
            PadTarget::Axis { axis: Axis::RightY, positive: false } => "right_y-",
        }
    }

    /// One entry per binding of `base», written the way the config file is: the
    /// table's own actions, its key names and its pad targets.
    fn spelled_out(base: &[Binding]) -> Vec<gdk_core::config::InputEntry> {
        base.iter()
            .map(|binding| gdk_core::config::InputEntry {
                action: binding.action.to_owned(),
                keys: binding
                    .keys
                    .iter()
                    .map(|vk| key_label(*vk).expect("a key the label knows"))
                    .collect(),
                pad: pad_name(binding.pad).to_owned(),
                contexts: Vec::new(),
            })
            .collect()
    }

    #[test]
    fn an_empty_config_keeps_the_base_table() {
        // The point of the whole section: no `[input.map]», no change.
        let empty = gdk_core::config::InputConfig::default();
        assert_eq!(merge(PC_BUTTONS, &empty), PC_BUTTONS);
        assert_eq!(merge(FALLBACK_BUTTONS, &empty), FALLBACK_BUTTONS);
    }

    #[test]
    fn a_config_can_spell_out_todays_tables() {
        // Every binding of a built-in table, written the way the file writes
        // it, builds the same table back: a user can start from the constant.
        assert_eq!(merge(PC_BUTTONS, &config(spelled_out(PC_BUTTONS))), PC_BUTTONS);
        assert_eq!(
            merge(FALLBACK_BUTTONS, &config(spelled_out(FALLBACK_BUTTONS))),
            FALLBACK_BUTTONS
        );
    }

    #[test]
    fn a_configured_entry_takes_over_its_action() {
        let merged = merge(
            PC_BUTTONS,
            &config(vec![entry("jump", &["F"], "y", &["in_vehicle"])]),
        );
        let jump = merged.iter().find(|b| b.action == "jump").expect("jump");
        assert_eq!(jump.keys, &[b'F']);
        assert_eq!(jump.pad, PadTarget::Button(Y));
        assert_eq!(jump.contexts, Context::IN_VEHICLE);
        assert_eq!(merged.len(), PC_BUTTONS.len(), "one entry, one action");
        // Every action the file does not name is the built-in binding.
        for base in PC_BUTTONS.iter().filter(|b| b.action != "jump") {
            assert!(merged.contains(base), "{} changed", base.action);
        }
        // An entry with no `pad» writes the target its action already has, and
        // a name is folded the way the loader folds it.
        let merged = merge(
            PC_BUTTONS,
            &config(vec![entry("Enter-Vehicle", &["G"], "", &[])]),
        );
        let binding = merged
            .iter()
            .find(|b| b.action == "enter_vehicle")
            .expect("enter_vehicle");
        assert_eq!(binding.pad, PadTarget::Button(Y));
        assert_eq!(binding.contexts, Context::ANY, "no contexts is any");
    }

    #[test]
    fn an_action_the_table_lacks_is_added() {
        // The pc table has no fire/aim: a legacy action a config names is added
        // rather than replacing anything.
        let merged = merge(
            PC_BUTTONS,
            &config(vec![entry("fire", &["Z"], "lt", &[])]),
        );
        assert_eq!(merged.len(), PC_BUTTONS.len() + 1);
        assert!(merged.iter().any(|b| b.action == "fire"
            && b.pad == PadTarget::Trigger { right: false }
            && b.keys == [b'Z']));
    }

    #[test]
    fn an_entry_the_loader_would_refuse_is_skipped() {
        // A hand-built config can still name an action, a pad or a key the
        // loader refuses; the table builder guesses at none of them.
        let entries = config(vec![
            entry("fly", &["F"], "", &[]),
            entry("jump", &["Escapee"], "", &[]),
            entry("jump", &["Space"], "throttle", &[]),
        ]);
        assert_eq!(merge(PC_BUTTONS, &entries), PC_BUTTONS);
    }

    /// Drops an installed config when a test drops.
    struct Installed;

    impl Drop for Installed {
        fn drop(&mut self) {
            clear_config();
        }
    }

    #[test]
    fn the_installed_config_is_the_base_table() {
        let _installed = Installed;
        // The context switches are process-wide, so hold their lock too.
        let _env = Env::set(&[]);
        use_config(&config(spelled_out(PC_BUTTONS)));
        // The installed table is the constant itself, so every key set folds
        // exactly as it did before there was a config...
        assert_eq!(base_layout(true).bindings, PC_BUTTONS);
        for set in [
            &[][..],
            &[b'F'],
            &[0xA0, 0x0D, b'Q', 0x20, b'D', 0xA4],
            &[0x1B, b'P', 0x08, 0x09, b'Z', b'V'],
        ] {
            let keys: Vec<KeyState> = set.iter().copied().map(key).collect();
            assert_eq!(resolve(&keys, Context::ANY, true), legacy_pc(&keys));
        }
        // ...and the legacy table is not rebuilt from the pc entries.
        assert_eq!(base_layout(false).bindings, FALLBACK_BUTTONS);
    }

    #[test]
    fn the_config_is_laid_over_by_the_map_file() {
        // The file still wins for the context it configures: the same key ends
        // up on the map's action, not the config's.
        let mapped = parse(SPLIT_MAP).expect("a map");
        let merged = merge(
            PC_BUTTONS,
            &config(vec![entry("enter_vehicle", &["G"], "y", &[])]),
        );
        let layout = Layout {
            bindings: layout_in(&mapped, Context::ON_FOOT).expect("the on_foot section"),
            walk: Some(WALK),
            walk_scale: WALK_SCALE,
        };
        assert_eq!(apply(&layout, &[key(b'F')], Context::ON_FOOT).buttons, Y);
        assert_eq!(apply(&layout, &[key(b'G')], Context::ON_FOOT).buttons, 0);
        // Outside that context the config's table is what runs.
        let base = Layout {
            bindings: Box::leak(merged.into_boxed_slice()),
            walk: Some(WALK),
            walk_scale: WALK_SCALE,
        };
        assert_eq!(apply(&base, &[key(b'G')], Context::IN_VEHICLE).buttons, Y);
        assert_eq!(apply(&base, &[key(b'F')], Context::IN_VEHICLE).buttons, 0);
    }
}
