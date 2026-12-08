//! PC identifier and the first-start settings.
//!
//! Every start writes one line to the log naming the kind of PC (card, its VRAM, the
//! processor and the RAM), so a report says at a glance what it was measured on. The first
//! start, when `settings.ini` does not exist yet, also puts in the file the settings measured
//! for that kind of card instead of the title's defaults. Only cards with a measured profile
//! get one; the others keep the defaults. `LARP_NO_FIRST_START_TUNE=1` keeps the defaults.

/// What the runner knows of the PC.
#[derive(Clone, Debug, Default)]
pub struct Pc {
    pub gpu: String,
    pub vendor: u32,
    pub vram_mb: u64,
    pub cpu: String,
    pub ram_gib: u64,
}

const NVIDIA: u32 = 0x10de;
const AMD: u32 = 0x1002;
const INTEL: u32 = 0x8086;

impl Pc {
    pub fn detect() -> Self {
        let (gpu, vendor, vram_mb) = larp_gpu::pc_adapter()
            .map(|a| (a.name, a.vendor, a.vram_mb))
            .unwrap_or_else(|| ("unknown card".to_owned(), 0, 0));
        Self { gpu, vendor, vram_mb, cpu: cpu_name().unwrap_or_else(|| "unknown CPU".to_owned()), ram_gib: ram_gib() }
    }

    /// Short identifier of the kind of PC, e.g. `nvidia-rtx-10gb`.
    pub fn id(&self) -> String {
        let vendor = match self.vendor {
            NVIDIA => "nvidia",
            AMD => "amd",
            INTEL => "intel",
            _ => "other",
        };
        let family = if self.vendor == NVIDIA && self.gpu.to_ascii_uppercase().contains("RTX") { "-rtx" } else { "" };
        format!("{vendor}{family}-{}gb", vram_tier(self.vram_mb))
    }

    /// The settings put in a new `settings.ini` for this PC, and the profile's name.
    pub fn first_start(&self) -> Option<(&'static str, &'static [(&'static str, &'static str)])> {
        let rtx = self.vendor == NVIDIA && self.gpu.to_ascii_uppercase().contains("RTX");
        match (rtx, vram_tier(self.vram_mb)) {
            (true, t) if t >= 10 => Some(("RTX, 10 GB or more (measured on an RTX 3080 10 GB)", RTX_10GB)),
            (true, 8) => Some(("RTX, 8 GB (DLSS only, no frame generation)", RTX_8GB)),
            _ => None,
        }
    }
}

/// Dedicated VRAM rounded to the size a card is sold as (a 10 GB card reports ~10 000 MB).
fn vram_tier(mb: u64) -> u64 {
    match mb {
        0 => 0,
        m if m < 5_500 => 4,
        m if m < 7_000 => 6,
        m if m < 9_500 => 8,
        m if m < 11_500 => 10,
        m if m < 14_000 => 12,
        m if m < 18_000 => 16,
        m if m < 22_000 => 20,
        _ => 24,
    }
}

/// Measured on an RTX 3080 10 GB at 1080p, starting the game with them: 8.55 GB of VRAM,
/// 21-23 real fps with frame generation 3x. Higher (ultra lighting or shadows, high mirror or
/// texture streaming) passed 9.3 GB at start and dropped to 3-20 fps.
const RTX_10GB: &[(&str, &str)] = &[
    ("upscaler", "dlss"),
    ("upscaler_mode", "quality"),
    ("frame_generation", "3x"),
    ("frame_generator", "mvfg"),
    ("reflex", "boost"),
    ("directional_shadow_quality", "high"),
    ("rt_directional_shadows", "high"),
    ("local_shadow_quality", "high"),
    ("shadow_soft_shadows", "high"),
    ("global_illumination_quality", "high"),
    ("lighting_quality", "high"),
    ("reflection_quality", "high"),
    ("subsurface_scatter_quality", "high"),
    ("bvh_quality", "high"),
    ("timecycle_quality", "high"),
    ("particle_quality", "high"),
    ("tessellation", "high"),
    ("fur_display_quality", "high"),
    ("pom_quality", "high"),
    ("shadow_alpha_shadow_quality", "high"),
    ("shadow_grass_shadows", "high"),
    ("tree_quality", "high"),
    ("mirror_quality", "medium"),
    ("texture_streaming_quality", "medium"),
];

/// Not measured: only the upscaler, which lowers the card's work; frame generation costs ~1 GB.
const RTX_8GB: &[(&str, &str)] = &[("upscaler", "dlss"), ("upscaler_mode", "quality")];

/// `text` with each `key = value` line of `sets` given its value. Keys not in the text are left out.
pub fn tune(text: &str, sets: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let eol = &line[body.len()..];
        let set = (!body.trim_start().starts_with(';'))
            .then(|| body.split_once('='))
            .flatten()
            .and_then(|(k, _)| sets.iter().find(|(s, _)| *s == k.trim()));
        match set {
            Some((k, v)) => {
                out.push_str(k);
                out.push_str(" = ");
                out.push_str(v);
                out.push_str(eol);
            }
            None => out.push_str(line),
        }
    }
    out
}

/// The defaults' text tuned for this PC when it has a measured profile.
pub fn first_start_text(defaults: String, pc: &Pc) -> String {
    if std::env::var("LARP_NO_FIRST_START_TUNE").is_ok_and(|v| v.trim() == "1") {
        return defaults;
    }
    match pc.first_start() {
        Some((name, sets)) => {
            println!("settings       first start: settings for {} ({name})", pc.id());
            tune(&defaults, sets)
        }
        None => {
            println!("settings       first start: no measured profile for {}, the defaults are kept", pc.id());
            defaults
        }
    }
}

#[cfg(windows)]
fn cpu_name() -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows_sys::core::w;
    let mut buf = [0u16; 128];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: the buffer and its size in bytes are given; Windows writes a terminated string.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]).trim().to_owned())
}

#[cfg(not(windows))]
fn cpu_name() -> Option<String> {
    None
}

#[cfg(windows)]
fn ram_gib() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut mem = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: `dwLength` is the struct's size and Windows fills it.
    if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
        // Rounded up: a 32 GB PC reports a little under 32 GiB.
        (mem.ullTotalPhys + (1 << 29)) >> 30
    } else {
        0
    }
}

#[cfg(not(windows))]
fn ram_gib() -> u64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(gpu: &str, vendor: u32, vram_mb: u64) -> Pc {
        Pc { gpu: gpu.into(), vendor, vram_mb, ..Default::default() }
    }

    #[test]
    fn names_the_kind_of_pc() {
        assert_eq!(pc("NVIDIA GeForce RTX 3080", NVIDIA, 10_053).id(), "nvidia-rtx-10gb");
        assert_eq!(pc("NVIDIA GeForce GTX 1080 Ti", NVIDIA, 11_049).id(), "nvidia-10gb");
        assert_eq!(pc("AMD Radeon RX 7900 XTX", AMD, 24_560).id(), "amd-24gb");
        assert_eq!(pc("NVIDIA GeForce RTX 4060", NVIDIA, 7_948).id(), "nvidia-rtx-8gb");
    }

    #[test]
    fn only_measured_cards_get_a_profile() {
        assert!(pc("NVIDIA GeForce RTX 3080", NVIDIA, 10_053).first_start().is_some_and(|p| p.1 == RTX_10GB));
        assert!(pc("NVIDIA GeForce RTX 4090", NVIDIA, 24_564).first_start().is_some_and(|p| p.1 == RTX_10GB));
        assert!(pc("NVIDIA GeForce RTX 3070", NVIDIA, 8_000).first_start().is_some_and(|p| p.1 == RTX_8GB));
        assert!(pc("NVIDIA GeForce RTX 3050", NVIDIA, 6_000).first_start().is_none());
        assert!(pc("AMD Radeon RX 6800 XT", AMD, 16_368).first_start().is_none());
    }

    #[test]
    fn tune_sets_only_the_given_keys_and_keeps_comments() {
        let text = "; upscaler = x\r\nupscaler = default\r\nframe_generation = default\nlanguage = default\n";
        let out = tune(text, &[("upscaler", "dlss"), ("frame_generation", "3x"), ("missing", "1")]);
        assert_eq!(out, "; upscaler = x\r\nupscaler = dlss\r\nframe_generation = 3x\nlanguage = default\n");
    }
}
