//! Text offsets: rounding to characters, and conversion between UTF-8 bytes
//! and the UTF-16 units some platforms count in.

/// `offset` rounded down to a character boundary inside `text`.
pub fn floor_boundary(text: &str, offset: usize) -> usize {
    let mut at = offset.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// A byte offset as UTF-16 code units (rounded down to a character).
pub fn utf16_from_utf8(text: &str, offset: usize) -> usize {
    text[..floor_boundary(text, offset)].encode_utf16().count()
}

/// A UTF-16 offset as bytes. Inside a surrogate pair it rounds down; past
/// the end it is the end.
pub fn utf8_from_utf16(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        units += c.len_utf16();
        if units > offset {
            return at;
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_convert_and_round_down() {
        let t = "a한😀b";
        let pairs = [(0, 0), (1, 1), (4, 2), (8, 4), (9, 5)];
        for (utf8, utf16) in pairs {
            assert_eq!(utf16_from_utf8(t, utf8), utf16);
            assert_eq!(utf8_from_utf16(t, utf16), utf8);
        }
        assert_eq!(utf8_from_utf16(t, 3), 4, "inside the surrogate pair");
        assert_eq!(utf16_from_utf8(t, 6), 2, "inside the emoji's bytes");
        assert_eq!(utf8_from_utf16(t, 99), t.len());
        assert_eq!(floor_boundary(t, 3), 1);
    }
}
