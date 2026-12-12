//! Read-only UI-state probes and the input Context they can publish.
//!
//! Ported (reduced) from LarpCity's larp -- "crates/larp-hle/src/mousehook.rs"
//! (the HUD table walk and the radial-wheel check) and
//! "crates/larp-hle/src/vehicle.rs" (the entity/component walk, the camera
//! directors, "in_play"): CNF larp, GPL-3.0-or-later, itself ported from
//! Darner (GPL-3.0, TrustNo1). Changes: no hooks, no detours and no writes --
//! the addresses are one table of plain reads, only reachable through the
//! title-hook profile's BLAKE3 gate, and the result is published as an input
//! Context only when MACBOX_INPUT_CONTEXT=1.
//!
//! OFF by default: "install" does nothing unless MACBOX_UI_STATE_LOG=1 or
//! MACBOX_INPUT_CONTEXT=1 asks for it, and every image read is bounded by the
//! image length the caller passes, so with the switches unset not one byte of
//! the title is read. A read outside that range is refused, the probe is
//! false, and one warning names it.
//!
//! The tier below this one needs no title memory at all: focus and the
//! stand-in pad's Menu bit, which "input_actions::base_context" already
//! derives. The only other free-looking signal in the HLE is
//! "xgameui"'s PROFILE/TEXT statics, and those are async result-buffer
//! identities, not an in-flight flag, so they cannot say "a dialog is up".
//! Telling a wheel from a shop from a vehicle needs the title's own memory,
//! which is what this module reads.
//!
//! Every RVA comes from "re-state.md" (b)-(e), where each was re-validated
//! against the image's section table and each joaat hash re-derived. From RVA
//! 0x6A0FE00 on ".data" is BSS, so these are runtime globals: their file
//! contents prove nothing, their placement is what was verified.
//!
//! ## What a live run must confirm
//!
//! From "re-state.md" ("Need from a live run"), in this order:
//!
//! 1. **The wheel.** MACBOX_UI_STATE_LOG=1, then open and close the weapon /
//!    radio wheel: "vis[0]" (hud_quick_select) must change and "wheel" must be
//!    true only while it is up, with "vis[1]" (pause_menu) and "vis[2]"
//!    (shop_menu) shut. The three joaat hashes were re-derived statically, so
//!    this is the check that the walk finds the components at run time at all.
//! 2. **Pause and shop.** Esc -> resume -> photo mode for the four pause bytes
//!    (menu_pause, user_pause, sys_pause, ui_frontend); a gun store for "shop"
//!    and "vis[2]". "pause=true" with "ui_frontend=0" would mean the pause
//!    flag alone is enough; the reverse means the OR in "read_in" is the wrong
//!    shape.
//! 3. **The prologue.** "in_vehicle" and "cutscene" through the prologue,
//!    including the scripted drive: the ECS walk must survive a ped with no
//!    vehicle component (0x46/0x47 slot 0xFFFF) and the camera directors must
//!    not report a cutscene for a mission camera or a pause ("vehicle.rs"'s
//!    "seat()" is the reference: it returns None outside "in_play"). If either
//!    flickers, "[ui_state] cutscene = false" / "in_vehicle = false" in the
//!    title-hook profile turns that group off without a rebuild.
//! 4. **The cost.** 20 Hz of a few dozen reads of the title's own memory. A
//!    stale pointer would fault the read (nothing is ever written), which is
//!    why every pointer is "ptr_ok"-checked and every table index bounded
//!    before it is used.
#![cfg_attr(not(windows), allow(dead_code))]

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use gdk_core::title_hooks::UiStateSwitches;
// The one coupling to the input stack: the context cell, its constants and the
// source seam of "input_actions" (increments 1-2). Nothing here writes anything
// but that cell, and only while MACBOX_INPUT_CONTEXT=1.
use gdk_hle::modules::gameinput::input_actions::{
    Context, install_context_source, set_context,
};

/// How a probe's word is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A flag word; "expect" is the bit that means set.
    Flag,
    /// A plain word (a table stride).
    Word,
    /// A pointer, "ptr_ok"-checked before it is read through.
    Ptr,
}

/// How sure "re-state.md" is of what a probe means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confidence {
    /// Byte-verified against the image and cross-checked with a consumer.
    High,
    /// A proxy: right in the common case, wrong in a named other one.
    Medium,
}

/// One read: where, how wide, what it means.
pub struct Probe {
    /// The probe's name, which the walked reads and the log line use.
    pub name: &'static str,
    /// Image-relative address (larp's convention).
    pub rva: usize,
    /// Bytes read: 1, 4 or 8.
    pub width: u8,
    /// How the word is read.
    pub kind: Kind,
    /// The bit mask that means set; 0 for a word or a pointer.
    pub expect: u32,
    /// How well the meaning is pinned down.
    pub confidence: Confidence,
}

/// The probes, from "re-state.md" (a)-(e). One word per probe is kept in
/// "UiState::raw" for diagnostics.
pub const PROBES: &[Probe] = &[
    Probe {
        name: "menu_pause",
        rva: 0x0ABB_E2E1,
        width: 1,
        kind: Kind::Flag,
        expect: 0x1,
        confidence: Confidence::High,
    },
    Probe {
        name: "user_pause",
        rva: 0x0ABB_E2E0,
        width: 1,
        kind: Kind::Flag,
        expect: 0x1,
        confidence: Confidence::High,
    },
    Probe {
        name: "sys_pause",
        rva: 0x0744_6278,
        width: 1,
        kind: Kind::Flag,
        expect: 0x1,
        confidence: Confidence::High,
    },
    Probe {
        name: "ui_frontend",
        rva: 0x0984_8C01,
        width: 1,
        kind: Kind::Flag,
        expect: 0x1,
        confidence: Confidence::High,
    },
    Probe {
        name: "hud_mgr",
        rva: 0x0999_ABD8,
        width: 8,
        kind: Kind::Ptr,
        expect: 0,
        confidence: Confidence::High,
    },
    Probe {
        name: "local_player",
        rva: 0x0AB5_6E38,
        width: 8,
        kind: Kind::Ptr,
        expect: 0,
        confidence: Confidence::High,
    },
    Probe {
        name: "ped_comp_stride",
        rva: 0x0ABB_EECC,
        width: 4,
        kind: Kind::Word,
        expect: 0,
        confidence: Confidence::High,
    },
    Probe {
        name: "ped_comp_map",
        rva: 0x0ABB_EED8,
        width: 8,
        kind: Kind::Ptr,
        expect: 0,
        confidence: Confidence::High,
    },
    Probe {
        name: "ped_comp_pools",
        rva: 0x0ABB_EEE8,
        width: 8,
        kind: Kind::Ptr,
        expect: 0,
        confidence: Confidence::High,
    },
    Probe {
        name: "cam_dominant",
        rva: 0x098C_14E8,
        width: 8,
        kind: Kind::Ptr,
        expect: 0,
        confidence: Confidence::High,
    },
    Probe {
        name: "cam_gameplay",
        rva: 0x099F_ECE8,
        width: 8,
        kind: Kind::Ptr,
        expect: 0,
        confidence: Confidence::High,
    },
    Probe {
        name: "cam_cinematic",
        rva: 0x098C_1470,
        width: 8,
        kind: Kind::Ptr,
        expect: 0,
        confidence: Confidence::Medium,
    },
    Probe {
        name: "cam_cinematic_alt",
        rva: 0x098C_1478,
        width: 8,
        kind: Kind::Ptr,
        expect: 0,
        confidence: Confidence::Medium,
    },
];

/// One word per probe lives in "UiState::raw".
const PROBE_COUNT: usize = PROBES.len();

// Which groups of probes are live: the title-hook profile's "[ui_state]" can
// drop one (a medium-confidence proxy, say) without a rebuild. A group only
// ever suppresses reads; on its own it never starts them.
const GROUP_WHEEL: u8 = 1 << 0;
const GROUP_SHOP: u8 = 1 << 1;
const GROUP_PAUSE: u8 = 1 << 2;
const GROUP_CUTSCENE: u8 = 1 << 3;
const GROUP_VEHICLE: u8 = 1 << 4;
const ALL_GROUPS: u8 = GROUP_WHEEL | GROUP_SHOP | GROUP_PAUSE | GROUP_CUTSCENE | GROUP_VEHICLE;
static GROUPS: AtomicU8 = AtomicU8::new(ALL_GROUPS);

// The HUD manager's table ("re-state.md" (a)): 16-byte entries of
// {u32 hash, u64 component} sorted by hash, "+0x20" the entries and "+0x28"
// the count.
const HUD_ENTRIES_OFF: usize = 0x20;
const HUD_COUNT_OFF: usize = 0x28;
const HUD_COUNT_MAX: u16 = 4096;
const HUD_ENTRY_LEN: usize = 16;
const HUD_ENTRY_COMP_OFF: usize = 8;
// A HUD component: "+0x34" the vis word, "+0x38" a shape word, "+0x3A" a kind
// byte.
const HUD_VIS_OFF: usize = 0x34;
const HUD_SHAPE_OFF: usize = 0x38;
const HUD_KIND_OFF: usize = 0x3A;
const HUD_KIND_STD: u8 = 2;
// "vis & 2" shown, "vis & 1" hidden: shown when neither, i.e.
// "(vis & 2) || !(vis & 1)" from "re-state.md" (a).
const VIS_SHOWN: u32 = 0x2;
const VIS_HIDDEN: u32 = 0x1;
// The three components the wheel and the shop are (joaat, re-derived).
const HUD_QUICK_SELECT: u32 = 0x2C79_0E9C;
const HUD_PAUSE_MENU: u32 = 0x01C4_6AD2;
const HUD_SHOP_MENU: u32 = 0x4CE0_2008;
// The component base's state vfunc: "lea rax,[rcx+0x18]; ret", five bytes, not
// a ".pdata" start. A component is one of the title's only when its vtable's
// "+0x28" slot holds this address.
const HUD_STD_STATE_VFN: usize = 0x04DF_8430;
const HUD_STD_STATE_VFN_BYTES: [u8; 5] = [0x48, 0x8D, 0x41, 0x18, 0xC3];
// Where in that vtable the state vfunc sits, and how many bytes of the vtable
// the check reads: the slot itself.
const HUD_VTABLE_OFF: usize = 0x28;
const HUD_VTABLE_SLOT: usize = HUD_VTABLE_OFF + 8;

// "camBaseDirector::m_RenderState" (0 rendering, up to 3 not) and "m_Paused".
const CAM_RENDER_STATE_OFF: usize = 0x258;
const CAM_PAUSED_OFF: usize = 0x25E;
const CAM_RENDER_STATE_MAX: u32 = 3;

// An entity handle: the type in bits 17-21, the pool index in the low 17.
const HANDLE_TYPE_MASK: u32 = 0x003E_0000;
const HANDLE_PED: u32 = 0x0006_0000;
const HANDLE_INDEX_MASK: u32 = 0x0001_FFFF;
const INVALID_HANDLE_INDEX: usize = 0x0001_FFFF;
// The two ped components a seat shows up in, and what they hold.
const PED_COMP_VEHICLE: usize = 0x47;
const PED_COMP_VEHICLE_ALT: usize = 0x46;
const PED_COMP_FLAGS_OFF: usize = 0x10;
const PED_COMP_VEHICLE_OFF: usize = 0x898;
const PED_IN_VEHICLE_BIT: u32 = 0x20;
const PED_COMP_ALT_FLAG_OFF: usize = 0xDB2;
const PED_COMP_ALT_VEHICLE_OFF: usize = 0xDA0;
// An entity's type byte, and the handle past its state block.
const ENTITY_TYPE_OFF: usize = 0x30;
const ENTITY_TYPE_PED: u8 = 3;
const ENTITY_TYPE_VEHICLE: u8 = 2;
const ENTITY_HANDLE_OFF: usize = 0x9C;
// The component tables' own limits.
const STRIDE_MAX: usize = 512;
const ELEM_SIZE_MAX: u64 = 0x4_0000;
const SLOT_NONE: u16 = 0xFFFF;

/// "ptr_ok": a canonical, 4-aligned user address, the rule "re-state.md" and
/// "vehicle.rs" share. It is what keeps a null, an uninitialised ".data" slot
/// or a sign-extended negative from being read through.
fn ptr_ok(at: usize) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

/// A canonical user address with no alignment claim, for a byte read: the HUD
/// component's kind byte ("+0x3A") and a camera director's "m_Paused" ("+0x25E")
/// are odd offsets, so "ptr_ok" would refuse them.
fn address_ok(at: usize) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0
}

/// Whether "at" can hold a "width"-byte word: a byte read needs only a
/// canonical address, a halfword one byte's alignment, and a 4- or 8-byte word
/// the "ptr_ok" rule the whole module shares.
fn aligned_for(at: usize, width: usize) -> bool {
    match width {
        1 => address_ok(at),
        2 => address_ok(at) && (at & 1) == 0,
        _ => ptr_ok(at),
    }
}

/// What one read of the image, and of the objects hanging off it, says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiState {
    /// The weapon / radio wheel is up and neither a pause menu nor a shop is.
    pub wheel_open: bool,
    /// A pause menu, or any front-end ("ui_frontend"), is up.
    pub pause_open: bool,
    /// The shop / store HUD component is up.
    pub shop_open: bool,
    /// The local player is in a vehicle (driver or passenger).
    pub in_vehicle: bool,
    /// A non-gameplay camera director is rendering ("re-state.md" (e)):
    /// medium confidence, a mission camera hits it too.
    pub cutscene: bool,
    /// The three HUD vis words, [quick_select, pause_menu, shop_menu]; None
    /// when this read could not find the component.
    pub vis: [Option<bool>; 3],
    /// The word each probe in "PROBES" read (the low half, for a pointer); 0
    /// when the read was refused or the pointer was not there.
    pub raw: [u32; PROBE_COUNT],
}

/// The vis slots, in "UiState::vis" order.
const VIS_QUICK_SELECT: usize = 0;
const VIS_PAUSE_MENU: usize = 1;
const VIS_SHOP_MENU: usize = 2;

impl UiState {
    /// The Context mask this state means: a cutscene first, then any menu
    /// (pause, front end, wheel, shop), then a vehicle or on foot. Single
    /// bits, the shape "input_actions::base_context" publishes.
    pub fn context(&self) -> u8 {
        if self.cutscene {
            Context::CUTSCENE
        } else if self.pause_open || self.wheel_open || self.shop_open {
            Context::MENU
        } else if self.in_vehicle {
            Context::IN_VEHICLE
        } else {
            Context::ON_FOOT
        }
    }
}

/// A guarded reader: every word the walk needs, image-resident or a heap
/// object's, is read only from memory this reader may touch, so a null, stale,
/// unmapped or out-of-image pointer is "unknown" instead of a fault.
#[derive(Clone, Copy, Debug)]
struct Mem {
    base: usize,
    len: usize,
    /// The half-open span this reader may touch. A live run passes the
    /// canonical user range and lets the loader's page check narrow it per
    /// read; the tests pass the one synthetic page they map.
    readable: (usize, usize),
}

/// The addresses a live reader may touch: the canonical user range, which the
/// loader's page check then narrows per read.
#[cfg(windows)]
const USER_RANGE: (usize, usize) = (0x1_0000, 1 << 47);
/// No title is mapped off Windows, so a live reader there touches nothing.
#[cfg(not(windows))]
const USER_RANGE: (usize, usize) = (0, 0);

impl Mem {
    /// A reader over the title image at "base", "len" bytes long.
    fn live(base: usize, len: usize) -> Mem {
        Mem {
            base,
            len,
            readable: USER_RANGE,
        }
    }

    /// "len" bytes at "at" (1 to 8), or `None` when any of them is outside what
    /// this reader may touch: a null, non-canonical, out-of-image or unmapped
    /// address stops here and never reaches a load.
    fn bytes(&self, at: usize, len: usize) -> Option<[u8; 8]> {
        if len == 0 || len > 8 {
            return None;
        }
        let (lo, hi) = self.readable;
        let end = at.checked_add(len)?;
        if at < lo || end > hi || !committed(at, len) {
            return None;
        }
        let mut out = [0u8; 8];
        for (index, slot) in out.iter_mut().take(len).enumerate() {
            // SAFETY: the range is canonical, inside this reader's span, and
            // (on Windows) the loader has just reported every page of it
            // committed and readable. Read-only: nothing is ever stored.
            *slot = unsafe { ((at + index) as *const u8).read() };
        }
        Some(out)
    }

    /// The "width"-byte little-endian word at "at", when "at" is readable and
    /// aligned for its width.
    fn word_at(&self, at: usize, width: usize) -> Option<u64> {
        if !aligned_for(at, width) {
            return None;
        }
        let bytes = self.bytes(at, width)?;
        let mut word = [0u8; 8];
        word[..width].copy_from_slice(&bytes[..width]);
        Some(u64::from_le_bytes(word))
    }

    /// Whether "len" bytes at "at" lie inside the image this reader was given:
    /// the check the vtable pointer passes before its "+0x28" slot is read, so
    /// a stale component can never steer a read into a heap object that merely
    /// looks like a vtable.
    fn in_image(&self, at: usize, len: usize) -> bool {
        at >= self.base
            && at
                .checked_add(len)
                .is_some_and(|end| end <= self.base.saturating_add(self.len))
    }

    /// Probe "name"'s word, when the read lies inside the image.
    fn probe(&self, name: &str) -> Option<u64> {
        let (index, probe) = PROBES.iter().enumerate().find(|(_, p)| p.name == name)?;
        self.word(index, probe)
    }

    /// "probe" as a pointer-sized value (0 when it was refused).
    fn pointer(&self, name: &str) -> usize {
        self.probe(name).map_or(0, |value| value as usize)
    }

    /// Probe "index"'s word, refused outside the image.
    fn word(&self, index: usize, probe: &Probe) -> Option<u64> {
        // The override is the tests' seam: a synthetic buffer cannot span the
        // title's 180 MiB of ".data". 0 means the table's own address.
        let override_rva = RVA_OVERRIDE[index].load(Ordering::Relaxed);
        let rva = if override_rva == 0 { probe.rva } else { override_rva };
        let width = usize::from(probe.width);
        let end = rva.checked_add(width)?;
        if end > self.len {
            refused(index, probe, rva, self.len);
            return None;
        }
        let at = self.base.checked_add(rva)?;
        if !aligned_for(at, width) {
            return None;
        }
        let word = self.word_at(at, width);
        if word.is_none() {
            unmapped(index, probe, rva);
        }
        word
    }

    /// A heap byte at "at", when "at" is a canonical, readable address.
    fn u8_at(&self, at: usize) -> Option<u8> {
        self.word_at(at, 1).map(|word| word as u8)
    }

    /// A heap 2-byte word at "at" ("address_ok" plus 2-byte alignment).
    fn u16_at(&self, at: usize) -> Option<u16> {
        self.word_at(at, 2).map(|word| word as u16)
    }

    /// A heap 4-byte word at "at".
    fn u32_at(&self, at: usize) -> Option<u32> {
        self.word_at(at, 4).map(|word| word as u32)
    }

    /// A heap 8-byte word at "at".
    fn u64_at(&self, at: usize) -> Option<u64> {
        self.word_at(at, 8)
    }

    /// The base of the HUD manager's sorted table, and its entry count.
    fn hud_table(&self) -> Option<(usize, usize)> {
        let mgr = self.pointer("hud_mgr");
        if !ptr_ok(mgr) {
            return None;
        }
        let entries = self.u64_at(mgr.checked_add(HUD_ENTRIES_OFF)?)? as usize;
        let count = usize::from(self.u16_at(mgr.checked_add(HUD_COUNT_OFF)?)?);
        if !(1..=usize::from(HUD_COUNT_MAX)).contains(&count) || !ptr_ok(entries) {
            return None;
        }
        Some((entries, count))
    }

    /// Whether the HUD component "hash" is drawn, from the manager's table
    /// ("mousehook.rs"'s binary search). None when the table, the hash or the
    /// component is not there.
    fn hud_shown(&self, hash: u32) -> Option<bool> {
        let (entries, count) = self.hud_table()?;
        let (mut lo, mut hi) = (0usize, count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let entry = entries.checked_add(mid.checked_mul(HUD_ENTRY_LEN)?)?;
            let found = self.u32_at(entry)?;
            match found.cmp(&hash) {
                std::cmp::Ordering::Less => lo = mid.checked_add(1)?,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    let comp = self.u64_at(entry.checked_add(HUD_ENTRY_COMP_OFF)?)? as usize;
                    return self.hud_component_shown(comp);
                }
            }
        }
        None
    }

    /// Whether a HUD component is drawn, when it is one of the title's: a
    /// pointer, its vtable's "+0x28" slot the verified state vfunc, and the
    /// component's own shape and kind as "re-state.md" (a) describes them.
    fn hud_component_shown(&self, comp: usize) -> Option<bool> {
        if !ptr_ok(comp) {
            return None;
        }
        // Hop one: the component's vtable pointer, read guarded like every
        // other word. Hop two: the vtable itself must lie inside the image
        // before its slot is read, so a stale component whose first word is a
        // heap address can never steer the walk out of the image.
        let vtable = self.u64_at(comp)? as usize;
        if !self.in_image(vtable, HUD_VTABLE_SLOT) {
            return None;
        }
        if self.u64_at(vtable.checked_add(HUD_VTABLE_OFF)?)? != (self.base + HUD_STD_STATE_VFN) as u64
        {
            return None;
        }
        if self.u8_at(comp.checked_add(HUD_KIND_OFF)?)? != HUD_KIND_STD {
            return None;
        }
        if self.u16_at(comp.checked_add(HUD_SHAPE_OFF)?)? != 0 {
            return None;
        }
        let vis = self.u32_at(comp.checked_add(HUD_VIS_OFF)?)?;
        Some(vis & VIS_SHOWN != 0 || vis & VIS_HIDDEN == 0)
    }

    /// Whether a camera director is rendering ("vehicle.rs"'s
    /// "director_rendering"): the dominant one always is.
    fn director_rendering(&self, dir: usize, dominant: usize) -> bool {
        if !ptr_ok(dir) {
            return false;
        }
        if dir == dominant {
            return true;
        }
        let (Some(state_at), Some(paused_at)) = (
            dir.checked_add(CAM_RENDER_STATE_OFF),
            dir.checked_add(CAM_PAUSED_OFF),
        ) else {
            return false;
        };
        let render_state = self.u32_at(state_at);
        let paused = self.u8_at(paused_at);
        paused == Some(0) && render_state.is_some_and(|state| state < CAM_RENDER_STATE_MAX)
    }

    /// "re-state.md" (e): a cinematic director, or a non-gameplay dominant
    /// one, is rendering.
    fn cutscene(&self) -> bool {
        let dominant = self.pointer("cam_dominant");
        self.director_rendering(self.pointer("cam_cinematic"), dominant)
            || self.director_rendering(self.pointer("cam_cinematic_alt"), dominant)
            || {
                let gameplay = self.pointer("cam_gameplay");
                ptr_ok(dominant) && ptr_ok(gameplay) && dominant != gameplay
            }
    }

    /// Whether the local player is in a vehicle ("vehicle.rs"'s
    /// "vehicle_ped_is_in"), from the ped's own components: no HUD, no seat
    /// manager, so a passenger and a driver read the same.
    fn in_vehicle(&self) -> bool {
        let player = self.pointer("local_player");
        if !ptr_ok(player) {
            return false;
        }
        let (Some(type_at), Some(handle_at)) = (
            player.checked_add(ENTITY_TYPE_OFF),
            player.checked_add(ENTITY_HANDLE_OFF),
        ) else {
            return false;
        };
        if self.u8_at(type_at) != Some(ENTITY_TYPE_PED) {
            return false;
        }
        let Some(handle) = self.u32_at(handle_at) else {
            return false;
        };
        self.ped_vehicle(handle).is_some()
    }

    /// The vehicle the ped "handle" sits in, from either component.
    fn ped_vehicle(&self, handle: u32) -> Option<usize> {
        if let Some(comp) = self.ped_comp(handle, PED_COMP_VEHICLE)
            && self
                .u32_at(comp.checked_add(PED_COMP_FLAGS_OFF)?)
                .is_some_and(|flags| flags & PED_IN_VEHICLE_BIT != 0)
        {
            let veh = self
                .u64_at(comp.checked_add(PED_COMP_VEHICLE_OFF)?)
                .map_or(0, |value| value as usize);
            if self.is_vehicle(veh) {
                return Some(veh);
            }
        }
        let comp = self.ped_comp(handle, PED_COMP_VEHICLE_ALT)?;
        if self.u8_at(comp.checked_add(PED_COMP_ALT_FLAG_OFF)?)? & 1 == 0 {
            return None;
        }
        let veh = self
            .u64_at(comp.checked_add(PED_COMP_ALT_VEHICLE_OFF)?)
            .map_or(0, |value| value as usize);
        self.is_vehicle(veh).then_some(veh)
    }

    /// Whether "veh" is a vehicle entity.
    fn is_vehicle(&self, veh: usize) -> bool {
        ptr_ok(veh)
            && veh
                .checked_add(ENTITY_TYPE_OFF)
                .and_then(|at| self.u8_at(at))
                == Some(ENTITY_TYPE_VEHICLE)
    }

    /// The ped "handle"'s component "component", through the ped component
    /// table ("vehicle.rs"'s "ped_comp").
    fn ped_comp(&self, handle: u32, component: usize) -> Option<usize> {
        if handle & HANDLE_TYPE_MASK != HANDLE_PED {
            return None;
        }
        let stride = usize::try_from(self.probe("ped_comp_stride")?).ok()?;
        let map = usize::try_from(self.probe("ped_comp_map")?).ok()?;
        let pools = usize::try_from(self.probe("ped_comp_pools")?).ok()?;
        self.ecs_slot(
            (handle & HANDLE_INDEX_MASK) as usize,
            stride,
            map,
            pools,
            component,
        )
    }

    /// One entity's component pointer out of the component tables
    /// ("vehicle.rs"'s "ecs_slot_ptr_with_size"), with the same limits.
    fn ecs_slot(
        &self,
        index: usize,
        stride: usize,
        map: usize,
        pools: usize,
        component: usize,
    ) -> Option<usize> {
        if index == INVALID_HANDLE_INDEX
            || !(1..=STRIDE_MAX).contains(&stride)
            || component >= stride
            || !ptr_ok(map)
            || !ptr_ok(pools)
        {
            return None;
        }
        let offset = index
            .checked_mul(stride)?
            .checked_add(component)?
            .checked_mul(2)?;
        let slot = self.u16_at(map.checked_add(offset)?)?;
        if slot == SLOT_NONE {
            return None;
        }
        // Each component owns a 16-byte pool entry: its element base, then its
        // element size.
        let entry = pools.checked_add(component.checked_mul(16)?)?;
        let pool_base = self.u64_at(entry)?;
        let elem_size = self.u64_at(entry.checked_add(8)?)?;
        if !(1..=ELEM_SIZE_MAX).contains(&elem_size) {
            return None;
        }
        let comp = usize::try_from(pool_base.checked_add(u64::from(slot).checked_mul(elem_size)?)?)
            .ok()?;
        ptr_ok(comp).then_some(comp)
    }
}

/// Per-probe RVA overrides: 0 means the table's own address. Only the tests
/// set them (see "Mem::word").
static RVA_OVERRIDE: [AtomicUsize; PROBE_COUNT] = [const { AtomicUsize::new(0) }; PROBE_COUNT];

/// One warning per probe, so a table row that cannot fit the image says so
/// once instead of 20 times a second.
static WARNED: [AtomicBool; PROBE_COUNT] = [const { AtomicBool::new(false) }; PROBE_COUNT];

/// One warning per probe whose own page the loader did not report committed.
static UNMAPPED: [AtomicBool; PROBE_COUNT] = [const { AtomicBool::new(false) }; PROBE_COUNT];

/// Whether the "not in game yet" line has been said: once per process, not
/// 20 times a second while the title is still on its way in.
static NOT_IN_GAME: AtomicBool = AtomicBool::new(false);

/// The image length "install" was given; 0 until then, which refuses every read.
static IMAGE_LEN: AtomicUsize = AtomicUsize::new(0);

/// One refused read: false, and a warning the first time.
fn refused(index: usize, probe: &Probe, rva: usize, len: usize) {
    if WARNED[index].swap(true, Ordering::Relaxed) {
        return;
    }
    tracing::warn!(
        name = probe.name,
        rva = format_args!("{rva:#x}"),
        width = probe.width,
        image_len = format_args!("{len:#x}"),
        "ui-state: probe outside the image, the read is refused"
    );
}

/// One refused read whose address was inside the image: the loader did not
/// report the page committed, so it was refused instead of taken.
fn unmapped(index: usize, probe: &Probe, rva: usize) {
    if UNMAPPED[index].swap(true, Ordering::Relaxed) {
        return;
    }
    tracing::warn!(
        name = probe.name,
        rva = format_args!("{rva:#x}"),
        "ui-state: the probe's page is not committed, the read is refused"
    );
}

/// The platform's answer for a range this reader's span already allowed: a
/// live run asks the loader, which checks each page's commit state, so a
/// pointer into freed or never-mapped memory is refused rather than faulted.
/// A build with no title mapped has no pages to read.
#[cfg(windows)]
fn committed(at: usize, len: usize) -> bool {
    gdk_loader::read_guarded(at, len).len() == len
}

#[cfg(not(windows))]
fn committed(_at: usize, _len: usize) -> bool {
    true
}

/// The one line a run logs while the title has not set both of its roots:
/// "hud_mgr" and "local_player" are 0 until the game is up, and every hop the
/// HUD and entity walks take starts there, so both walks are skipped instead.
fn not_in_game_once(hud: usize, player: usize) {
    if NOT_IN_GAME.swap(true, Ordering::Relaxed) {
        return;
    }
    tracing::info!(
        hud_mgr = format_args!("{hud:#x}"),
        local_player = format_args!("{player:#x}"),
        "ui-state: the title is not in game yet (its HUD manager and local player are unset); the HUD and entity walks are skipped"
    );
}

/// Reads the UI state out of the title image at "base", read-only.
///
/// The image length is the one "install" was given, so this reads nothing
/// until a switch has asked for it.
pub fn read_state(base: usize) -> UiState {
    read_in(&Mem::live(base, IMAGE_LEN.load(Ordering::Relaxed)))
}

/// "read_state" over one reader: the pure decode, with no process state but
/// the group switches and the image length.
fn read_in(mem: &Mem) -> UiState {
    let mut state = UiState::default();
    for (index, probe) in PROBES.iter().enumerate() {
        state.raw[index] = mem.word(index, probe).map_or(0, |value| value as u32);
    }
    let groups = GROUPS.load(Ordering::Relaxed);
    let flag = |name: &str| {
        PROBES
            .iter()
            .enumerate()
            .find(|(_, probe)| probe.name == name)
            .is_some_and(|(index, probe)| state.raw[index] & probe.expect != 0)
    };
    if groups & GROUP_PAUSE != 0 {
        // "re-state.md" (b): the title's own pause flag, the platform's two,
        // and the front-end byte for "any menu is up".
        state.pause_open =
            flag("menu_pause") || flag("user_pause") || flag("sys_pause") || flag("ui_frontend");
    }
    // The title sets "hud_mgr" and "local_player" when it reaches the game;
    // before that they are 0, and a walk from 0 would either stop at its first
    // hop or chase whatever an uninitialised slot happens to hold. Both walks
    // are skipped instead, once, with one line saying why.
    let hud_mgr = mem.pointer("hud_mgr");
    let player = mem.pointer("local_player");
    if hud_mgr == 0 || player == 0 {
        not_in_game_once(hud_mgr, player);
    }
    if groups & (GROUP_WHEEL | GROUP_SHOP) != 0 && hud_mgr != 0 {
        state.vis = [
            mem.hud_shown(HUD_QUICK_SELECT),
            mem.hud_shown(HUD_PAUSE_MENU),
            mem.hud_shown(HUD_SHOP_MENU),
        ];
    }
    if groups & GROUP_WHEEL != 0 {
        // "re-state.md" (a): the wheel is up, and neither a pause menu nor a
        // shop is what the quick-select component is showing.
        state.wheel_open = state.vis[VIS_QUICK_SELECT] == Some(true)
            && state.vis[VIS_PAUSE_MENU] == Some(false)
            && state.vis[VIS_SHOP_MENU] == Some(false);
    }
    if groups & GROUP_SHOP != 0 {
        state.shop_open = state.vis[VIS_SHOP_MENU] == Some(true);
    }
    if groups & GROUP_CUTSCENE != 0 {
        state.cutscene = mem.cutscene();
    }
    if groups & GROUP_VEHICLE != 0 && player != 0 {
        state.in_vehicle = mem.in_vehicle();
    }
    state
}

/// What this module last published (Context::ANY until it publishes).
static PUBLISHED: AtomicU8 = AtomicU8::new(Context::ANY);

/// Publishes "state" as the input context when "on", and returns the mask
/// published.
///
/// MACBOX_INPUT_CONTEXT=1 is the only caller that passes true; with the switch
/// off the context cell is not touched at all, so the input stack stays
/// Context::ANY (today's behaviour).
///
/// Note: the input stack's own poll re-derives the context from its installed
/// source on every reading ("input_actions::derive_context", from
/// "gameinput"'s "State::poll"), so a write from this thread would last at most
/// one poll. "install" therefore hands "derive_context" to the input stack as
/// its installed source: the poll re-derives this module's mask instead of
/// overwriting it, and both the write here and the source report the same
/// cell, which is what a live run checks against.
pub fn publish(state: &UiState, on: bool) -> Option<u8> {
    if !on {
        return None;
    }
    let bits = state.context();
    if PUBLISHED.swap(bits, Ordering::Relaxed) != bits {
        set_context(bits);
        tracing::debug!(context = bits, "ui-state: published as the input context");
    }
    Some(bits)
}

/// The mask the input stack scopes bindings by: the one this thread last read,
/// or "Context::ANY" before the first read.
///
/// This is the authoritative source "install" hands to the input stack
/// ("input_actions::install_context_source"), so the 8 ms poll re-derives the
/// same mask instead of overwriting a single write. It returns a cell: the
/// title's memory is read on this 20 Hz thread, never on the input poll.
pub fn derive_context() -> u8 {
    PUBLISHED.load(Ordering::Relaxed)
}

/// MACBOX_UI_STATE_LOG / MACBOX_INPUT_CONTEXT: "1", "on" or "true".
fn switch(name: &str) -> bool {
    matches!(
        std::env::var(name).ok().as_deref().map(str::trim),
        Some("1" | "on" | "true")
    )
}

/// The groups the profile's "[ui_state]" section leaves on.
fn groups(switches: &UiStateSwitches) -> u8 {
    let mut on = 0;
    for (bit, enabled) in [
        (GROUP_WHEEL, switches.wheel),
        (GROUP_SHOP, switches.shop),
        (GROUP_PAUSE, switches.pause),
        (GROUP_CUTSCENE, switches.cutscene),
        (GROUP_VEHICLE, switches.in_vehicle),
    ] {
        if enabled {
            on |= bit;
        }
    }
    on
}

/// Whether the HUD state vfunc still holds the five bytes "re-state.md" (a)
/// verified, so the HUD walk may trust the address it compares against.
fn hud_vfn_matches(base: usize, image_size: usize) -> bool {
    let width = HUD_STD_STATE_VFN_BYTES.len();
    let end = HUD_STD_STATE_VFN + width;
    if end > image_size {
        return false;
    }
    let Some(at) = base.checked_add(HUD_STD_STATE_VFN) else {
        return false;
    };
    // Through the same guarded reader the walks use, so the check that turns
    // the wheel and shop groups off can never be the thing that faults.
    let mem = Mem::live(base, image_size);
    mem.bytes(at, width)
        .is_some_and(|bytes| bytes[..width] == HUD_STD_STATE_VFN_BYTES)
}

/// How often the probes are read: 20 Hz, against the input stack's 125 Hz poll.
const POLL: Duration = Duration::from_millis(50);
/// At most one diagnostic line a second, and only when something changed.
const LOG_GAP: Duration = Duration::from_secs(1);

/// Starts the read-only probe thread when MACBOX_UI_STATE_LOG=1 or
/// MACBOX_INPUT_CONTEXT=1 asks for it, and does nothing at all otherwise.
///
/// "base" and "image_size" are the loader's own, and the title-hook profile
/// only calls this past its BLAKE3 and section checks, so a mismatched
/// executable never reaches these reads.
pub fn install(base: usize, image_size: usize, switches: &UiStateSwitches) {
    let log = switch("MACBOX_UI_STATE_LOG");
    let publish_to_input = switch("MACBOX_INPUT_CONTEXT");
    if !log && !publish_to_input {
        return;
    }
    GROUPS.store(groups(switches), Ordering::Relaxed);
    IMAGE_LEN.store(image_size, Ordering::Relaxed);
    if publish_to_input {
        // The authoritative source: the input poll asks this module for the
        // context instead of deriving its own, so the mask the probes read is
        // not overwritten 8 ms later. Only while MACBOX_INPUT_CONTEXT=1, and
        // "derive_context" returns a cell, so the poll never reads memory.
        install_context_source(derive_context);
    }
    if !hud_vfn_matches(base, image_size) {
        GROUPS.fetch_and(!(GROUP_WHEEL | GROUP_SHOP), Ordering::Relaxed);
        tracing::warn!(
            rva = format_args!("{HUD_STD_STATE_VFN:#x}"),
            "ui-state: the HUD state vfunc differs from the verified bytes, the wheel and shop groups stay off"
        );
    }
    println!(
        "ui-state       read-only probes on: log={log}, publish={publish_to_input}, source={}, groups={:#07b}, image={image_size:#x}",
        if publish_to_input { "ui_state" } else { "hle" },
        GROUPS.load(Ordering::Relaxed)
    );
    let spawned = std::thread::Builder::new()
        .name("macbox-ui-state".into())
        .spawn(move || poll_loop(base, log, publish_to_input));
    if let Err(e) = spawned {
        tracing::warn!(%e, "ui-state: no probe thread, the UI state stays unknown");
    }
}

/// "read_state" at 20 Hz: publishes the context and logs changes at 1 Hz.
fn poll_loop(base: usize, log: bool, publish_to_input: bool) {
    let mut logged: Option<UiState> = None;
    let mut logged_at: Option<Instant> = None;
    loop {
        let state = read_state(base);
        if log && logged != Some(state) && logged_at.is_none_or(|at| at.elapsed() >= LOG_GAP) {
            log_state(&state);
            logged = Some(state);
            logged_at = Some(Instant::now());
        }
        publish(&state, publish_to_input);
        std::thread::sleep(POLL);
    }
}

/// The diagnostic line MACBOX_UI_STATE_LOG=1 prints: the five booleans, the
/// three HUD components, then every probe's word by name.
fn log_state(state: &UiState) {
    let vis: Vec<&str> = state
        .vis
        .iter()
        .map(|shown| match shown {
            Some(true) => "1",
            Some(false) => "0",
            None => "--",
        })
        .collect();
    let words: Vec<String> = PROBES
        .iter()
        .enumerate()
        .map(|(index, probe)| word_text(probe, state.raw[index]))
        .collect();
    println!(
        "ui-state       wheel={} pause={} shop={} in_vehicle={} cutscene={} vis=[{}] {}",
        state.wheel_open,
        state.pause_open,
        state.shop_open,
        state.in_vehicle,
        state.cutscene,
        vis.join(","),
        words.join(" ")
    );
}

/// One probe's word as the log line shows it: a set flag as a boolean, a word
/// or a pointer as hex, and a medium-confidence probe's name marked.
fn word_text(probe: &Probe, word: u32) -> String {
    let name = if probe.confidence == Confidence::Medium {
        format!("{}?", probe.name)
    } else {
        probe.name.to_owned()
    };
    match probe.kind {
        Kind::Flag => format!("{name}={}", word & probe.expect != 0),
        Kind::Word | Kind::Ptr => format!("{name}={word:#x}"),
    }
}


#[cfg(test)]
mod tests {
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use super::*;

    /// The probe statics are process-wide (overrides, groups, the published
    /// mask) and the tests run in parallel threads, so every test that touches
    /// them holds this lock, and the guard restores the defaults.
    static LOCK: Mutex<()> = Mutex::new(());

    struct Guard(MutexGuard<'static, ()>);

    impl Guard {
        fn new() -> Guard {
            let lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
            reset();
            Guard(lock)
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            reset();
        }
    }

    fn reset() {
        for slot in &RVA_OVERRIDE {
            slot.store(0, Ordering::Relaxed);
        }
        for slot in &WARNED {
            slot.store(false, Ordering::Relaxed);
        }
        for slot in &UNMAPPED {
            slot.store(false, Ordering::Relaxed);
        }
        NOT_IN_GAME.store(false, Ordering::Relaxed);
        GROUPS.store(ALL_GROUPS, Ordering::Relaxed);
        PUBLISHED.store(Context::ANY, Ordering::Relaxed);
    }

    /// A page used as a synthetic image: 8-byte words, so its base and every
    /// slot in it pass "ptr_ok". Fields are written into the word that holds
    /// them, so the tests need no unsafe.
    struct Arena(Vec<u64>);

    impl Arena {
        fn new(bytes: usize) -> Arena {
            Arena(vec![0; bytes.div_ceil(8)])
        }

        fn base(&self) -> usize {
            self.0.as_ptr() as usize
        }

        fn len(&self) -> usize {
            self.0.len() * 8
        }

        /// Where "at" (an address inside this page) sits.
        fn slot(&self, at: usize) -> (usize, u32) {
            let offset = at
                .checked_sub(self.base())
                .expect("address inside the page");
            assert!(offset < self.len(), "address {at:#x} past the page");
            (offset / 8, (offset % 8) as u32 * 8)
        }

        fn put_u64(&mut self, at: usize, value: u64) {
            let (word, _) = self.slot(at);
            self.0[word] = value;
        }

        fn put_u8(&mut self, at: usize, value: u8) {
            let (word, shift) = self.slot(at);
            let mask = !(0xFFu64 << shift);
            self.0[word] = (self.0[word] & mask) | (u64::from(value) << shift);
        }

        fn put_u16(&mut self, at: usize, value: u16) {
            let (word, shift) = self.slot(at);
            let mask = !(0xFFFFu64 << shift);
            self.0[word] = (self.0[word] & mask) | (u64::from(value) << shift);
        }

        fn put_u32(&mut self, at: usize, value: u32) {
            let (word, shift) = self.slot(at);
            let mask = !(0xFFFF_FFFFu64 << shift);
            self.0[word] = (self.0[word] & mask) | (u64::from(value) << shift);
        }

        /// A reader over this page as the image, with "len" bytes of image
        /// declared: shorter than the page to put part of the mapped page
        /// outside the image, longer to put declared image past the page.
        fn reader(&self, len: usize) -> Mem {
            Mem {
                base: self.base(),
                len,
                readable: (self.base(), self.base() + self.len()),
            }
        }

        /// A reader whose image is exactly this page.
        fn mem(&self) -> Mem {
            self.reader(self.len())
        }
    }

    /// Points probe "index" at "rva" in the synthetic image (0 would mean "use
    /// the table's own address", so the tests never use it).
    fn place(index: usize, rva: usize) {
        assert_ne!(rva, 0);
        RVA_OVERRIDE[index].store(rva, Ordering::Relaxed);
    }

    #[test]
    fn decodes_every_probe_at_a_fake_base() {
        let _guard = Guard::new();
        let mut arena = Arena::new(0x400);
        let base = arena.base();
        for (index, probe) in PROBES.iter().enumerate() {
            let rva = 0x10 + index * 16;
            place(index, rva);
            // A pointer must not look readable, or the walks would chase it.
            let value: u64 = if probe.kind == Kind::Ptr {
                0x100
            } else {
                0x11 + index as u64
            };
            arena.put_u64(base + rva, value);
        }
        let state = read_in(&arena.mem());
        for (index, probe) in PROBES.iter().enumerate() {
            let value: u64 = if probe.kind == Kind::Ptr {
                0x100
            } else {
                0x11 + index as u64
            };
            let expected = if probe.width == 1 {
                (value & 0xFF) as u32
            } else {
                value as u32
            };
            assert_eq!(
                state.raw[index], expected,
                "{} reads {} bytes, table RVA {:#x}",
                probe.name, probe.width, probe.rva
            );
        }
        // Nothing reachable through those words, so every state is off.
        assert!(!state.wheel_open && !state.shop_open && !state.in_vehicle && !state.cutscene);
        assert_eq!(state.vis, [None, None, None]);
    }

    #[test]
    fn out_of_range_read_returns_false_and_warns_once() {
        let _guard = Guard::new();
        let arena = Arena::new(0x400);
        // The image stops well short of every probe's real RVA.
        let short = arena.reader(16);
        assert_eq!(read_in(&short), UiState::default(), "a refused read is false");
        for (index, probe) in PROBES.iter().enumerate() {
            assert_eq!(short.word(index, probe), None, "{}", probe.name);
        }
        // One warning per probe, not one per read.
        assert!(WARNED.iter().all(|warned| warned.load(Ordering::Relaxed)));
        assert_eq!(read_in(&short), UiState::default());
        // A read that straddles the end is refused too: the last two bytes of
        // the range are not a 4-byte word.
        let straddling = Probe {
            name: "test",
            rva: 14,
            width: 4,
            kind: Kind::Word,
            expect: 0,
            confidence: Confidence::High,
        };
        assert_eq!(short.word(0, &straddling), None);
    }

    #[test]
    fn the_walk_finds_the_wheel_and_the_shop() {
        let _guard = Guard::new();
        let mut arena = Arena::new(0x1000);
        let base = arena.base();
        // hud_mgr -> the manager at +0x100; its table at +0x200, 3 entries.
        place(4, 0x08);
        arena.put_u64(base + 0x08, (base + 0x100) as u64);
        arena.put_u64(base + 0x120, (base + 0x200) as u64);
        arena.put_u16(base + 0x128, 3);
        let vtable = (base + 0x400) as u64;
        arena.put_u64(base + 0x428, (base + HUD_STD_STATE_VFN) as u64);
        let entry = |arena: &mut Arena, slot: usize, hash: u32, comp: usize| {
            let at = base + 0x200 + slot * 16;
            arena.put_u32(at, hash);
            arena.put_u64(at + 8, (base + comp) as u64);
            // A component of the title's: state vfunc, kind 2, shape 0.
            arena.put_u64(base + comp, vtable);
            arena.put_u8(base + comp + HUD_KIND_OFF, HUD_KIND_STD);
            arena.put_u16(base + comp + HUD_SHAPE_OFF, 0);
        };
        // Sorted by hash, as the title's table is.
        entry(&mut arena, 0, HUD_PAUSE_MENU, 0x300);
        entry(&mut arena, 1, HUD_QUICK_SELECT, 0x340);
        entry(&mut arena, 2, HUD_SHOP_MENU, 0x380);

        // The wheel: shown, and neither a pause menu nor a shop is.
        arena.put_u32(base + 0x300 + HUD_VIS_OFF, VIS_HIDDEN);
        arena.put_u32(base + 0x340 + HUD_VIS_OFF, VIS_SHOWN);
        arena.put_u32(base + 0x380 + HUD_VIS_OFF, VIS_HIDDEN);
        let state = read_in(&arena.mem());
        assert_eq!(state.vis, [Some(true), Some(false), Some(false)]);
        assert!(state.wheel_open, "the quick-select component is up alone");
        assert!(!state.shop_open);

        // A shop instead: the same component way, the shop shown.
        arena.put_u32(base + 0x340 + HUD_VIS_OFF, VIS_HIDDEN);
        arena.put_u32(base + 0x380 + HUD_VIS_OFF, VIS_SHOWN);
        let state = read_in(&arena.mem());
        assert!(state.shop_open);
        assert!(!state.wheel_open, "a shop is not a wheel");

        // A pause menu over the wheel closes it, with the shop shut.
        arena.put_u32(base + 0x380 + HUD_VIS_OFF, VIS_HIDDEN);
        arena.put_u32(base + 0x300 + HUD_VIS_OFF, VIS_SHOWN);
        let state = read_in(&arena.mem());
        assert!(!state.wheel_open && !state.shop_open);
        // And the pause menu alone still closes it, even with the quick-select
        // component shown.
        arena.put_u32(base + 0x340 + HUD_VIS_OFF, VIS_SHOWN);
        let state = read_in(&arena.mem());
        assert!(state.vis[VIS_QUICK_SELECT] == Some(true));
        assert!(!state.wheel_open, "a pause menu over the wheel is not a wheel");

        // A vis word with neither bit counts as shown, as the title's own rule
        // says, so every menu up is still not a wheel.
        arena.put_u32(base + 0x300 + HUD_VIS_OFF, 0);
        arena.put_u32(base + 0x340 + HUD_VIS_OFF, 0);
        arena.put_u32(base + 0x380 + HUD_VIS_OFF, 0);
        let state = read_in(&arena.mem());
        assert_eq!(state.vis, [Some(true), Some(true), Some(true)]);
        assert!(!state.wheel_open);

        // A component whose vtable slot is not the verified vfunc is not one of
        // the title's, and a table with no such hash is not either.
        arena.put_u64(base + 0x428, 0);
        assert_eq!(read_in(&arena.mem()).vis, [None, None, None]);
        // Restoring the vfunc brings the other two back; a hash the table does
        // not hold is the only one that goes missing.
        arena.put_u64(base + 0x428, (base + HUD_STD_STATE_VFN) as u64);
        arena.put_u32(base + 0x210, 0x1234_5678);
        assert_eq!(
            read_in(&arena.mem()).vis,
            [None, Some(true), Some(true)],
            "only the re-hashed component is unknown"
        );
    }

    #[test]
    fn a_ped_in_a_vehicle_reads_in_vehicle() {
        let _guard = Guard::new();
        let mut arena = Arena::new(0x2000);
        let base = arena.base();
        let stride = 0x50usize;
        let index = 5usize;
        // The probes that hold the ECS tables.
        place(5, 0x08); // local_player
        place(6, 0x10); // ped_comp_stride
        place(7, 0x18); // ped_comp_map
        place(8, 0x20); // ped_comp_pools
        // A ped: type 3, a ped handle, pool index 5.
        let player = base + 0x500;
        arena.put_u64(base + 0x08, player as u64);
        arena.put_u8(player + ENTITY_TYPE_OFF, ENTITY_TYPE_PED);
        arena.put_u32(
            player + ENTITY_HANDLE_OFF,
            HANDLE_PED | (index as u32 & HANDLE_INDEX_MASK),
        );
        // The component table: stride, map and pools, slot 1 of component 0x47.
        arena.put_u32(base + 0x10, stride as u32);
        arena.put_u64(base + 0x18, (base + 0x600) as u64);
        arena.put_u64(base + 0x20, (base + 0x700) as u64);
        let slot = base + 0x600 + (index * stride + PED_COMP_VEHICLE) * 2;
        arena.put_u16(slot, 1);
        // The component's pool entry: element base and size, then the component.
        let entry = base + 0x700 + PED_COMP_VEHICLE * 16;
        arena.put_u64(entry, (base + 0x800) as u64);
        arena.put_u64(entry + 8, 0x100);
        let comp = base + 0x800 + 0x100;
        arena.put_u32(comp + PED_COMP_FLAGS_OFF, PED_IN_VEHICLE_BIT);
        let veh = base + 0x1500;
        arena.put_u64(comp + PED_COMP_VEHICLE_OFF, veh as u64);
        arena.put_u8(veh + ENTITY_TYPE_OFF, ENTITY_TYPE_VEHICLE);

        assert!(read_in(&arena.mem()).in_vehicle);
        assert_eq!(read_in(&arena.mem()).context(), Context::IN_VEHICLE);

        // The same ped on foot: the seat bit cleared.
        arena.put_u32(comp + PED_COMP_FLAGS_OFF, 0);
        assert!(!read_in(&arena.mem()).in_vehicle);
        // A vehicle that is not a vehicle entity is not a seat either.
        arena.put_u32(comp + PED_COMP_FLAGS_OFF, PED_IN_VEHICLE_BIT);
        arena.put_u8(veh + ENTITY_TYPE_OFF, ENTITY_TYPE_PED);
        assert!(!read_in(&arena.mem()).in_vehicle);
        // An empty slot (0xFFFF) is no component at all.
        arena.put_u8(veh + ENTITY_TYPE_OFF, ENTITY_TYPE_VEHICLE);
        arena.put_u16(slot, SLOT_NONE);
        assert!(!read_in(&arena.mem()).in_vehicle);
        // A player that is not a ped, and a handle of another entity type.
        arena.put_u16(slot, 1);
        arena.put_u8(player + ENTITY_TYPE_OFF, ENTITY_TYPE_VEHICLE);
        assert!(!read_in(&arena.mem()).in_vehicle);
        arena.put_u8(player + ENTITY_TYPE_OFF, ENTITY_TYPE_PED);
        arena.put_u32(player + ENTITY_HANDLE_OFF, HANDLE_PED ^ 0x0004_0000);
        assert!(!read_in(&arena.mem()).in_vehicle);
    }

    #[test]
    fn a_non_gameplay_camera_director_is_a_cutscene() {
        let _guard = Guard::new();
        let mut arena = Arena::new(0x1000);
        let base = arena.base();
        place(9, 0x08); // cam_dominant
        place(10, 0x10); // cam_gameplay
        place(11, 0x18); // cam_cinematic
        place(12, 0x20); // cam_cinematic_alt
        // In gameplay: the dominant director is the gameplay one, and no
        // cinematic slot is set.
        let dominant = base + 0x100;
        arena.put_u64(base + 0x08, dominant as u64);
        arena.put_u64(base + 0x10, dominant as u64);
        arena.put_u64(base + 0x18, 0);
        arena.put_u64(base + 0x20, 0);
        assert!(!read_in(&arena.mem()).cutscene);
        // The cinematic director is the one rendering: the dominant one.
        arena.put_u64(base + 0x18, dominant as u64);
        assert!(read_in(&arena.mem()).cutscene);
        // A director of its own, paused: not rendering.
        let cinematic = base + 0x300;
        arena.put_u64(base + 0x18, cinematic as u64);
        arena.put_u8(cinematic + CAM_PAUSED_OFF, 1);
        arena.put_u32(cinematic + CAM_RENDER_STATE_OFF, 0);
        assert!(!read_in(&arena.mem()).cutscene);
        // Unpaused but past the rendering state: not rendering either.
        arena.put_u8(cinematic + CAM_PAUSED_OFF, 0);
        arena.put_u32(cinematic + CAM_RENDER_STATE_OFF, CAM_RENDER_STATE_MAX);
        assert!(!read_in(&arena.mem()).cutscene);
        // Unpaused and still rendering there: a cutscene.
        arena.put_u32(cinematic + CAM_RENDER_STATE_OFF, 0);
        assert!(read_in(&arena.mem()).cutscene);
        // The alternate slot counts the same way.
        arena.put_u64(base + 0x18, 0);
        arena.put_u64(base + 0x20, cinematic as u64);
        assert!(read_in(&arena.mem()).cutscene);
        // A dominant director that is not the gameplay one is a cutscene with
        // no cinematic slot set at all.
        arena.put_u64(base + 0x20, 0);
        arena.put_u64(base + 0x08, (base + 0x400) as u64);
        assert!(read_in(&arena.mem()).cutscene);
        // The gameplay director back as the dominant one is not.
        arena.put_u64(base + 0x08, dominant as u64);
        assert!(!read_in(&arena.mem()).cutscene);
    }

    #[test]
    fn each_state_maps_to_its_context_bits() {
        let on_foot = UiState::default();
        assert_eq!(on_foot.context(), Context::ON_FOOT);
        assert_eq!(
            UiState {
                in_vehicle: true,
                ..on_foot
            }
            .context(),
            Context::IN_VEHICLE
        );
        for menu in [
            UiState {
                pause_open: true,
                ..on_foot
            },
            UiState {
                wheel_open: true,
                ..on_foot
            },
            UiState {
                shop_open: true,
                ..on_foot
            },
        ] {
            assert_eq!(menu.context(), Context::MENU);
        }
        // A cutscene wins over everything else, as the input stack wants: no
        // gameplay binding is live while one plays.
        let cutscene = UiState {
            cutscene: true,
            in_vehicle: true,
            pause_open: true,
            wheel_open: true,
            ..on_foot
        };
        assert_eq!(cutscene.context(), Context::CUTSCENE);
        // Every mask is a single bit inside Context::ANY, never ANY itself.
        for state in [on_foot, cutscene] {
            let bits = state.context();
            assert_eq!(bits & Context::ANY, bits);
            assert_ne!(bits, Context::ANY);
        }
    }

    #[test]
    fn flag_off_publishes_nothing() {
        let _guard = Guard::new();
        let menu = UiState {
            pause_open: true,
            ..UiState::default()
        };
        assert_eq!(publish(&menu, false), None);
        assert_eq!(
            PUBLISHED.load(Ordering::Relaxed),
            Context::ANY,
            "with MACBOX_INPUT_CONTEXT off the input context is untouched"
        );
        // With the switch on, the mask it publishes is the mapped one.
        assert_eq!(publish(&menu, true), Some(Context::MENU));
        assert_eq!(PUBLISHED.load(Ordering::Relaxed), Context::MENU);
        assert_eq!(publish(&UiState::default(), true), Some(Context::ON_FOOT));
    }

    #[test]
    fn a_group_the_profile_turned_off_reads_nothing() {
        let _guard = Guard::new();
        let mut arena = Arena::new(0x1000);
        let base = arena.base();
        place(0, 0x08); // menu_pause
        arena.put_u8(base + 0x08, 1);
        assert!(read_in(&arena.mem()).pause_open);
        GROUPS.store(ALL_GROUPS & !GROUP_PAUSE, Ordering::Relaxed);
        let state = read_in(&arena.mem());
        assert!(!state.pause_open, "the group is off, so it is not read");
        assert_eq!(state.raw[0], 1, "raw still shows what the probe read");
        // The profile's own section feeds the group bits.
        let switches = UiStateSwitches {
            wheel: false,
            shop: true,
            pause: false,
            cutscene: false,
            in_vehicle: true,
        };
        assert_eq!(groups(&switches), GROUP_SHOP | GROUP_VEHICLE);
        assert_eq!(groups(&UiStateSwitches::default()), ALL_GROUPS);
    }

    #[test]
    fn the_profile_section_reads_as_group_switches() {
        // The section rides the existing title-hook profile, so the switches
        // are parsed by its schema, not by one of our own.
        let doc = gdk_core::title_hooks::TitleHooksFile::parse_toml(
            "blake3 = \"ab\"\n\n[ui_state]\ncutscene = false\nin_vehicle = false\n",
        )
        .expect("a profile with a ui_state section");
        assert_eq!(groups(&doc.ui_state), GROUP_WHEEL | GROUP_SHOP | GROUP_PAUSE);
        // No section at all leaves every group on; only the switches start the
        // reads.
        let plain =
            gdk_core::title_hooks::TitleHooksFile::parse_toml("blake3 = \"ab\"\n").expect("a profile");
        assert_eq!(groups(&plain.ui_state), ALL_GROUPS);
        assert_eq!(groups(&UiStateSwitches { wheel: false, shop: false, pause: false, cutscene: false, in_vehicle: false }), 0);
    }

    #[test]
    fn a_null_root_is_not_in_game_yet_and_no_walk_runs() {
        let _guard = Guard::new();
        let mut arena = Arena::new(0x2000);
        let base = arena.base();
        place(4, 0x08); // hud_mgr
        place(5, 0x10); // local_player
        place(9, 0x18); // cam_dominant
        place(11, 0x20); // cam_cinematic
        // Both roots are 0, exactly as the live run found them, while a camera
        // director is already rendering.
        arena.put_u64(base + 0x08, 0);
        arena.put_u64(base + 0x10, 0);
        arena.put_u64(base + 0x18, (base + 0x1000) as u64);
        arena.put_u64(base + 0x20, (base + 0x1000) as u64);
        let state = read_in(&arena.mem());
        assert_eq!(state.vis, [None, None, None], "a null manager is no HUD");
        assert!(
            !state.wheel_open && !state.shop_open,
            "a HUD that is not there is no menu"
        );
        assert!(!state.in_vehicle, "a null player is no seat");
        // The camera probes do not hang off those roots, so they still read.
        assert!(state.cutscene, "the dominant cinematic director still counts");
        assert!(
            NOT_IN_GAME.load(Ordering::Relaxed),
            "the reason is logged once, not 20 times a second"
        );
    }

    #[test]
    fn a_pointer_inside_the_image_but_not_committed_is_unknown() {
        let _guard = Guard::new();
        let mut arena = Arena::new(0x1000);
        let base = arena.base();
        place(0, 0x2000); // menu_pause: inside the image, past the mapped page
        place(4, 0x08); // hud_mgr
        place(5, 0x10); // local_player
        place(11, 0x18); // cam_cinematic
        // Every root points into the image's own tail, where nothing is mapped:
        // the declared image is wider than the page the loader committed.
        let tail = (base + 0x8000) as u64;
        arena.put_u64(base + 0x08, tail);
        arena.put_u64(base + 0x10, tail);
        arena.put_u64(base + 0x18, tail);
        let wide = arena.reader(0x1_0000);
        let state = read_in(&wide);
        assert_eq!(state.vis, [None, None, None]);
        assert!(!state.in_vehicle);
        assert!(!state.cutscene);
        // The probe whose own page is unmapped is refused, and says so once.
        assert_eq!(state.raw[0], 0, "an uncommitted page reads as unknown");
        assert!(UNMAPPED[0].load(Ordering::Relaxed));
    }

    #[test]
    fn a_pointer_outside_the_image_is_unknown() {
        let _guard = Guard::new();
        let mut arena = Arena::new(0x1000);
        let base = arena.base();
        place(4, 0x08); // hud_mgr
        place(5, 0x10); // local_player
        place(11, 0x18); // cam_cinematic
        // A wild canonical address, and a sign-extended non-canonical one.
        for wild in [0x7_0000_0000u64, 0xFFFF_8000_0000_0000] {
            arena.put_u64(base + 0x08, wild);
            arena.put_u64(base + 0x10, wild);
            arena.put_u64(base + 0x18, wild);
            let state = read_in(&arena.mem());
            assert_eq!(state.vis, [None, None, None], "{wild:#x}");
            assert!(!state.in_vehicle, "{wild:#x}");
            assert!(!state.cutscene, "{wild:#x}");
            assert!(!state.wheel_open && !state.shop_open, "{wild:#x}");
        }
    }

    #[test]
    fn a_self_cycle_is_unknown_and_never_spins() {
        let _guard = Guard::new();
        let mut arena = Arena::new(0x2000);
        let base = arena.base();
        place(4, 0x08); // hud_mgr
        place(5, 0x10); // local_player
        place(6, 0x18); // ped_comp_stride
        place(7, 0x20); // ped_comp_map
        place(8, 0x28); // ped_comp_pools
        // The manager's table is the manager, and its one entry's component has
        // the component itself as its vtable.
        let mgr = base + 0x200;
        arena.put_u64(base + 0x08, mgr as u64);
        arena.put_u64(mgr + HUD_ENTRIES_OFF, mgr as u64);
        arena.put_u16(mgr + HUD_COUNT_OFF, 1);
        arena.put_u32(mgr, HUD_QUICK_SELECT);
        let comp = base + 0x400;
        arena.put_u64(mgr + HUD_ENTRY_COMP_OFF, comp as u64);
        arena.put_u64(comp, comp as u64);
        // And a ped whose component table hands back the ped itself.
        let player = base + 0x800;
        arena.put_u64(base + 0x10, player as u64);
        arena.put_u8(player + ENTITY_TYPE_OFF, ENTITY_TYPE_PED);
        arena.put_u32(player + ENTITY_HANDLE_OFF, HANDLE_PED);
        arena.put_u32(base + 0x18, 0x40); // stride
        arena.put_u64(base + 0x20, (base + 0x1000) as u64); // map
        arena.put_u64(base + 0x28, (base + 0x1400) as u64); // pools
        arena.put_u16(base + 0x1000 + PED_COMP_VEHICLE * 2, 0);
        let entry = base + 0x1400 + PED_COMP_VEHICLE * 16;
        arena.put_u64(entry, player as u64);
        arena.put_u64(entry + 8, 0x8);
        let state = read_in(&arena.mem());
        assert_eq!(
            state.vis,
            [None, None, None],
            "a vtable that is the component is not one of the title's"
        );
        assert!(
            !state.in_vehicle,
            "a component that is the ped is not a seat"
        );
    }

    #[test]
    fn a_vtable_outside_the_image_is_not_a_hud_component() {
        let _guard = Guard::new();
        let mut arena = Arena::new(0x2000);
        let base = arena.base();
        place(4, 0x08); // hud_mgr
        place(5, 0x10); // local_player
        let mgr = base + 0x100;
        arena.put_u64(base + 0x08, mgr as u64);
        arena.put_u64(base + 0x10, mgr as u64);
        arena.put_u64(mgr + HUD_ENTRIES_OFF, (base + 0x180) as u64);
        arena.put_u16(mgr + HUD_COUNT_OFF, 1);
        arena.put_u32(base + 0x180, HUD_QUICK_SELECT);
        let comp = base + 0x200;
        arena.put_u64(base + 0x188, comp as u64);
        arena.put_u8(comp + HUD_KIND_OFF, HUD_KIND_STD);
        arena.put_u16(comp + HUD_SHAPE_OFF, 0);
        arena.put_u32(comp + HUD_VIS_OFF, VIS_SHOWN);
        // The component names a vtable that is mapped and even holds the
        // verified vfunc, but it is outside the image: only the range rule can
        // refuse it, and it must.
        let outside = base + 0x800;
        arena.put_u64(comp, outside as u64);
        arena.put_u64(outside + HUD_VTABLE_OFF, (base + HUD_STD_STATE_VFN) as u64);
        // The whole page is mapped; the image is only its first 0x400 bytes.
        assert_eq!(
            read_in(&arena.reader(0x400)).vis,
            [None, None, None],
            "a vtable outside the image is not the title's"
        );
        // The same component with its vtable inside the image is one.
        arena.put_u64(comp, (base + 0x300) as u64);
        arena.put_u64(
            base + 0x300 + HUD_VTABLE_OFF,
            (base + HUD_STD_STATE_VFN) as u64,
        );
        assert_eq!(
            read_in(&arena.reader(0x400)).vis,
            [Some(true), None, None]
        );
    }
}

