//! The translations cached before the port of larpcity/larp@3782be1 (exact wave32 forms for
//! reflection, probe and shadow passes) stay usable on 32-lane hosts.
//!
//! The translator's identity (`crate::shader_cache`'s `build`) is the hash of every source of
//! `larp_shader` and of `shader_cache.rs`, so the port (`alike.rs`, `by_hash.rs`, one line of
//! `lower.rs`) changed every key: a run held at its menu until the whole list of earlier runs
//! was translated again (88,825 pipelines, about 5 hours). Translated before and after with
//! the whole list of a run (`larp translate`, 32-lane host), 12 programs of 19,069 came out
//! different, every one named in `larp_shader`'s `by_hash/carried.rs`, which puts them apart
//! in their keys. So the identity is hashed from the sources as they were before the port,
//! where:
//! - the host runs waves of 32 (the comparison's; on others every key changes as before), and
//! - the four files are byte for byte as the port left them ([`AFTER`]): any later change to
//!   them, or to this crate's use of them, changes the identity as any change does.

use std::borrow::Cow;

const BEFORE_ALIKE: &str = include_str!("shader_carry/alike.rs.before");
const BEFORE_BY_HASH: &str = include_str!("shader_carry/by_hash.rs.before");
const NOW_ALIKE: &str = include_str!("../../larp-shader/src/emit/alike.rs");
const NOW_BY_HASH: &str = include_str!("../../larp-shader/src/emit/by_hash.rs");
const NOW_LOWER: &str = include_str!("../../larp-shader/src/emit/lower.rs");
const NOW_CACHE: &str = include_str!("shader_cache.rs");
/// The one line of `lower.rs` the port changed, now and before.
const LOWER: [&str; 2] = ["?.branches_around(p, st, needs);", "?.branches_around(st, needs);"];
/// The one line of `shader_cache.rs` that reads these sources, now and before.
const CACHE: [&str; 2] = [
    "for source in crate::shader_carry::sources(larp_shader::emit::host_uses_wave32()) {",
    "for source in larp_shader::sources().iter().copied().chain([include_str!(\"shader_cache.rs\")]) {",
];
/// BLAKE3 of `alike.rs`, `by_hash.rs`, `lower.rs` and `shader_cache.rs` as the port left them.
const AFTER: [&str; 4] = [
    "8db897501987bd29fb017dc188aa35640668f6b2350aa50b1ad0d24a241e3e06",
    "bd0fd955acd0280c53e0e54640a8ad311977f44b4b8f529c652b416ccdfd087e",
    "4e444aa4a295ec75245079459558edaac07b616f2c3f8f6a1cbc802505256bf2",
    "073ca4b9e4c9c5c743e602aafed32f10e7bd8a2fbaaec58c446bfce478273d24",
];

/// The texts the translator's identity is hashed from, in order: `larp_shader::sources` and
/// `shader_cache.rs`, as they were before the port where that holds (module comment).
pub(crate) fn sources(wave32: bool) -> Vec<Cow<'static, str>> {
    let now = larp_shader::sources().iter().copied().chain([NOW_CACHE]);
    if !wave32 || !as_ported() {
        return now.map(Cow::Borrowed).collect();
    }
    now.map(|s| {
        if s == NOW_ALIKE {
            Cow::Borrowed(BEFORE_ALIKE)
        } else if s == NOW_BY_HASH {
            Cow::Borrowed(BEFORE_BY_HASH)
        } else if s == NOW_LOWER {
            Cow::Owned(NOW_LOWER.replacen(LOWER[0], LOWER[1], 1))
        } else if s == NOW_CACHE {
            Cow::Owned(NOW_CACHE.replacen(CACHE[0], CACHE[1], 1))
        } else {
            Cow::Borrowed(s)
        }
    })
    .collect()
}

fn as_ported() -> bool {
    let digests = [NOW_ALIKE, NOW_BY_HASH, NOW_LOWER, NOW_CACHE].map(|s| blake3::hash(s.as_bytes()).to_hex().to_string());
    let same = digests.iter().zip(AFTER).all(|(d, a)| d == a)
        && NOW_LOWER.matches(LOWER[0]).count() == 1
        && NOW_CACHE.matches(CACHE[0]).count() == 1;
    if same {
        tracing::info!("shader cache: translations cached before the port of larpcity/larp@3782be1 are kept (12 made again)");
    }
    same
}

#[cfg(test)]
mod tests {
    #[test]
    fn digests_of_the_port() {
        let digests = [super::NOW_ALIKE, super::NOW_BY_HASH, super::NOW_LOWER, super::NOW_CACHE]
            .map(|s| blake3::hash(s.as_bytes()).to_hex().to_string());
        println!("AFTER = {digests:?}");
        assert_eq!(digests, super::AFTER.map(str::to_owned), "update AFTER only for the port it names");
    }

    /// `LARP_CARRY_BEFORE=<dir>` holding `lower.rs` and `shader_cache.rs` as they were before
    /// the port (`git show bf24de5:...`): the texts rebuilt are those, byte for byte.
    #[test]
    fn rebuilt_as_before() {
        let Some(dir) = std::env::var_os("LARP_CARRY_BEFORE") else { return };
        let dir = std::path::PathBuf::from(dir);
        let texts = super::sources(true);
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        let lower = super::NOW_LOWER.replacen(super::LOWER[0], super::LOWER[1], 1);
        let cache = super::NOW_CACHE.replacen(super::CACHE[0], super::CACHE[1], 1);
        assert_eq!(lower, read("lower.rs"));
        assert_eq!(cache, read("shader_cache.rs"));
        assert!(texts.iter().any(|t| *t == lower) && texts.iter().any(|t| *t == cache));
        assert!(texts.iter().any(|t| *t == super::BEFORE_ALIKE) && texts.iter().any(|t| *t == super::BEFORE_BY_HASH));
        assert_eq!(texts.len(), larp_shader::sources().len() + 1);
    }
}
