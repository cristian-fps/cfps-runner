//! Switches of the layer read as it runs: set from the environment at the
//! first read, and changed with the title running through
//! `LARP_SETTINGS_LIVE` (`larp_hle::settings`, [`set`]), for an A/B in one
//! run. Each is an atomic: reading one costs a load.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// Unread (the environment is read at the first ask).
const UNREAD: u8 = 2;

pub(crate) struct Switch {
    var: &'static str,
    /// Its value with the variable unset.
    default: bool,
    state: AtomicU8,
}

impl Switch {
    const fn new(var: &'static str, default: bool) -> Self {
        Self { var, default, state: AtomicU8::new(UNREAD) }
    }

    #[inline]
    pub(crate) fn on(&self) -> bool {
        match self.state.load(Relaxed) {
            UNREAD => {
                let on = parse(std::env::var_os(self.var).as_deref().and_then(|v| v.to_str()), self.default);
                // Only if still unread: a live change ([`set`]) made meanwhile wins.
                match self.state.compare_exchange(UNREAD, u8::from(on), Relaxed, Relaxed) {
                    Ok(_) => on,
                    Err(now) => now == 1,
                }
            }
            s => s == 1,
        }
    }
}

fn parse(value: Option<&str>, default: bool) -> bool {
    match value.map(str::trim) {
        None => default,
        Some(v) => !(v == "0" || v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("false")),
    }
}

/// `LARP_PREMAKE_COPIES` (on): `crate::descriptor::host`.
pub(crate) static PREMAKE_COPIES: Switch = Switch::new("LARP_PREMAKE_COPIES", true);
/// `LARP_MIRROR_DEDUP` (on): `crate::host`.
pub(crate) static MIRROR_DEDUP: Switch = Switch::new("LARP_MIRROR_DEDUP", true);

/// `LARP_PREMAKE_MIP_TEXTURES` (on): `crate::mips`.
pub(crate) static PREMAKE_MIP_TEXTURES: Switch = Switch::new("LARP_PREMAKE_MIP_TEXTURES", true);

/// `LARP_HEAP_SPARES` (on): `crate::heaps`. An empty heap of placed buffers of the PC's memory
/// is released only after 5 s unused, not at once, so later frames cut from it instead of
/// making one again.
pub(crate) static HEAP_SPARES: Switch = Switch::new("LARP_HEAP_SPARES", true);

/// `LARP_RESOURCE_POOL` (off): `crate::respool`. A committed buffer let go after its
/// submissions waits in a pool by description, and a later asking for the same takes it
/// instead of having the driver make one.
pub(crate) static RESOURCE_POOL: Switch = Switch::new("LARP_RESOURCE_POOL", false);

static ALL: [&Switch; 5] = [&PREMAKE_COPIES, &MIRROR_DEDUP, &PREMAKE_MIP_TEXTURES, &HEAP_SPARES, &RESOURCE_POOL];

/// Sets the switch of variable `var` to `value` as the environment would;
/// false if no switch reads `var`.
pub fn set(var: &str, value: &str) -> bool {
    let Some(s) = ALL.iter().find(|s| s.var == var) else { return false };
    let on = parse(Some(value), s.default);
    s.state.store(u8::from(on), Relaxed);
    tracing::info!(on, "live switch: {var}");
    true
}
