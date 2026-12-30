// SPDX-License-Identifier: MIT
//! Tokenizer for expressions and unit strings.

use super::parser::{ParseError, ParseErrorKind};
use super::{Span, is_name_char, is_name_start};

/// Longest accepted expression, in tokens. Keeps recursion in evaluation
/// and printing shallow even for hostile input.
pub(crate) const MAX_TOKENS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Tok {
    Number(f64),
    /// Name, unit, function or constant; the text is in the span. Also an
    /// inch or foot mark after a number, `"`, `''` or `'` (mitcad#1531).
    Ident,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Semicolon,
    Comma,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    /// Text in double or single quotes, `"mm"`, `'6qt'`; the span includes
    /// the quotes. A quote of the same kind inside is doubled: `'It''s'`
    /// (see [`text_of`]).
    Str,
    /// `&`, which joins texts (mitcad#664).
    Amp,
    /// The `.` of a column reference, `Screws.dk` (mitcad#667): only
    /// directly between a name and a name start, with no space around it.
    Dot,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Token {
    pub tok: Tok,
    pub span: Span,
}

pub(crate) fn lex(text: &str) -> Result<Vec<Token>, ParseError> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    // Open parentheses: a single `=` inside them compares (mitcad#663).
    let mut depth = 0usize;
    while let Some(c) = text[i..].chars().next() {
        let start = i;
        let next_byte = bytes.get(i + 1).copied();
        if c.is_whitespace() {
            i += c.len_utf8();
            continue;
        }
        let digit_next = next_byte.is_some_and(|b| b.is_ascii_digit());
        // `.5`, and `,5` where the comma cannot separate arguments: after
        // a value it does (`max(a,5)`, `max(1.5,5)`).
        let starts_number = c.is_ascii_digit()
            || (c == '.' && digit_next)
            || (c == ',' && digit_next && !tokens.last().is_some_and(ends_value));
        let tok = if starts_number {
            i = number_end(bytes, i);
            let source = &text[start..i];
            let value: Option<f64> = if source.contains(',') {
                source.replace(',', ".").parse().ok()
            } else {
                source.parse().ok()
            };
            let value = value.filter(|v| v.is_finite()).ok_or_else(|| {
                ParseError::new(ParseErrorKind::InvalidNumber, Span::new(start, i))
            })?;
            Tok::Number(value)
        } else if c == '.'
            && tokens
                .last()
                .is_some_and(|t| t.tok == Tok::Ident && t.span.end == i)
            && text[i + 1..].chars().next().is_some_and(is_name_start)
        {
            // `Screws.dk` (mitcad#667); before it, the text was an error.
            i += 1;
            Tok::Dot
        } else if is_name_start(c) {
            i += text[i..]
                .char_indices()
                .find(|&(_, c)| !is_name_char(c))
                .map_or(text.len() - i, |(n, _)| n);
            Tok::Ident
        } else {
            i += c.len_utf8();
            let two = |second: u8, tok: Tok, i: &mut usize| {
                (next_byte == Some(second)).then(|| {
                    *i += 1;
                    tok
                })
            };
            match c {
                '°' => Tok::Ident,
                '+' => Tok::Plus,
                '-' => Tok::Minus,
                '*' if next_byte == Some(b'*') => {
                    return Err(ParseError::new(
                        ParseErrorKind::PowerOperator,
                        Span::new(start, start + 2),
                    ));
                }
                '*' => Tok::Star,
                '/' => Tok::Slash,
                '%' => Tok::Percent,
                '^' => Tok::Caret,
                '(' => {
                    depth += 1;
                    Tok::LParen
                }
                ')' => {
                    depth = depth.saturating_sub(1);
                    Tok::RParen
                }
                ';' => Tok::Semicolon,
                ',' => Tok::Comma,
                '&' => Tok::Amp,
                // An inch or foot mark (mitcad#1531): a quote right after a
                // number, spaces allowed between, is its unit (`.875"`,
                // `3' 6"`, `2''`), never the start of a text. Nothing else
                // could stand there, as a value never follows a number.
                '"' | '\''
                    if tokens
                        .last()
                        .is_some_and(|t| matches!(t.tok, Tok::Number(_))) =>
                {
                    if c == '\'' && next_byte == Some(b'\'') {
                        // Two single quotes, `2''`, are the inch mark too.
                        i += 1;
                    }
                    Tok::Ident
                }
                '"' | '\'' => {
                    i = quoted_end(text, start, c).ok_or_else(|| {
                        ParseError::new(
                            ParseErrorKind::UnterminatedText,
                            Span::new(start, text.len()),
                        )
                    })?;
                    Tok::Str
                }
                '<' => two(b'=', Tok::Le, &mut i)
                    .or_else(|| two(b'>', Tok::Ne, &mut i))
                    .unwrap_or(Tok::Lt),
                '>' => two(b'=', Tok::Ge, &mut i).unwrap_or(Tok::Gt),
                // A single `=` compares inside parentheses; at the top level
                // `name = expression` names a slot's parameter, which the
                // caller splits off before parsing (mitcad#231).
                '=' if depth > 0 => two(b'=', Tok::Eq, &mut i).unwrap_or(Tok::Eq),
                '=' => two(b'=', Tok::Eq, &mut i).ok_or_else(|| {
                    ParseError::new(ParseErrorKind::SingleEquals, Span::new(start, start + 1))
                })?,
                '!' => two(b'=', Tok::Ne, &mut i).ok_or_else(|| {
                    ParseError::new(ParseErrorKind::UnexpectedChar('!'), Span::new(start, i))
                })?,
                _ => {
                    return Err(ParseError::new(
                        ParseErrorKind::UnexpectedChar(c),
                        Span::new(start, i),
                    ));
                }
            }
        };
        tokens.push(Token {
            tok,
            span: Span::new(start, i),
        });
        if tokens.len() > MAX_TOKENS {
            return Err(ParseError::new(
                ParseErrorKind::TooComplex,
                Span::new(0, text.len()),
            ));
        }
    }
    Ok(tokens)
}

/// The end (after the closing quote) of the quoted text that starts with the
/// quote `quote` at `start`; a doubled quote inside is one quote character
/// (`'It''s'`). None when it is not closed.
fn quoted_end(text: &str, start: usize, quote: char) -> Option<usize> {
    let mut at = start + quote.len_utf8();
    loop {
        let close = at + text[at..].find(quote)?;
        let after = close + quote.len_utf8();
        if text[after..].starts_with(quote) {
            at = after + quote.len_utf8();
        } else {
            return Some(after);
        }
    }
}

/// The characters of a quoted text token (its span's source, quotes
/// included): without the quotes, a doubled quote as one.
pub(crate) fn text_of(source: &str) -> String {
    let mut chars = source.chars();
    let Some(quote) = chars.next() else {
        return String::new();
    };
    if source.len() < 2 * quote.len_utf8() {
        return String::new();
    }
    let inner = &source[quote.len_utf8()..source.len() - quote.len_utf8()];
    let doubled: String = [quote, quote].iter().collect();
    inner.replace(&doubled, &quote.to_string())
}

/// Whether a token ends a value, so that a comma after it separates
/// arguments.
fn ends_value(token: &Token) -> bool {
    matches!(
        token.tok,
        Tok::Number(_) | Tok::Ident | Tok::RParen | Tok::Str
    )
}

/// End of the number starting at `i`: digits, an optional fraction and an
/// optional exponent. An `e` not followed by digits is not part of the
/// number (it may start a name). The decimal separator is `.` or `,` (see
/// [`decimal_comma`]).
fn number_end(bytes: &[u8], mut i: usize) -> usize {
    let digits = |mut i: usize| {
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    i = digits(i);
    match bytes.get(i) {
        Some(b'.') => i = digits(i + 1),
        Some(b',') if decimal_comma(bytes, i) => i = digits(i + 1),
        _ => {}
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(bytes.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if bytes.get(j).is_some_and(u8::is_ascii_digit) {
            i = digits(j);
        }
    }
    i
}

/// Whether the comma at `i`, inside a number (after its digits, or where
/// the lexer starts a number with it), is the number's decimal separator:
/// when a digit follows (`1,5`, `,5`), or when nothing that could be an
/// argument follows (`5,` at the end, before `)`, `;` or an operator other
/// than a sign). Any other comma separates arguments: `max(1, 5)`,
/// `max(5,a)`, `max(1,-5)`.
fn decimal_comma(bytes: &[u8], i: usize) -> bool {
    let rest = &bytes[i + 1..];
    if rest.first().is_some_and(u8::is_ascii_digit) {
        return true;
    }
    // After an ASCII comma the rest is whole characters.
    let rest = std::str::from_utf8(rest).unwrap_or_default();
    match rest.chars().find(|c| !c.is_whitespace()) {
        None => true,
        Some(c) => ")*/%^<>=!;&".contains(c),
    }
}

/// Byte positions of the decimal commas in `text` (`1,5 mm`, `,5`), none
/// when it does not lex.
pub(crate) fn decimal_commas(text: &str) -> Vec<usize> {
    let Ok(tokens) = lex(text) else {
        return Vec::new();
    };
    tokens
        .iter()
        .filter(|t| matches!(t.tok, Tok::Number(_)))
        .flat_map(|t| (t.span.start..t.span.end).filter(|&i| text.as_bytes()[i] == b','))
        .collect()
}
