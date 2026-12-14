//! Model-file header. Payloads are separate sections, each 8-byte aligned.
//!
//! The header is little-endian. Callers allocate section bytes themselves and
//! only then point the offsets at them. This check rejects a truncated file,
//! a foreign magic, a byte-swapped endian mark, and a section that is not
//! aligned or does not fit.

use std::fmt;

/// ASCII `GZNP`, little-endian.
pub const MAGIC: u32 = u32::from_le_bytes(*b"GZNP");

pub const VERSION: u32 = 1;

/// Written little-endian. A big-endian dump of the same integer fails the check.
pub const ENDIAN_MARK: u32 = 0x0102_0304;

const HASH_BYTES: usize = 32;
const HEADER_FIXED: usize = 16 + HASH_BYTES;

/// Why [`validate_header`] refused a buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    Truncated,
    BadMagic,
    BadVersion { found: u32 },
    BadEndian,
    TooManySections { count: u32 },
    Misaligned { offset: u64 },
    OutOfRange { offset: u64, length: u64 },
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "model header is truncated"),
            Self::BadMagic => write!(f, "model magic is not GZNP"),
            Self::BadVersion { found } => write!(f, "model version {found} is not {VERSION}"),
            Self::BadEndian => write!(f, "model endian mark does not match this reader"),
            Self::TooManySections { count } => write!(f, "model declares {count} sections"),
            Self::Misaligned { offset } => {
                write!(f, "section offset {offset} is not 8-byte aligned")
            }
            Self::OutOfRange { offset, length } => {
                write!(f, "section at {offset} length {length} does not fit")
            }
        }
    }
}

impl std::error::Error for FormatError {}

/// One section's place in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section {
    pub offset: u64,
    pub length: u64,
}

/// Checked header. `hash` is reserved for the builder; the download manifest
/// is what the web loader verifies before it swaps the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub version: u32,
    pub hash: [u8; HASH_BYTES],
    pub sections: Vec<Section>,
}

/// Encode a header. Section bytes are not appended; offsets are stored as given.
pub fn write_header(sections: &[Section], hash: &[u8; HASH_BYTES]) -> Vec<u8> {
    let count = u32::try_from(sections.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(HEADER_FIXED + sections.len() * 16);
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&ENDIAN_MARK.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(hash);
    for section in sections {
        out.extend_from_slice(&section.offset.to_le_bytes());
        out.extend_from_slice(&section.length.to_le_bytes());
    }
    out
}

/// Read and check the header. Does not interpret section payloads.
pub fn validate_header(bytes: &[u8]) -> Result<Header, FormatError> {
    if bytes.len() < HEADER_FIXED {
        return Err(FormatError::Truncated);
    }
    let magic = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    if magic != MAGIC {
        return Err(FormatError::BadMagic);
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version != VERSION {
        return Err(FormatError::BadVersion { found: version });
    }
    let endian = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if endian != ENDIAN_MARK {
        return Err(FormatError::BadEndian);
    }
    let count = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
    if count > 32 {
        return Err(FormatError::TooManySections { count });
    }
    let count_us = count as usize;
    let table = HEADER_FIXED + count_us * 16;
    if bytes.len() < table {
        return Err(FormatError::Truncated);
    }
    let mut hash = [0u8; HASH_BYTES];
    hash.copy_from_slice(&bytes[16..HEADER_FIXED]);
    let mut sections = Vec::with_capacity(count_us);
    for i in 0..count_us {
        let at = HEADER_FIXED + i * 16;
        let offset = u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let length = u64::from_le_bytes(bytes[at + 8..at + 16].try_into().unwrap());
        if offset % 8 != 0 {
            return Err(FormatError::Misaligned { offset });
        }
        let end = offset
            .checked_add(length)
            .ok_or(FormatError::OutOfRange { offset, length })?;
        if end > bytes.len() as u64 {
            return Err(FormatError::OutOfRange { offset, length });
        }
        sections.push(Section { offset, length });
    }
    Ok(Header {
        version,
        hash,
        sections,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut bytes = write_header(
            &[Section {
                offset: 64,
                length: 8,
            }],
            &[7u8; HASH_BYTES],
        );
        bytes.resize(72, 0);
        bytes
    }

    #[test]
    fn roundtrip_accepts_an_aligned_section() {
        let bytes = sample();
        let header = validate_header(&bytes).unwrap();
        assert_eq!(header.version, VERSION);
        assert_eq!(header.hash, [7u8; HASH_BYTES]);
        assert_eq!(
            header.sections,
            vec![Section {
                offset: 64,
                length: 8
            }]
        );
    }

    #[test]
    fn rejects_bad_magic_endian_and_alignment() {
        let mut bytes = sample();
        bytes[0] = b'X';
        assert_eq!(validate_header(&bytes), Err(FormatError::BadMagic));

        let mut bytes = sample();
        bytes[8] = 0xFF;
        assert_eq!(validate_header(&bytes), Err(FormatError::BadEndian));

        let mut bytes = write_header(
            &[Section {
                offset: 4,
                length: 0,
            }],
            &[0u8; HASH_BYTES],
        );
        bytes.resize(64, 0);
        assert_eq!(
            validate_header(&bytes),
            Err(FormatError::Misaligned { offset: 4 })
        );
    }

    #[test]
    fn rejects_a_section_past_the_end() {
        let bytes = write_header(
            &[Section {
                offset: 64,
                length: 8,
            }],
            &[0u8; HASH_BYTES],
        );
        assert!(matches!(
            validate_header(&bytes),
            Err(FormatError::OutOfRange { .. })
        ));
    }
}
