use std::str::Chars;

use crate::lexer::LexerError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escape {
    Char(char),
    Dollar,
}

pub fn read_escape(chars: &mut Chars<'_>) -> Result<Escape, LexerError> {
    let ch = chars.next().ok_or(LexerError::InvalidEscape)?;

    let value = match ch {
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        '0' => '\0',
        'b' => '\u{0008}',
        'f' => '\u{000C}',
        '"' => '"',
        '\\' => '\\',
        '/' => '/',
        '$' => return Ok(Escape::Dollar),
        'u' => read_unicode(chars)?,

        _ => return Err(LexerError::InvalidEscape),
    };

    Ok(Escape::Char(value))
}

fn read_unicode(chars: &mut Chars<'_>) -> Result<char, LexerError> {
    let first = read_hex_quad(chars)?;

    match first {
        0xD800..=0xDBFF => {
            if chars.next() != Some('\\') || chars.next() != Some('u') {
                return Err(LexerError::InvalidEscape);
            }

            let second = read_hex_quad(chars)?;

            if !(0xDC00..=0xDFFF).contains(&second) {
                return Err(LexerError::InvalidEscape);
            }

            let code = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);

            char::from_u32(code).ok_or(LexerError::InvalidEscape)
        }

        _ => char::from_u32(first).ok_or(LexerError::InvalidEscape),
    }
}

fn read_hex_quad(chars: &mut Chars<'_>) -> Result<u32, LexerError> {
    let mut value = 0;

    for _ in 0..4 {
        let digit = chars
            .next()
            .and_then(|ch| ch.to_digit(16))
            .ok_or(LexerError::InvalidEscape)?;

        value = value * 16 + digit;
    }

    Ok(value)
}
