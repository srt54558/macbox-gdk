//! mac: user-kept shader hash lists that pick extra pipelines for the
//! output-resolution overlays (`MACBOX_WIRE_OVERLAY_EXTRA_SHADERS`,
//! `MACBOX_HAIR_OVERLAY_SHADERS`).
//!
//! A list is a text file the user keeps outside the repository (this crate
//! ships none). Each line names one shader hash as MacBox logs it (the 16
//! hex digits of `shader translated ... hash=`: the first 8 bytes of the
//! container's BLAKE3), optionally with a `0x` prefix; a pipeline is picked
//! when any of its stages has that hash. `first+pixel` names a pair: only a
//! pipeline whose first (vertex or mesh) program and pixel program are
//! those two. `#` starts a comment; anything after the first whitespace is
//! a note and is ignored. The variables take one path or several joined
//! by `,`; a POSIX path is read through Wine's `Z:` drive.

use std::collections::HashSet;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ShaderList {
    any: HashSet<u64>,
    pairs: HashSet<(u64, u64)>,
}

fn parse_hash(s: &str) -> Option<u64> {
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if s.is_empty() || s.len() > 16 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(s, 16).ok()
}

impl ShaderList {
    /// The list in `text`, and the 1-based numbers of lines that name no
    /// hash (blank and comment lines aside).
    pub(crate) fn parse(text: &str) -> (ShaderList, Vec<usize>) {
        let mut list = ShaderList::default();
        let mut bad = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some(word) = line.split_whitespace().next() else { continue };
            let ok = match word.split_once('+') {
                Some((a, b)) => parse_hash(a).zip(parse_hash(b)).map(|pair| list.pairs.insert(pair)).is_some(),
                None => parse_hash(word).map(|h| list.any.insert(h)).is_some(),
            };
            if !ok {
                bad.push(i + 1);
            }
        }
        (list, bad)
    }

    pub(crate) fn len(&self) -> usize {
        self.any.len() + self.pairs.len()
    }

    /// Whether a pipeline made of these stage hashes (logged form) is
    /// picked: `first` is its vertex or mesh program, `pixel` its pixel
    /// program, `others` any other stage.
    pub(crate) fn matches(&self, first: &str, pixel: Option<&str>, others: &[&str]) -> bool {
        let f = parse_hash(first);
        let p = pixel.and_then(parse_hash);
        let any = |h: Option<u64>| h.is_some_and(|h| self.any.contains(&h));
        any(f) || any(p) || others.iter().any(|o| any(parse_hash(o))) || f.zip(p).is_some_and(|pair| self.pairs.contains(&pair))
    }

    /// The lists at the paths in environment variable `var` (several
    /// joined by `,`), merged; `None` when it is unset, or names nothing
    /// readable (each said once).
    pub(crate) fn from_env(var: &str) -> Option<ShaderList> {
        let value = std::env::var(var).ok().filter(|v| !v.trim().is_empty())?;
        let mut list = ShaderList::default();
        for path in value.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let path = host_path(path);
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    tracing::warn!(var, path = %path.display(), error = %e, "metal: shader list unreadable; ignored");
                    continue;
                }
            };
            let (part, bad) = ShaderList::parse(&text);
            if !bad.is_empty() {
                tracing::warn!(var, path = %path.display(), lines = ?bad, "metal: shader list lines that name no hash; skipped");
            }
            list.any.extend(part.any);
            list.pairs.extend(part.pairs);
        }
        if list.len() == 0 {
            tracing::warn!(var, "metal: shader list names no shader; ignored");
            return None;
        }
        tracing::warn!(var, entries = list.len(), "metal: shader list loaded");
        Some(list)
    }
}

/// A path as the title's process can open it: a POSIX `/...` path is the
/// host's, which Wine shows as drive `Z:`.
pub(crate) fn host_path(path: &str) -> std::path::PathBuf {
    if cfg!(windows) && path.starts_with('/') { format!("Z:{path}").into() } else { path.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "0123456789abcdef";
    const B: &str = "fedcba9876543210";
    const C: &str = "0011223344556677";

    #[test]
    fn lines_name_hashes_pairs_and_notes() {
        let text = format!("# local list\n\n{A}  a note\n0x{C} # tail comment\n{A}+{B}\nnot-a-hash\n{A}+zz\n12345678901234567\n");
        let (list, bad) = ShaderList::parse(&text);
        assert_eq!(list.len(), 3);
        assert_eq!(bad, vec![6, 7, 8]);
    }

    #[test]
    fn single_hashes_match_any_stage_and_pairs_only_both() {
        let (list, _) = ShaderList::parse(&format!("{C}\n{A}+{B}\n"));
        assert!(list.matches(C, None, &[]), "first program");
        assert!(list.matches("8899aabbccddeeff", Some(C), &[]), "pixel program");
        assert!(list.matches("8899aabbccddeeff", None, &[C]), "another stage");
        assert!(list.matches(A, Some(B), &[]), "the pair");
        assert!(!list.matches(A, None, &[]), "half a pair");
        assert!(!list.matches(B, Some(A), &[]), "the pair reversed");
        assert!(!list.matches("8899aabbccddeeff", Some("8899aabbccddeeff"), &[]));
    }

    #[test]
    fn hashes_compare_as_numbers_not_text() {
        let (list, _) = ShaderList::parse("0X0123456789ABCDEF\n");
        assert!(list.matches(A, None, &[]));
    }
}
