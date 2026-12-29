use logos::Lexer;

use super::string_literal::read_escape;
use super::{LexerError, Token};

pub(crate) fn extract_string(lex: &mut Lexer<'_, Token>) -> Result<String, LexerError> {
    read_string(lex, "\"")
}

pub(crate) fn extract_multiline_string(lex: &mut Lexer<'_, Token>) -> Result<String, LexerError> {
    let body = read_string(lex, "\"\"\"")?;

    let mut lines = body
        .split('\n')
        .map(|line| line.trim_end_matches('\r').trim_start_matches([' ', '\t']));

    if lines.clone().next() == Some("") {
        lines.next();
    }

    if lines.clone().next_back() == Some("") {
        lines.next_back();
    }

    let mut result = String::with_capacity(body.len());

    for (i, line) in lines.enumerate() {
        if i > 0 {
            result.push('\n');
        }

        result.push_str(line);
    }

    Ok(result)
}

fn read_string(lex: &mut Lexer<'_, Token>, delimiter: &str) -> Result<String, LexerError> {
    let source = lex.remainder();
    let mut chars = source.char_indices().peekable();
    let mut invalid_escape = false;

    while let Some((i, ch)) = chars.next() {
        if ch == '"' && source[i..].starts_with(delimiter) {
            lex.bump(i + delimiter.len());

            if invalid_escape {
                return Err(LexerError::InvalidEscape);
            }

            return Ok(source[..i].to_owned());
        }

        match ch {
            '\n' | '\r' if delimiter == "\"" => {
                lex.bump(i);
                return Err(LexerError::UnterminatedString);
            }

            '\\' => {
                let mut escape = source[i + 1..].chars();

                match read_escape(&mut escape) {
                    Ok(_) => {
                        let end = source.len() - escape.as_str().len();

                        while chars.peek().is_some_and(|(pos, _)| *pos < end) {
                            chars.next();
                        }
                    }

                    Err(_) => {
                        invalid_escape = true;

                        if chars
                            .peek()
                            .is_some_and(|(_, ch)| !matches!(ch, '\n' | '\r'))
                        {
                            chars.next();
                        }
                    }
                }
            }

            _ => {}
        }
    }

    lex.bump(source.len());
    Err(LexerError::UnterminatedString)
}
