//! Pointer slots and code entries of a mapped image, checked before use.
//!
//! A title sometimes reaches a function through an 8-byte pointer in a
//! non-executable section rather than by importing or exporting it (the UI
//! runtime asking a title function where a movie lives is one). These are the
//! checks a profile's `movie_slot`/`class_lookup` sites get, kept apart from
//! the mapping itself so they can be exercised on a plain byte buffer.
//!
//! Provenance: the conventions here follow the LarpCity "larp" project
//! (LarpCity, CNF, Darner; GPL-3.0-or-later) — a slot is read, verified to
//! point at code of the image, and only then replaced. Re-implemented with
//! this crate's idioms; no code copied, and no GPL-2.0-only (XCL) code
//! consulted.

/// The width of a pointer slot.
pub const POINTER_BYTES: usize = 8;

/// Why an address in an image could not be read, checked or written.
#[derive(Debug, thiserror::Error)]
pub enum SlotError {
    #[error("{0:#x} is outside the image")]
    OutsideImage(usize),
    #[error("the pointer slot at {0:#x} is not 8-byte aligned")]
    Misaligned(usize),
    #[error("the pointer slot at {0:#x} is not in a data section")]
    NotData(usize),
    #[error("{0:#x} is not in a code section")]
    NotCode(usize),
    #[error("the pointer slot at {slot:#x} holds {found:#x}, not the expected {expected:#x}")]
    Unexpected {
        slot: usize,
        found: usize,
        expected: usize,
    },
    #[error("the bytes at {0:#x} are not the expected entry")]
    EntryMismatch(usize),
    #[error("the page of the slot at {rva:#x} could not be made writable: {error}")]
    Unwritable {
        rva: usize,
        error: std::io::Error,
    },
}

/// The word at `rva` of `bytes`, which hold the slot (the mapped image, or a
/// copy of it in a test).
pub fn word_at(bytes: &[u8], rva: usize) -> Result<u64, SlotError> {
    let end = rva.checked_add(POINTER_BYTES).ok_or(SlotError::OutsideImage(rva))?;
    let word = bytes.get(rva..end).ok_or(SlotError::OutsideImage(rva))?;
    Ok(u64::from_le_bytes(word.try_into().expect("8 bytes")))
}

/// Writes `value` at `rva` of `bytes`, which hold the slot and must be
/// writable (a mapped page we just unprotected, or a copy in a test).
pub fn put_word(bytes: &mut [u8], rva: usize, value: u64) -> Result<(), SlotError> {
    let end = rva.checked_add(POINTER_BYTES).ok_or(SlotError::OutsideImage(rva))?;
    let word = bytes.get_mut(rva..end).ok_or(SlotError::OutsideImage(rva))?;
    word.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

/// Checks that `value`, the word of the slot at `slot_rva`, is the address the
/// profile expects: `expected_rva` of the image mapped at `image_base`, which
/// must lie inside the image. Returns that address.
pub fn check_slot(
    slot_rva: usize,
    value: u64,
    image_base: usize,
    image_size: usize,
    expected_rva: usize,
) -> Result<usize, SlotError> {
    let outside = || SlotError::OutsideImage(expected_rva);
    let expected = image_base
        .checked_add(expected_rva)
        .filter(|_| expected_rva < image_size)
        .ok_or_else(outside)?;
    if value != expected as u64 {
        return Err(SlotError::Unexpected {
            slot: slot_rva,
            found: value as usize,
            expected,
        });
    }
    Ok(expected)
}

/// Checks the first bytes of the code entry at `rva` against the profile's.
pub fn check_entry(rva: usize, found: &[u8], expected: &[u8]) -> Result<(), SlotError> {
    if found != expected {
        return Err(SlotError::EntryMismatch(rva));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: usize = 0x1_4000_0000;
    const SIZE: usize = 0x1000;
    const SLOT: usize = 0x0200;
    const CODE: usize = 0x0100;

    /// A fake image with the slot pointing at `CODE`.
    fn image() -> Vec<u8> {
        let mut bytes = vec![0u8; SIZE];
        put_word(&mut bytes, SLOT, (BASE + CODE) as u64).unwrap();
        bytes[CODE..CODE + 4].copy_from_slice(&[0x56, 0x57, 0x53, 0x48]);
        bytes
    }

    #[test]
    fn a_slot_holding_the_expected_address_is_accepted() {
        let bytes = image();
        let value = word_at(&bytes, SLOT).unwrap();
        assert_eq!(check_slot(SLOT, value, BASE, SIZE, CODE).unwrap(), BASE + CODE);
        assert!(
            check_entry(CODE, &bytes[CODE..CODE + 4], &[0x56, 0x57, 0x53, 0x48]).is_ok()
        );
    }

    #[test]
    fn a_slot_holding_another_address_is_rejected() {
        let mut bytes = image();
        // Inside the image, but not the address the profile names.
        put_word(&mut bytes, SLOT, (BASE + CODE + 0x10) as u64).unwrap();
        let value = word_at(&bytes, SLOT).unwrap();
        assert!(matches!(
            check_slot(SLOT, value, BASE, SIZE, CODE),
            Err(SlotError::Unexpected { slot: SLOT, expected, .. }) if expected == BASE + CODE
        ));
        // Outside the image altogether: never dereferenced, refused.
        put_word(&mut bytes, SLOT, 0xDEAD_BEEF).unwrap();
        let value = word_at(&bytes, SLOT).unwrap();
        assert!(matches!(
            check_slot(SLOT, value, BASE, SIZE, CODE),
            Err(SlotError::Unexpected { .. })
        ));
        // An expectation outside the image cannot be met by anything.
        assert!(matches!(
            check_slot(SLOT, value, BASE, SIZE, SIZE),
            Err(SlotError::OutsideImage(_))
        ));
    }

    #[test]
    fn an_entry_with_other_bytes_is_rejected() {
        let bytes = image();
        assert!(matches!(
            check_entry(CODE, &bytes[CODE..CODE + 4], &[0x56, 0x57, 0x53, 0x49]),
            Err(SlotError::EntryMismatch(rva)) if rva == CODE
        ));
        // A site past the end reads nothing and is refused.
        assert!(matches!(word_at(&bytes, SIZE), Err(SlotError::OutsideImage(_))));
    }

    #[test]
    fn swapping_and_restoring_the_slot_word_round_trips() {
        let mut bytes = image();
        let hook = 0x1_5000_1234u64;
        let original = word_at(&bytes, SLOT).unwrap();
        assert_eq!(check_slot(SLOT, original, BASE, SIZE, CODE).unwrap(), BASE + CODE);
        put_word(&mut bytes, SLOT, hook).unwrap();
        assert_eq!(word_at(&bytes, SLOT).unwrap(), hook);
        put_word(&mut bytes, SLOT, original).unwrap();
        assert_eq!(word_at(&bytes, SLOT).unwrap(), original);
    }
}
