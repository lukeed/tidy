//! Disk encodings. Stdin and the library's text APIs remain UTF-8.

use std::borrow::Cow;

#[derive(Clone, Copy)]
pub(crate) enum Encoding {
  Utf8,
  Utf16 { little: bool },
  Utf32 { little: bool },
}

pub(crate) fn decode(bytes: &[u8]) -> Result<(Cow<'_, str>, Encoding), String> {
  let encoding = match bytes {
    [0xff, 0xfe, 0, 0, ..] => Encoding::Utf32 { little: true },
    [0, 0, 0xfe, 0xff, ..] => Encoding::Utf32 { little: false },
    [0xff, 0xfe, ..] => Encoding::Utf16 { little: true },
    [0xfe, 0xff, ..] => Encoding::Utf16 { little: false },
    _ => Encoding::Utf8,
  };
  let text: String = match encoding {
    Encoding::Utf8 => {
      let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
      return Ok((Cow::Borrowed(text), encoding));
    }
    Encoding::Utf16 { little } => {
      let (chunks, remainder) = bytes[2..].as_chunks::<2>();
      if !remainder.is_empty() {
        return Err("incomplete UTF-16 code unit".into());
      }
      let units = chunks
        .iter()
        .map(|&pair| if little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) });
      char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|error| format!("invalid UTF-16: {error}"))?
    }
    Encoding::Utf32 { little } => {
      let (chunks, remainder) = bytes[4..].as_chunks::<4>();
      if !remainder.is_empty() {
        return Err("incomplete UTF-32 code unit".into());
      }
      chunks
        .iter()
        .map(|&unit| {
          let value = if little { u32::from_le_bytes(unit) } else { u32::from_be_bytes(unit) };
          char::from_u32(value).ok_or_else(|| format!("invalid UTF-32 scalar: {value:#x}"))
        })
        .collect::<Result<String, _>>()?
    }
  };
  Ok((Cow::Owned(text), encoding))
}

impl Encoding {
  pub(crate) fn encode(self, text: &str) -> Vec<u8> {
    match self {
      Encoding::Utf8 => text.as_bytes().to_vec(),
      Encoding::Utf16 { little } => {
        let mut bytes = Vec::with_capacity(2 + text.len() * 2);
        bytes.extend_from_slice(if little { &[0xff, 0xfe] } else { &[0xfe, 0xff] });
        for unit in text.encode_utf16() {
          bytes.extend_from_slice(&if little { unit.to_le_bytes() } else { unit.to_be_bytes() });
        }
        bytes
      }
      Encoding::Utf32 { little } => {
        let mut bytes = Vec::with_capacity(4 + text.len() * 4);
        bytes.extend_from_slice(if little { &[0xff, 0xfe, 0, 0] } else { &[0, 0, 0xfe, 0xff] });
        for char in text.chars() {
          let unit = char as u32;
          bytes.extend_from_slice(&if little { unit.to_le_bytes() } else { unit.to_be_bytes() });
        }
        bytes
      }
    }
  }
}
