// SPDX-License-Identifier: MIT
//! The S-expressions a `.kicad_pcb` file is written in: lists in
//! parentheses of bare words, numbers and quoted texts.

/// A list, a bare word (a symbol or a number) or a quoted text.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    List(Vec<Node>),
    Atom(String),
    Text(String),
}

/// Lists nested deeper than this are refused (a damaged file, not a board).
const MAX_DEPTH: usize = 400;

impl Node {
    /// The items of a list (none for a word or a text).
    pub fn items(&self) -> &[Node] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }

    /// The first word of a list: what kind of list it is.
    pub fn head(&self) -> Option<&str> {
        match self.items().first() {
            Some(Self::Atom(word)) => Some(word),
            _ => None,
        }
    }

    /// The lists inside this one whose first word is `name`.
    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.items().iter().filter(move |n| n.head() == Some(name))
    }

    /// The first list inside this one whose first word is `name`.
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.items().iter().find(|n| n.head() == Some(name))
    }

    /// The word or text at `index` (0 is the list's first word).
    pub fn str_at(&self, index: usize) -> Option<&str> {
        match self.items().get(index) {
            Some(Self::Atom(s) | Self::Text(s)) => Some(s),
            _ => None,
        }
    }

    /// The number at `index`.
    pub fn num_at(&self, index: usize) -> Option<f64> {
        match self.items().get(index) {
            Some(Self::Atom(s)) => s.parse::<f64>().ok().filter(|v| v.is_finite()),
            _ => None,
        }
    }

    /// The text of this node when it is a word or a text.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Atom(s) | Self::Text(s) => Some(s),
            Self::List(_) => None,
        }
    }

    /// Whether the list holds the bare word `word` (a flag such as `hide`
    /// or `locked`).
    pub fn has_atom(&self, word: &str) -> bool {
        self.items()
            .iter()
            .any(|n| matches!(n, Self::Atom(s) if s == word))
    }

    /// The two numbers after the first word of the child list `name`:
    /// `(start 1 2)`.
    pub fn point(&self, name: &str) -> Option<[f64; 2]> {
        let c = self.child(name)?;
        Some([c.num_at(1)?, c.num_at(2)?])
    }

    /// The number after the first word of the child list `name`:
    /// `(thickness 1.6)`.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.child(name)?.num_at(1)
    }

    /// The word or text after the first word of the child list `name`:
    /// `(layer "F.Cu")`.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.child(name)?.str_at(1)
    }

    /// A yes/no child: `(hide yes)`, `(hide)` or `(hide no)`; None when
    /// there is no such child.
    pub fn flag(&self, name: &str) -> Option<bool> {
        let c = self.child(name)?;
        Some(!matches!(c.str_at(1), Some("no" | "false")))
    }
}

/// Reads the S-expression text: its one top list.
pub fn parse(text: &str) -> Result<Node, String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    skip_space(bytes, &mut i);
    if bytes.get(i) != Some(&b'(') {
        return Err("it does not begin with a list".to_owned());
    }
    let node = parse_list(text, &mut i, 0)?;
    skip_space(bytes, &mut i);
    if i < bytes.len() {
        return Err("there is more after its top list".to_owned());
    }
    Ok(node)
}

fn skip_space(bytes: &[u8], i: &mut usize) {
    while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

/// A list beginning at `*i` (its opening parenthesis).
fn parse_list(text: &str, i: &mut usize, depth: usize) -> Result<Node, String> {
    if depth > MAX_DEPTH {
        return Err("its lists are nested too deeply".to_owned());
    }
    let bytes = text.as_bytes();
    *i += 1;
    let mut items = Vec::new();
    loop {
        skip_space(bytes, i);
        match bytes.get(*i) {
            None => return Err("a list is not closed".to_owned()),
            Some(b')') => {
                *i += 1;
                return Ok(Node::List(items));
            }
            Some(b'(') => items.push(parse_list(text, i, depth + 1)?),
            Some(b'"') => items.push(Node::Text(parse_text(text, i)?)),
            Some(_) => {
                let start = *i;
                while *i < bytes.len()
                    && !bytes[*i].is_ascii_whitespace()
                    && !matches!(bytes[*i], b'(' | b')' | b'"')
                {
                    *i += 1;
                }
                items.push(Node::Atom(text[start..*i].to_owned()));
            }
        }
    }
}

/// A quoted text beginning at `*i` (its opening quote), with its escapes.
fn parse_text(text: &str, i: &mut usize) -> Result<String, String> {
    let bytes = text.as_bytes();
    *i += 1;
    let mut out = String::new();
    let mut start = *i;
    while let Some(&b) = bytes.get(*i) {
        match b {
            b'"' => {
                out.push_str(&text[start..*i]);
                *i += 1;
                return Ok(out);
            }
            b'\\' => {
                out.push_str(&text[start..*i]);
                match bytes.get(*i + 1) {
                    Some(b'n') => out.push('\n'),
                    Some(b't') => out.push('\t'),
                    Some(b'r') => out.push('\r'),
                    Some(&c) if c.is_ascii() => out.push(char::from(c)),
                    // A backslash before a character of several bytes: kept
                    // as it is.
                    Some(_) => {
                        out.push('\\');
                        *i += 1;
                        start = *i;
                        continue;
                    }
                    None => return Err("a quoted text is not closed".to_owned()),
                }
                *i += 2;
                start = *i;
            }
            _ => *i += 1,
        }
    }
    Err("a quoted text is not closed".to_owned())
}
