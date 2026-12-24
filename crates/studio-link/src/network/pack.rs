//! Files on their way from a Cornera logger (`internal/pack` in mako-hub):
//! Zstandard around pieces of the file, with a checksum at the end. This only
//! knows the plain pieces, and never asks for others.

use std::io::Read;

const MAGIC: &[u8] = b"MAKO\x01";
const PLAIN: u8 = 0;
const END: u8 = 2;
/// The largest file. Loggers start a new one long before.
pub const LIMIT: usize = 64 << 20;
/// How far back Zstandard may look, so that nobody can fill the memory.
const WINDOW: u64 = 8 << 20;

/// The file, or nothing if it is not the one that was packed.
pub fn unpack(packed: &[u8]) -> Option<Vec<u8>> {
    let decoder =
        ruzstd::decoding::StreamingDecoder::new_with_max_window_size(packed, WINDOW).ok()?;
    let mut content = Vec::new();
    let most = 2 * LIMIT;
    decoder
        .take(most as u64)
        .read_to_end(&mut content)
        .ok()
        .filter(|it| *it < most)?;
    let mut rest = content.strip_prefix(MAGIC)?;
    let mut file = Vec::new();
    loop {
        let (kind, after) = rest.split_first()?;
        match *kind {
            PLAIN => {
                let (length, after) = number(after)?;
                let (piece, after) = after.split_at_checked(length)?;
                file.extend_from_slice(piece);
                rest = after;
            }
            END => return (after == checksum(&file).to_be_bytes()).then_some(file),
            _ => return None,
        }
        if file.len() > LIMIT {
            return None;
        }
    }
}

/// Seven bits in each byte, the last ones first.
fn number(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let mut value = 0;
    for (index, byte) in bytes.iter().enumerate().take(5) {
        value |= usize::from(byte & 0x7f) << (7 * index);
        if *byte < 0x80 {
            return Some((value, &bytes[index + 1..]));
        }
    }
    None
}

/// CRC-64 of ECMA-182.
fn checksum(bytes: &[u8]) -> u64 {
    const TABLE: [u64; 256] = {
        let mut table = [0; 256];
        let mut index = 0;
        while index < 256 {
            let mut value = index as u64;
            let mut bit = 0;
            while bit < 8 {
                let odd = value & 1 == 1;
                value >>= 1;
                if odd {
                    value ^= 0xc96c_5795_d787_0f42;
                }
                bit += 1;
            }
            table[index] = value;
            index += 1;
        }
        table
    };
    let next = |sum: u64, byte: &u8| TABLE[usize::from(sum as u8 ^ byte)] ^ (sum >> 8);
    !bytes.iter().fold(!0, next)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by mako-hub out of "a recording".
    const PACKED: &str = "28b52ffd0000d900004d414b4f01000b61207265636f7264696e6702e585102aa12083a6";

    #[test]
    fn unpacks_what_a_logger_packed() {
        let packed = crate::network::unhex(PACKED).unwrap();
        assert_eq!(unpack(&packed).as_deref(), Some(&b"a recording"[..]));
        for end in 0..packed.len() {
            assert_eq!(unpack(&packed[..end]), None, "{end}");
        }
        assert_eq!(unpack(b"something else"), None);
    }

    #[test]
    fn has_the_usual_checksum() {
        assert_eq!(checksum(b"123456789"), 0x995d_c9bb_df19_39fa);
    }
}
