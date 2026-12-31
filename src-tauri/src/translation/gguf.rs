//! The metadata a GGUF file starts with, as far as it says what Model the file holds.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

const MAGIC: &[u8; 4] = b"GGUF";
/// The first version whose lengths take eight bytes; no Model llama-server loads is older.
const MIN_VERSION: u32 = 2;
/// Longer than any name; a length past it is a damaged file, not worth the memory it asks for.
const MAX_STRING_LENGTH: u64 = 1 << 16;
const STRING_TYPE: u32 = 8;
const ARRAY_TYPE: u32 = 9;

/// `general.architecture`, what llama.cpp runs the Model as, and `general.name`, what its maker calls it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GgufMetadata {
    pub architecture: String,
    pub name: String,
}

impl GgufMetadata {
    /// Reads no further than both are found, which is before the vocabulary in the files
    /// llama.cpp's own tools write.
    pub fn read(path: &Path) -> io::Result<GgufMetadata> {
        let mut file = BufReader::new(File::open(path)?);
        if &read_bytes(&mut file)? != MAGIC {
            return Err(invalid_data("not a GGUF file"));
        }
        if read_u32(&mut file)? < MIN_VERSION {
            return Err(invalid_data("a GGUF version too old to read"));
        }
        let _tensor_count = read_u64(&mut file)?;
        let metadata_kv_count = read_u64(&mut file)?;
        let mut metadata = GgufMetadata::default();
        for _ in 0..metadata_kv_count {
            let key = read_string(&mut file)?;
            let value_type = read_u32(&mut file)?;
            match (key.as_str(), value_type) {
                ("general.architecture", STRING_TYPE) => {
                    metadata.architecture = read_string(&mut file)?
                }
                ("general.name", STRING_TYPE) => metadata.name = read_string(&mut file)?,
                _ => skip_value(&mut file, value_type)?,
            }
            if !metadata.architecture.is_empty() && !metadata.name.is_empty() {
                break;
            }
        }
        Ok(metadata)
    }
}

fn read_bytes<const N: usize>(file: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn read_u32(file: &mut impl Read) -> io::Result<u32> {
    Ok(u32::from_le_bytes(read_bytes(file)?))
}

fn read_u64(file: &mut impl Read) -> io::Result<u64> {
    Ok(u64::from_le_bytes(read_bytes(file)?))
}

fn read_string(file: &mut impl Read) -> io::Result<String> {
    let length = read_u64(file)?;
    if length > MAX_STRING_LENGTH {
        return Err(invalid_data("a name too long to be one"));
    }
    let mut bytes = vec![0; length as usize];
    file.read_exact(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn skip_value(file: &mut BufReader<File>, value_type: u32) -> io::Result<()> {
    match value_type {
        STRING_TYPE => {
            let length = read_u64(file)?;
            skip_bytes(file, Some(length))
        }
        ARRAY_TYPE => {
            let item_type = read_u32(file)?;
            let item_count = read_u64(file)?;
            if item_type == STRING_TYPE {
                for _ in 0..item_count {
                    skip_value(file, STRING_TYPE)?;
                }
                return Ok(());
            }
            skip_bytes(file, item_count.checked_mul(type_size(item_type)?))
        }
        number_type => skip_bytes(file, Some(type_size(number_type)?)),
    }
}

/// Skips `length` bytes, none being a length too large to count.
fn skip_bytes(file: &mut BufReader<File>, length: Option<u64>) -> io::Result<()> {
    let length = length
        .and_then(|length| i64::try_from(length).ok())
        .ok_or_else(|| invalid_data("a value too long to be one"))?;
    file.seek_relative(length)
}

/// The bytes one value of a number type takes, by the numbers GGUF gives its types.
fn type_size(value_type: u32) -> io::Result<u64> {
    match value_type {
        0 | 1 | 7 => Ok(1),
        2 | 3 => Ok(2),
        4..=6 => Ok(4),
        10..=12 => Ok(8),
        _ => Err(invalid_data("a value of an unknown type")),
    }
}

fn invalid_data(detail: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, detail)
}

/// A file starting as a GGUF does, with `entries` as its text values after one of each other
/// kind of value.
#[cfg(test)]
pub fn write_metadata(path: &Path, entries: &[(&str, &str)]) {
    let text = |text: &str| {
        let mut bytes = (text.len() as u64).to_le_bytes().to_vec();
        bytes.extend(text.as_bytes());
        bytes
    };
    let mut bytes = MAGIC.to_vec();
    bytes.extend(3u32.to_le_bytes());
    bytes.extend(0u64.to_le_bytes());
    bytes.extend((entries.len() as u64 + 3).to_le_bytes());
    bytes.extend(text("general.quantization_version"));
    bytes.extend(4u32.to_le_bytes());
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(text("general.languages"));
    bytes.extend(ARRAY_TYPE.to_le_bytes());
    bytes.extend(STRING_TYPE.to_le_bytes());
    bytes.extend(2u64.to_le_bytes());
    bytes.extend([text("ja"), text("en")].concat());
    bytes.extend(text("tokenizer.ggml.scores"));
    bytes.extend(ARRAY_TYPE.to_le_bytes());
    bytes.extend(6u32.to_le_bytes());
    bytes.extend(2u64.to_le_bytes());
    bytes.extend([0; 8]);
    for (key, value) in entries {
        bytes.extend(text(key));
        bytes.extend(STRING_TYPE.to_le_bytes());
        bytes.extend(text(value));
    }
    std::fs::write(path, bytes).unwrap();
}
