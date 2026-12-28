// SPDX-License-Identifier: MIT
//! SolidCraft's parameter expressions (`crates/doc/src/expr.rs`) in
//! Mitcad's expression language (`mitcad_model::expr`).
//!
//! The expression is read with SolidCraft's grammar and written again with
//! Mitcad's, keeping its value:
//!
//! - Precedence: `+ -` below `* / %` and juxtaposition (`2 width`: a
//!   product) below unary signs below `^`; the parentheses written keep
//!   that reading in Mitcad, whose unit suffix binds tighter than any
//!   operator. A number and the unit after it are one value, bound tighter
//!   than `*` and `/` (`10 mm / 2 mm` is 5, mitcad#7185), the unit with its
//!   own power (`3 mm^2`); so is a fraction of two numbers before a unit
//!   (`1/2 in`; after a division only one without spaces), and feet with
//!   inches after them (`5' 3"`) are their sum. A number with a unit stays
//!   `10 mm`; a unit alone is `(1 mm)`.
//! - Units are values (`mm`, `cm`, `m`, `um`, `µm`, `in`, `inch`, `ft`,
//!   `yd`, `km`, `mil`, `nm`, `deg`, `rad`, `°`, and `"` and `'` for inches
//!   and feet), the micro prefix also as the Greek letter; `nm` becomes
//!   `0.000001 mm`.
//! - A decimal comma (`2,5 mm`, also with no digit before it: `,8` is
//!   `.8`, as SolidCraft reads it) and mixed numbers (`2 1/8`) are numbers,
//!   also in grouping parentheses (`(2,5 + w) * 2`, mitcad#7188); directly
//!   in a function's parentheses a comma separates arguments, as `;` does:
//!   Mitcad's printing uses `;`.
//! - Full-width digits, signs and parentheses, as some input methods type
//!   them, are their ASCII ones; letters are not, so names keep theirs.
//! - `pi`/`PI` is `PI`. Functions: the same names where Mitcad has the
//!   function with the same meaning; `log10` is `log`, `hypot(a, b)` is
//!   `sqrt(a^2 + b^2)`, SolidCraft's `sign(x)` (the signum; Mitcad's `sign`
//!   is 0 or 1) is `sign(x) - sign(-x)`.
//! - A remainder, `a % b` or `mod(a, b)`, is never negative and is 0 where
//!   the quotient is a whole number up to float noise. Mitcad's `%` keeps
//!   the sign of `a`; its `mod` has the sign of the divisor and the same
//!   allowance, so both are `mod(a; b)`, with `abs(b)` where `b` may be
//!   negative (mitcad#7188).
//! - The hyperbolic functions take and give plain numbers, Mitcad's take
//!   and give angles, a plain number in degrees: `sinh(x)` is
//!   `sinh(x * (1 rad))`, `asinh(x)` is `asinh(x) / (1 rad)` (mitcad#7185).
//! - `floor`, `ceil`, `round` and `trunc` round a length in the unit the
//!   place reads its numbers in, and take a value within float noise of a
//!   whole number as that number. [`translate_reading`] writes them as
//!   Mitcad's roundings to a step, which do the same (`floor(w; 1 in)`,
//!   mitcad#7185); [`translate`] leaves the unit to Mitcad.
//! - `if(c, a, b)` and the comparisons `lt`, `le`, `gt`, `ge`, `eq`, `ne`
//!   (1 or 0) are written with Mitcad's `if` and its comparison signs.
//! - A name with dots (`Plate.Width`, a parameter in a namespace, format
//!   82) is one name; only a last part `x` or `y` is a coordinate of a
//!   sketch's point, which no parameter is.
//! - Parameter names are written through a rename (names Mitcad reserves).
//! - A number without a unit beside a length (`w - 1`) is read in a unit
//!   that depends on the place: the design's in a feature, a rule's own in
//!   a rule, millimetres in a joint. [`translate_reading`] writes that unit
//!   (`w - 1 in`), found by what the parts measure ([`Measure`]);
//!   [`translate`] leaves the number as it is.
//! - The formula marker, one `=` at the start (`=width / 2`), is dropped
//!   before anything is read (SolidCraft's `without_formula_marker`,
//!   mitcad#4365); a `=` anywhere else is an error, as in SolidCraft.

/// `s` without SolidCraft's formula marker: one `=` at its start, after
/// leading white space (`crates/doc/src/expr.rs`, `without_formula_marker`).
/// Only the first `=` is the marker: `==w` keeps one, which is an error.
fn without_formula_marker(s: &str) -> &str {
    s.trim_start().strip_prefix('=').unwrap_or(s)
}

/// A token.
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    /// A number as written (decimal comma made a point).
    Num(String),
    /// A mixed number (`2 1/8`): its whole part, numerator and denominator.
    Mixed(String, String, String),
    Id(String),
    Op(char),
}

impl Tok {
    /// The value of a number.
    fn number(&self) -> Option<Ast> {
        let num = |n: &String| Box::new(Ast::Num(n.clone()));
        match self {
            Self::Num(n) => Some(Ast::Num(n.clone())),
            Self::Mixed(whole, n, d) => {
                let fraction = Ast::Bin('/', num(n), num(d));
                Some(Ast::Bin('+', num(whole), Box::new(fraction)))
            }
            _ => None,
        }
    }
}

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    Ok(lex_spans(s)?.0)
}

/// Where a token starts and ends, in characters.
type TokSpan = (usize, usize);

/// The tokens and their places.
fn lex_spans(s: &str) -> Result<(Vec<Tok>, Vec<TokSpan>), String> {
    // Names keep their characters as typed.
    let typed: Vec<char> = without_formula_marker(s).chars().collect();
    let cs: Vec<char> = typed.iter().copied().map(half_width).collect();
    let mut i = 0;
    let mut out = Vec::new();
    let mut spans = Vec::new();
    // The parentheses open here, innermost last: whether each is a
    // function's. Only directly in a function's does a comma separate
    // arguments; anywhere else it can only be a decimal comma (mitcad#7188).
    let mut parens: Vec<bool> = Vec::new();
    let digit = |k: usize| cs.get(k).is_some_and(|c| c.is_ascii_digit());
    while let Some(&c) = cs.get(i) {
        let from = i;
        let in_call = parens.last() == Some(&true);
        // A number that starts with its decimal comma (`,8`, as `.8`;
        // mitcad#5088): where a comma separates nothing and a value is
        // expected, at the start or after one of these signs.
        let leading_comma = c == ','
            && !in_call
            && digit(i + 1)
            && matches!(
                out.last(),
                None | Some(Tok::Op('(' | '+' | '-' | '*' | '/' | '^'))
            );
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' || leading_comma {
            let st = i;
            if leading_comma {
                i += 1;
            }
            while cs.get(i).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
                i += 1;
            }
            let has_point = leading_comma || cs[st..i].contains(&'.');
            if !in_call
                && !has_point
                && i > 0
                && digit(i - 1)
                && cs.get(i) == Some(&',')
                && digit(i + 1)
            {
                i += 1;
                while digit(i) {
                    i += 1;
                }
            }
            if cs.get(i).is_some_and(|c| *c == 'e' || *c == 'E') {
                let sign = cs.get(i + 1).is_some_and(|c| *c == '-' || *c == '+');
                let at = if sign { i + 2 } else { i + 1 };
                if digit(at) {
                    i = at;
                    while digit(i) {
                        i += 1;
                    }
                }
            }
            let text: String = cs[st..i].iter().collect::<String>().replace(',', ".");
            text.parse::<f64>()
                .map_err(|_| format!("bad number `{text}`"))?;
            if text.chars().all(|c| c.is_ascii_digit())
                && let Some((n, d, end)) = mixed_fraction(&cs, i, in_call)
            {
                out.push(Tok::Mixed(text, n, d));
                i = end;
            } else {
                out.push(Tok::Num(text));
            }
        } else if c.is_alphabetic() || c == '_' || c == 'µ' {
            let st = i;
            let word = |mut i: usize| {
                while cs.get(i).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
                    i += 1;
                }
                i
            };
            i = word(i);
            let mut last = st;
            while cs.get(i) == Some(&'.')
                && cs
                    .get(i + 1)
                    .is_some_and(|c| c.is_alphabetic() || *c == '_')
            {
                last = i + 1;
                i = word(i + 1);
            }
            if last > st && matches!(cs[last..i], ['x' | 'y']) {
                return Err("a coordinate of a sketch's point".to_owned());
            }
            out.push(Tok::Id(typed[st..i].iter().collect()));
        } else if c == '°' {
            out.push(Tok::Id("deg".into()));
            i += 1;
        } else if c == '"' || c == '″' {
            out.push(Tok::Id("in".into()));
            i += 1;
        } else if c == '\'' || c == '′' {
            out.push(Tok::Id("ft".into()));
            i += 1;
        } else if c == '×' || c == '·' {
            out.push(Tok::Op('*'));
            i += 1;
        } else if c == '÷' {
            out.push(Tok::Op('/'));
            i += 1;
        } else if c == '−' {
            out.push(Tok::Op('-'));
            i += 1;
        } else if c == ';' {
            out.push(Tok::Op(','));
            i += 1;
        } else if "+-*/^(),%".contains(c) {
            match c {
                '(' => parens.push(matches!(out.last(), Some(Tok::Id(_)))),
                ')' => {
                    parens.pop();
                }
                _ => {}
            }
            out.push(Tok::Op(c));
            i += 1;
        } else {
            return Err(format!("unexpected `{c}`"));
        }
        // (Each round reads one token or white space.)
        if out.len() > spans.len() {
            spans.push((from, i));
        }
    }
    Ok((out, spans))
}

/// The ASCII character a full-width digit, `.`, `,`, sign or parenthesis or
/// the ideographic space stands for in SolidCraft; any other as it is.
fn half_width(c: char) -> char {
    match c {
        // (That block mirrors ASCII, 0xfee0 higher.)
        '\u{ff05}' | '\u{ff08}'..='\u{ff19}' | '\u{ff3e}' => {
            char::from_u32(u32::from(c) - 0xfee0).unwrap_or(c)
        }
        '\u{3000}' => ' ',
        _ => c,
    }
}

/// The proper fraction of a mixed number whose whole part ends at `i`:
/// its numerator and denominator digits and where it ends. `in_call`:
/// directly in a function's parentheses, where a comma after it separates
/// arguments (`max(2 1/8,1)`) and does not continue the number (`2 1/8,5`).
fn mixed_fraction(cs: &[char], mut i: usize, in_call: bool) -> Option<(String, String, usize)> {
    let digits = |from: usize| {
        cs.get(from..)
            .map_or(0, |r| r.iter().take_while(|c| c.is_ascii_digit()).count())
    };
    let space = i;
    while cs.get(i).is_some_and(|c| *c == ' ' || *c == '\t') {
        i += 1;
    }
    let numerator = digits(i);
    if i == space || numerator == 0 || cs.get(i + numerator) != Some(&'/') {
        return None;
    }
    let denominator = digits(i + numerator + 1);
    let end = i + numerator + 1 + denominator;
    let next = |k: usize| cs.get(end + k).copied();
    let continues = next(0) == Some('.')
        || (!in_call && next(0) == Some(',') && next(1).is_some_and(|c| c.is_ascii_digit()))
        || (matches!(next(0), Some('e' | 'E'))
            && next(1).is_some_and(|c| c.is_ascii_digit() || c == '-' || c == '+'));
    if denominator == 0 || continues {
        return None;
    }
    let n: String = cs[i..i + numerator].iter().collect();
    let d: String = cs[i + numerator + 1..end].iter().collect();
    // Compared by their digits: long ones round to the same float.
    let size = |t: &str| {
        let t = t.trim_start_matches('0');
        (t.len(), t.to_owned())
    };
    (size(&n) < size(&d)).then_some((n, d, end))
}

/// A unit's spelling in Mitcad, as a value.
fn unit(name: &str) -> Option<&'static str> {
    Some(match name {
        "mm" => "mm",
        "cm" => "cm",
        "m" => "m",
        "um" | "µm" | "\u{3bc}m" => "um",
        "in" | "inch" => "in",
        "ft" => "ft",
        "yd" => "yd",
        "km" => "km",
        "mil" => "mil",
        "nm" => "nm",
        "deg" => "deg",
        "rad" => "rad",
        _ => return None,
    })
}

/// A unit's size in mm or radians.
fn unit_size(name: &str) -> Option<f64> {
    Some(match name {
        "mm" => 1.0,
        "cm" => 10.0,
        "m" => 1000.0,
        "um" | "µm" | "\u{3bc}m" => 0.001,
        "in" | "inch" => 25.4,
        "ft" => 304.8,
        "yd" => 914.4,
        "km" => 1e6,
        "mil" => 0.0254,
        "nm" => 1e-6,
        "deg" => std::f64::consts::PI / 180.0,
        "rad" => 1.0,
        _ => return None,
    })
}

/// The expression tree.
#[derive(Debug, Clone, PartialEq)]
enum Ast {
    Num(String),
    Unit(&'static str),
    Pi,
    Name(String),
    Neg(Box<Ast>),
    Bin(char, Box<Ast>, Box<Ast>),
    Call(String, Vec<Ast>),
    /// A rounding (`floor`, `ceil`, `round`, `trunc`) of a value to whole
    /// ones of a step; without one, of the unit Mitcad reads the value's
    /// plain numbers in.
    Rounded(String, Box<Ast>, Option<Box<Ast>>),
}

struct Parser<'a> {
    toks: Vec<Tok>,
    spans: Vec<TokSpan>,
    /// Whether a word that is none of [`unit`]'s is a unit all the same (an
    /// area's or a volume's).
    is_unit: &'a dyn Fn(&str) -> bool,
    pos: usize,
    depth: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > 64 {
            Err("expression nested too deeply".to_owned())
        } else {
            Ok(())
        }
    }

    fn expr(&mut self) -> Result<Ast, String> {
        self.enter()?;
        let mut a = self.term()?;
        while let Some(Tok::Op(c @ ('+' | '-'))) = self.peek().cloned() {
            self.pos += 1;
            let b = self.term()?;
            a = Ast::Bin(c, Box::new(a), Box::new(b));
        }
        self.depth -= 1;
        Ok(a)
    }

    fn term(&mut self) -> Result<Ast, String> {
        let mut a = self.unary()?;
        loop {
            match self.peek().cloned() {
                Some(Tok::Op(c @ ('*' | '/' | '%'))) => {
                    self.pos += 1;
                    let b = self.unary()?;
                    a = Ast::Bin(c, Box::new(a), Box::new(b));
                }
                Some(Tok::Id(_) | Tok::Num(_) | Tok::Mixed(..) | Tok::Op('(')) => {
                    let b = self.unary()?;
                    a = Ast::Bin('*', Box::new(a), Box::new(b));
                }
                _ => return Ok(a),
            }
        }
    }

    fn unary(&mut self) -> Result<Ast, String> {
        self.signed(true)
    }

    /// A signed operand; `glue`: a number takes the unit written after it
    /// (not in an exponent: `2^3 mm` is 8 mm).
    fn signed(&mut self, glue: bool) -> Result<Ast, String> {
        let sign = match self.peek() {
            Some(Tok::Op(c @ ('-' | '+'))) => *c,
            _ => return self.power(glue),
        };
        self.pos += 1;
        self.enter()?;
        let v = self.signed(glue)?;
        self.depth -= 1;
        Ok(if sign == '-' {
            Ast::Neg(Box::new(v))
        } else {
            v
        })
    }

    fn power(&mut self, glue: bool) -> Result<Ast, String> {
        let at = self.pos;
        let number = self.peek().is_some_and(|t| t.number().is_some());
        let mut base = self.atom()?;
        if glue && number {
            // A fraction of two numbers before a unit is one value (`1/2 in`);
            // after a division only one written closed up: `1 in / 1/2 in` is
            // 2, but `width / 10 / 2 mm` divides twice.
            if self.peek() == Some(&Tok::Op('/'))
                && let Some(d) = self.toks.get(self.pos + 1).and_then(Tok::number)
                && self.unit_at(self.pos + 2)
                && (!self.after_division(at) || self.closed_up(at, self.pos + 1))
            {
                self.pos += 2;
                base = Ast::Bin('/', Box::new(base), Box::new(d));
            }
            if self.unit_at(self.pos) {
                let feet = matches!(self.peek(), Some(Tok::Id(id)) if id == "ft");
                let unit = self.power(false)?;
                let one = unit == Ast::Unit("ft");
                let whole = Ast::Bin('*', Box::new(base), Box::new(unit));
                return if feet && one {
                    self.with_inches(whole)
                } else {
                    Ok(whole)
                };
            }
        }
        if let Some(Tok::Op('^')) = self.peek() {
            self.pos += 1;
            self.enter()?;
            let e = self.signed(false)?;
            self.depth -= 1;
            return Ok(Ast::Bin('^', Box::new(base), Box::new(e)));
        }
        Ok(base)
    }

    /// Feet with inches written after them (`5' 3"`, `5 ft 3 1/2 in`) are
    /// one length, their sum; anything else after the feet is left alone.
    fn with_inches(&mut self, feet: Ast) -> Result<Ast, String> {
        let start = self.pos;
        let number = |k: usize| self.toks.get(k).is_some_and(|t| t.number().is_some());
        if !number(start) {
            return Ok(feet);
        }
        let fraction = self.toks.get(start + 1) == Some(&Tok::Op('/')) && number(start + 2);
        let unit = start + if fraction { 3 } else { 1 };
        if !matches!(self.toks.get(unit), Some(Tok::Id(id)) if id == "in" || id == "inch") {
            return Ok(feet);
        }
        let inches = self.power(true)?;
        if !matches!(&inches, Ast::Bin('*', _, u) if **u == Ast::Unit("in")) {
            // Square inches and the like are none to add.
            self.pos = start;
            return Ok(feet);
        }
        Ok(Ast::Bin('+', Box::new(feet), Box::new(inches)))
    }

    /// Whether the operand that starts at token `i` is divided by: a `/`
    /// before it, past its signs.
    fn after_division(&self, i: usize) -> bool {
        self.toks[..i]
            .iter()
            .rev()
            .find(|t| !matches!(t, Tok::Op('+' | '-')))
            == Some(&Tok::Op('/'))
    }

    /// Whether the tokens `a` to `b` have no spaces between them.
    fn closed_up(&self, a: usize, b: usize) -> bool {
        self.spans[a..=b].windows(2).all(|w| w[0].1 == w[1].0)
    }

    /// Whether the token at `i` is a unit, not called as a function.
    fn unit_at(&self, i: usize) -> bool {
        matches!(self.toks.get(i), Some(Tok::Id(id)) if unit(id).is_some() || (self.is_unit)(id))
            && self.toks.get(i + 1) != Some(&Tok::Op('('))
    }

    fn atom(&mut self) -> Result<Ast, String> {
        let next = self.next();
        if let Some(n) = next.as_ref().and_then(Tok::number) {
            return Ok(n);
        }
        match next {
            Some(Tok::Op('(')) => {
                let v = self.expr()?;
                match self.next() {
                    Some(Tok::Op(')')) => Ok(v),
                    _ => Err("missing `)`".to_owned()),
                }
            }
            Some(Tok::Id(id)) => {
                if let Some(Tok::Op('(')) = self.peek() {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if matches!(self.peek(), Some(Tok::Op(')'))) {
                        self.pos += 1;
                    } else {
                        loop {
                            args.push(self.expr()?);
                            match self.next() {
                                Some(Tok::Op(',')) => continue,
                                Some(Tok::Op(')')) => break,
                                _ => {
                                    return Err(format!(
                                        "missing `)` after the arguments of `{id}`"
                                    ));
                                }
                            }
                        }
                    }
                    return Ok(Ast::Call(id, args));
                }
                if id == "pi" || id == "PI" {
                    return Ok(Ast::Pi);
                }
                if let Some(u) = unit(&id) {
                    return Ok(Ast::Unit(u));
                }
                Ok(Ast::Name(id))
            }
            Some(Tok::Op(c)) => Err(format!("unexpected `{c}`")),
            Some(Tok::Num(_) | Tok::Mixed(..)) | None => {
                Err("unexpected end of expression".to_owned())
            }
        }
    }
}

/// Precedence levels of the printed forms.
const ADD: u8 = 1;
const MUL: u8 = 2;
const UNARY: u8 = 3;
const POW: u8 = 4;
const ATOM: u8 = 5;

struct Printer<'a> {
    rename: &'a dyn Fn(&str) -> String,
}

impl Printer<'_> {
    /// The text and its precedence.
    fn print(&self, a: &Ast) -> Result<(String, u8), String> {
        Ok(match a {
            Ast::Num(n) => (n.clone(), ATOM),
            Ast::Unit(u) => (one(u), ATOM),
            Ast::Pi => ("PI".to_owned(), ATOM),
            Ast::Name(n) => ((self.rename)(n), ATOM),
            // (`-5 mm` is minus 5 mm: the suffix binds tighter.)
            Ast::Neg(x) if is_quantity(x) => (format!("-{}", self.print(x)?.0), UNARY),
            Ast::Neg(x) => (format!("-{}", self.at(x, UNARY)?), UNARY),
            Ast::Bin('*', x, y) if matches!(**y, Ast::Unit(_)) && matches!(**x, Ast::Num(_)) => {
                let (Ast::Num(n), Ast::Unit(u)) = (&**x, &**y) else {
                    unreachable!()
                };
                if *u == "nm" {
                    (format!("{n} * 0.000001 mm"), MUL)
                } else {
                    (format!("{n} {u}"), MUL)
                }
            }
            Ast::Bin(op, x, y) => match op {
                '+' | '-' => (
                    format!("{} {op} {}", self.at(x, ADD)?, self.at(y, MUL)?),
                    ADD,
                ),
                '%' => self.remainder(x, y)?,
                '*' | '/' => (
                    format!("{} {op} {}", self.at(x, MUL)?, self.at(y, UNARY)?),
                    MUL,
                ),
                // Right-associative in both; the exponent is a unary.
                _ => (format!("{}^{}", self.at(x, ATOM)?, self.at(y, UNARY)?), POW),
            },
            Ast::Call(f, args) => self.call(f, args)?,
            Ast::Rounded(f, x, step) => self.rounded(f, x, step.as_deref())?,
        })
    }

    /// Mitcad's rounding to a step: it takes a quotient within float noise
    /// of a whole number as that number, as SolidCraft's does, where
    /// `floor(x)` alone does not. `trunc` has no step and rounds that way by
    /// itself.
    fn rounded(&self, f: &str, x: &Ast, step: Option<&Ast>) -> Result<(String, u8), String> {
        let name = match f {
            "round" => "mround",
            "trunc" => {
                let Some(step) = step else {
                    return Ok((format!("trunc({})", self.at(x, ADD)?), ATOM));
                };
                let (x, step) = (self.at(x, MUL)?, self.at(step, UNARY)?);
                return Ok((format!("trunc({x} / {step}) * {step}"), MUL));
            }
            f => f,
        };
        let step = step.map_or_else(|| Ok("1".to_owned()), |s| self.at(s, ADD))?;
        Ok((format!("{name}({}; {step})", self.at(x, ADD)?), ATOM))
    }

    /// The remainder of `x` over `y` as SolidCraft has it, from 0 up to the
    /// size of `y`: Mitcad's `mod` of a positive divisor.
    fn remainder(&self, x: &Ast, y: &Ast) -> Result<(String, u8), String> {
        let (x, divisor) = (self.at(x, ADD)?, self.at(y, ADD)?);
        let text = if is_positive(y) {
            format!("mod({x}; {divisor})")
        } else {
            format!("mod({x}; abs({divisor}))")
        };
        Ok((text, ATOM))
    }

    /// `a` printed where precedence `min` is needed.
    fn at(&self, a: &Ast, min: u8) -> Result<String, String> {
        let (s, p) = self.print(a)?;
        Ok(if p < min { format!("({s})") } else { s })
    }

    fn args(&self, args: &[Ast]) -> Result<Vec<String>, String> {
        args.iter().map(|a| self.at(a, ADD)).collect()
    }

    fn call(&self, f: &str, args: &[Ast]) -> Result<(String, u8), String> {
        if f == "mod" {
            return match args {
                [x, y] => self.remainder(x, y),
                _ => Err(format!("`{f}` takes two arguments")),
            };
        }
        let a = self.args(args)?;
        let one = || -> Result<&String, String> {
            match a.as_slice() {
                [x] => Ok(x),
                _ => Err(format!("`{f}` takes one argument")),
            }
        };
        let two = || -> Result<(&String, &String), String> {
            match a.as_slice() {
                [x, y] => Ok((x, y)),
                _ => Err(format!("`{f}` takes two arguments")),
            }
        };
        let s = match f {
            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sqrt" | "abs" | "floor"
            | "ceil" | "round" | "exp" | "ln" | "log" => format!("{f}({})", one()?),
            // SolidCraft's take and give a plain number, Mitcad's an angle.
            "sinh" | "cosh" | "tanh" => {
                one()?;
                let angle = times_unit(args[0].clone(), "rad");
                format!("{f}({})", self.print(&angle)?.0)
            }
            "asinh" | "acosh" | "atanh" => {
                return Ok((format!("{f}({}) / (1 rad)", one()?), MUL));
            }
            "if" => match a.as_slice() {
                [c, x, y] => format!("if({c}; {x}; {y})"),
                _ => return Err("`if` takes a condition and two values".to_owned()),
            },
            "lt" | "le" | "gt" | "ge" | "eq" | "ne" => {
                let (x, y) = two()?;
                let sign = match f {
                    "lt" => "<",
                    "le" => "<=",
                    "gt" => ">",
                    "ge" => ">=",
                    "eq" => "==",
                    _ => "!=",
                };
                format!("if(({x}) {sign} ({y}); 1; 0)")
            }
            "log10" => format!("log({})", one()?),
            "atan2" | "pow" => {
                let (x, y) = two()?;
                format!("{f}({x}; {y})")
            }
            "min" | "max" => {
                if a.is_empty() {
                    return Err(format!("`{f}` needs arguments"));
                }
                format!("{f}({})", a.join("; "))
            }
            "hypot" => {
                let (x, y) = two()?;
                format!("sqrt(({x})^2 + ({y})^2)")
            }
            "trunc" => {
                let x = one()?;
                format!("if(({x}) < 0; ceil({x}); floor({x}))")
            }
            "sign" => {
                // (A comparison with 0 would take a tiny value as 0.)
                let x = one()?;
                return Ok((format!("sign({x}) - sign(-({x}))"), ADD));
            }
            _ => return Err(format!("unknown function `{f}`")),
        };
        Ok((s, ATOM))
    }
}

/// `a` times one of a unit.
fn times_unit(a: Ast, unit: &'static str) -> Ast {
    Ast::Bin('*', Box::new(a), Box::new(Ast::Unit(unit)))
}

/// Whether `a` is a number with a unit that Mitcad writes the same way.
fn is_quantity(a: &Ast) -> bool {
    matches!(a, Ast::Bin('*', x, y)
        if matches!(**x, Ast::Num(_)) && matches!(**y, Ast::Unit(u) if u != "nm"))
}

/// Whether `a` is written out of numbers and units alone so that it cannot
/// be negative (`3`, `1 in`, `1 / 2 * (1 in)`).
fn is_positive(a: &Ast) -> bool {
    match a {
        Ast::Num(_) | Ast::Unit(_) | Ast::Pi => true,
        Ast::Bin('+' | '*' | '/', x, y) => is_positive(x) && is_positive(y),
        Ast::Bin('^', x, _) => is_positive(x),
        _ => false,
    }
}

/// What a value measures: its powers of a length and of an angle (`[1, 0]`
/// a length, `[2, 0]` an area, `[0, 0]` a plain number), as far as they can
/// be told from the expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measure(Option<[i8; 2]>);

impl Measure {
    pub const PLAIN: Self = Self(Some([0, 0]));
    pub const LENGTH: Self = Self(Some([1, 0]));
    pub const ANGLE: Self = Self(Some([0, 1]));
    /// Something else, or a sum of different ones.
    pub const OTHER: Self = Self(None);

    /// A length's power: 2 an area, 3 a volume.
    pub const fn length_power(power: i8) -> Self {
        Self(Some([power, 0]))
    }

    fn of_unit(unit: &str) -> Self {
        match unit {
            "deg" | "rad" => Self::ANGLE,
            _ => Self::LENGTH,
        }
    }

    /// Both powers through `f`.
    fn each(self, f: impl Fn(i8) -> Option<i8>) -> Self {
        Self(self.0.and_then(|[l, a]| Some([f(l)?, f(a)?])))
    }

    fn times(self, other: Self) -> Self {
        let (Some([l, a]), Some([m, b])) = (self.0, other.0) else {
            return Self::OTHER;
        };
        Self(l.checked_add(m).zip(a.checked_add(b)).map(|(l, a)| [l, a]))
    }

    fn over(self, other: Self) -> Self {
        self.times(other.each(i8::checked_neg))
    }

    /// To the power `exponent`, which tells it only as a whole number
    /// written out; a plain number stays one.
    fn raised(self, exponent: &Ast) -> Self {
        if self == Self::PLAIN {
            return self;
        }
        match whole(exponent) {
            Some(n) => self.each(|p| p.checked_mul(n)),
            None => Self::OTHER,
        }
    }

    fn root(self) -> Self {
        self.each(|p| (p % 2 == 0).then_some(p / 2))
    }

    /// The value of the function `f` whose arguments (of `if`, the two
    /// values) measure this.
    fn through(self, f: &str) -> Self {
        match f {
            "asin" | "acos" | "atan" | "atan2" => Self::ANGLE,
            "abs" | "floor" | "ceil" | "round" | "trunc" | "min" | "max" | "hypot" | "mod"
            | "if" => self,
            "sqrt" => self.root(),
            _ => Self::PLAIN,
        }
    }
}

/// A small whole number written out (`2`, `-1`).
fn whole(a: &Ast) -> Option<i8> {
    match a {
        Ast::Num(n) => {
            let v = n.parse::<f64>().ok()?;
            (0..=16_i8).find(|k| (f64::from(*k) - v).abs() < 1e-12)
        }
        Ast::Neg(x) => whole(x)?.checked_neg(),
        _ => None,
    }
}

/// What `a` measures as it is written: a plain number beside a length is
/// neither.
fn measure(a: &Ast, of: &dyn Fn(&str) -> Measure) -> Measure {
    let same = |x: Measure, y: Measure| if x == y { x } else { Measure::OTHER };
    let all = |args: &[Ast]| {
        args.iter()
            .map(|a| measure(a, of))
            .reduce(same)
            .unwrap_or(Measure::OTHER)
    };
    match a {
        Ast::Num(_) | Ast::Pi => Measure::PLAIN,
        Ast::Unit(u) => Measure::of_unit(u),
        Ast::Name(n) => of(n),
        Ast::Neg(x) => measure(x, of),
        Ast::Bin(op, x, y) => match op {
            '+' | '-' | '%' => same(measure(x, of), measure(y, of)),
            '*' => measure(x, of).times(measure(y, of)),
            '/' => measure(x, of).over(measure(y, of)),
            _ => measure(x, of).raised(y),
        },
        Ast::Call(f, args) => match (f.as_str(), args.as_slice()) {
            ("if", [_, values @ ..]) => all(values),
            ("pow", [x, e]) => measure(x, of).raised(e),
            _ => all(args).through(f),
        },
        Ast::Rounded(_, x, _) => measure(x, of),
    }
}

/// `a` with the plain numbers its sines, cosines and tangents take in
/// degrees.
fn in_degrees(a: Ast, of: &dyn Fn(&str) -> Measure) -> Result<Ast, String> {
    let inner = |x: Box<Ast>| in_degrees(*x, of).map(Box::new);
    Ok(match a {
        Ast::Neg(x) => Ast::Neg(inner(x)?),
        Ast::Bin(op, x, y) => Ast::Bin(op, inner(x)?, inner(y)?),
        Ast::Rounded(f, x, step) => Ast::Rounded(f, inner(x)?, step),
        Ast::Call(f, args) => {
            let mut args = args
                .into_iter()
                .map(|x| in_degrees(x, of))
                .collect::<Result<Vec<_>, _>>()?;
            if matches!(f.as_str(), "sin" | "cos" | "tan")
                && let [x] = args.as_mut_slice()
            {
                match measure(x, of) {
                    Measure::ANGLE => {}
                    Measure::PLAIN => {
                        *x = times_unit(x.clone(), "deg");
                    }
                    _ => {
                        return Err(format!(
                            "its {f} is of something that is neither a number nor an angle"
                        ));
                    }
                }
            }
            Ast::Call(f, args)
        }
        other => other,
    })
}

/// How a place of the file reads its numbers without a unit
/// (`crates/doc/src/expr.rs`, `Defaults`, and `eval.rs`, `val`), each as
/// the unit to write, a length's name; `None` where MitCad reads such a
/// number so by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// A number that is the whole expression (`5`), where a length is
    /// wanted.
    pub lone: Option<&'static str>,
    /// One beside a length, and any other expression without a unit where
    /// a length is wanted (`3 / 8`).
    pub length: Option<&'static str>,
    /// One beside an area: this length's square.
    pub area: Option<&'static str>,
    /// One beside a volume: this length's cube.
    pub volume: Option<&'static str>,
    /// Whether a length is wanted.
    pub wants_length: bool,
    /// Whether sines, cosines and tangents take a plain number in degrees
    /// where MitCad's there take it in radians (an equation curve).
    pub degrees: bool,
}

/// An expression in MitCad's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translated {
    pub text: String,
    /// It adds a number without a unit to something whose measure cannot
    /// be told: the number stays as it is written.
    pub unclear: bool,
}

/// Writes the units of the numbers without one that stand beside a length,
/// an area or a volume, and those the roundings round in.
struct Units<'a> {
    reading: Reading,
    of: &'a dyn Fn(&str) -> Measure,
    /// Whether the numbers get their units.
    numbers: bool,
    unclear: bool,
}

impl Units<'_> {
    /// `a` with those units, and what it measures.
    fn read(&mut self, a: Ast) -> Result<(Ast, Measure), String> {
        Ok(match a {
            Ast::Num(_) | Ast::Pi => (a, Measure::PLAIN),
            Ast::Unit(u) => (Ast::Unit(u), Measure::of_unit(u)),
            Ast::Name(n) => {
                let m = (self.of)(&n);
                (Ast::Name(n), m)
            }
            Ast::Neg(x) => {
                let (x, m) = self.read(*x)?;
                (Ast::Neg(Box::new(x)), m)
            }
            Ast::Rounded(f, x, step) => {
                let (x, m) = self.read(*x)?;
                (Ast::Rounded(f, Box::new(x), step), m)
            }
            Ast::Bin(op, x, y) => {
                let mut sides = [self.read(*x)?, self.read(*y)?];
                let m = match op {
                    '+' | '-' | '%' => self.side_by_side(&mut sides),
                    '*' => sides[0].1.times(sides[1].1),
                    '/' => sides[0].1.over(sides[1].1),
                    _ => sides[0].1.raised(&sides[1].0),
                };
                let [(x, _), (y, _)] = sides;
                (Ast::Bin(op, Box::new(x), Box::new(y)), m)
            }
            Ast::Call(f, args) => {
                let mut args = args
                    .into_iter()
                    .map(|x| self.read(x))
                    .collect::<Result<Vec<_>, _>>()?;
                let rounds = matches!(f.as_str(), "floor" | "ceil" | "round" | "trunc");
                if rounds && args.len() == 1 {
                    let (x, m) = args.remove(0);
                    let step = self.step(&f, m)?.map(Box::new);
                    return Ok((Ast::Rounded(f, Box::new(x), step), m));
                }
                let m = match (f.as_str(), args.as_mut_slice()) {
                    ("if", [_, values @ ..]) => self.side_by_side(values),
                    ("pow", [(_, m), (e, _)]) => m.raised(e),
                    (
                        "min" | "max" | "hypot" | "mod" | "atan2" | "lt" | "le" | "gt" | "ge"
                        | "eq" | "ne",
                        values,
                    ) => self.side_by_side(values).through(&f),
                    (_, [(_, m)]) => m.through(&f),
                    _ => Measure::OTHER.through(&f),
                };
                let args = args.into_iter().map(|(x, _)| x).collect();
                (Ast::Call(f, args), m)
            }
        })
    }

    /// One of the unit in which the file's `f` rounds a value that measures
    /// `m`; `None`: the one MitCad reads its plain numbers in, so that both
    /// round alike.
    fn step(&self, f: &str, m: Measure) -> Result<Option<Ast>, String> {
        let of = |unit: Option<&'static str>, power| {
            unit.map(|u| match power {
                1 => times_unit(Ast::Num("1".to_owned()), u),
                _ => to_the(Ast::Unit(u), power),
            })
        };
        let r = self.reading;
        Ok(match m.0 {
            Some([0, 0]) => None,
            Some([1, 0]) => of(r.length, 1),
            Some([2, 0]) => of(r.area, 2),
            Some([3, 0]) => of(r.volume, 3),
            // (An equation curve's plain angles are radians to MitCad.)
            Some([0, 1]) => of(r.degrees.then_some("deg"), 1),
            // Anything else in millimetres and radians, as SolidCraft has it.
            Some([length, angle]) => [("mm", length), ("rad", angle)]
                .into_iter()
                .filter(|(_, power)| *power != 0)
                .map(|(unit, power)| to_the(Ast::Unit(unit), power))
                .reduce(|x, y| Ast::Bin('*', Box::new(x), Box::new(y))),
            None if r.length.or(r.area).or(r.volume).is_some() || r.degrees => {
                return Err(format!(
                    "its {f} rounds something that cannot be told to be a length or a number, \
                     and the file rounds lengths in another unit than MitCad"
                ));
            }
            None => None,
        })
    }

    /// Values added, compared or chosen between: the plain ones are read
    /// as what the others measure.
    fn side_by_side(&mut self, values: &mut [(Ast, Measure)]) -> Measure {
        let all = values
            .iter()
            .map(|(_, m)| *m)
            .filter(|m| *m != Measure::PLAIN)
            .reduce(|x, y| if x == y { x } else { Measure::OTHER })
            .unwrap_or(Measure::PLAIN);
        if all != Measure::PLAIN {
            for (a, m) in values.iter_mut().filter(|(_, m)| *m == Measure::PLAIN) {
                self.write(a, all);
                *m = all;
            }
        }
        all
    }

    /// The plain `a` with the unit it is read in as `m`. (0 is 0 in every
    /// unit; an angle's numbers are degrees in both programs, but for an
    /// equation curve's in MitCad.)
    fn write(&mut self, a: &mut Ast, m: Measure) {
        if !self.numbers || whole(a) == Some(0) {
            return;
        }
        let (unit, power) = match m.0 {
            Some([1, 0]) => (self.reading.length, 1),
            Some([2, 0]) => (self.reading.area, 2),
            Some([3, 0]) => (self.reading.volume, 3),
            Some([0, 1]) => (self.reading.degrees.then_some("deg"), 1),
            Some(_) => return,
            None => {
                self.unclear |= self.reading.length.is_some();
                return;
            }
        };
        if let Some(unit) = unit {
            *a = with_unit(a.clone(), unit, power);
        }
    }
}

/// `a` to a whole power.
fn to_the(a: Ast, power: i8) -> Ast {
    let size = Ast::Num(power.unsigned_abs().to_string());
    let exponent = if power < 0 {
        Ast::Neg(Box::new(size))
    } else {
        size
    };
    Ast::Bin('^', Box::new(a), Box::new(exponent))
}

/// `a` times a unit's power; the unit goes inside a sign (`-1` is
/// `-1 in`, minus one inch).
fn with_unit(a: Ast, unit: &'static str, power: i8) -> Ast {
    if let Ast::Neg(x) = a {
        return Ast::Neg(Box::new(with_unit(*x, unit, power)));
    }
    match power {
        1 => times_unit(a, unit),
        _ => Ast::Bin('*', Box::new(a), Box::new(to_the(Ast::Unit(unit), power))),
    }
}

/// Whether `s` is one number without a unit and nothing else (`5`, `-2,5`,
/// the mixed number `2 1/8`), as SolidCraft's `is_bare_number` tells it.
fn is_lone_number(s: &str) -> bool {
    let Ok(toks) = lex(s) else { return false };
    let number = match toks.as_slice() {
        [Tok::Op('-' | '+'), rest @ ..] => rest,
        all => all,
    };
    matches!(number, [Tok::Num(_) | Tok::Mixed(..)])
}

/// `s` in Mitcad's language; parameter names go through `rename`. An
/// error says what SolidCraft's grammar does not read. What depends on the
/// place's units is left to Mitcad's: numbers without one, and what a
/// length is rounded in.
pub fn translate(s: &str, rename: &dyn Fn(&str) -> String) -> Result<String, String> {
    Ok(Printer { rename }.print(&parse(s, &|_| false)?)?.0)
}

/// [`translate`] of an expression whose numbers without a unit the file
/// reads as `reading` says: each that stands beside a length (`w - 1`), an
/// area or a volume gets its unit; a factor and a count (`h * (n - 1)`) stay
/// plain. A rounding rounds in the file's unit. `of` tells what a name
/// measures, `is_unit` whether it is an area's or a volume's unit rather
/// than a value (`3 cm²`).
pub fn translate_reading(
    s: &str,
    rename: &dyn Fn(&str) -> String,
    of: &dyn Fn(&str) -> Measure,
    is_unit: &dyn Fn(&str) -> bool,
    reading: Reading,
) -> Result<Translated, String> {
    let written = parse(s, is_unit)?;
    let mut units = Units {
        reading,
        of,
        numbers: true,
        unclear: false,
    };
    let (mut ast, m) = units.read(written.clone())?;
    if m == Measure::PLAIN && reading.wants_length {
        if is_lone_number(s) {
            units.reading.length = reading.lone;
        }
        units.write(&mut ast, Measure::LENGTH);
    }
    let unclear = units.unclear;
    if unclear {
        // The numbers stay as they are written; roundings keep their unit.
        units.reading = reading;
        units.numbers = false;
        ast = units.read(written)?.0;
    }
    if reading.degrees {
        ast = in_degrees(ast, of)?;
    }
    Ok(Translated {
        text: Printer { rename }.print(&ast)?.0,
        unclear,
    })
}

/// What `s` measures as SolidCraft reads it (a number beside a length is
/// one); [`Measure::OTHER`] where it cannot be told.
pub fn measured(s: &str, of: &dyn Fn(&str) -> Measure, is_unit: &dyn Fn(&str) -> bool) -> Measure {
    let reading = Reading {
        lone: None,
        length: None,
        area: None,
        volume: None,
        wants_length: false,
        degrees: false,
    };
    let mut units = Units {
        reading,
        of,
        numbers: true,
        unclear: false,
    };
    parse(s, is_unit)
        .and_then(|a| units.read(a))
        .map_or(Measure::OTHER, |(_, m)| m)
}

/// `s` as a length in SolidCraft's own language with the units of its
/// numbers written, for a place where it is put into a larger expression:
/// a lone number is millimetres, any other without a unit in `unit`.
pub fn as_length(
    s: &str,
    unit: &str,
    of: &dyn Fn(&str) -> Measure,
    is_unit: &dyn Fn(&str) -> bool,
) -> String {
    let s = without_formula_marker(s).trim();
    if is_lone_number(s) {
        format!("{s} mm")
    } else if measured(s, of, is_unit) == Measure::PLAIN {
        format!("({s}) * 1 {unit}")
    } else {
        s.to_owned()
    }
}

/// One of a length's unit as a value in MitCad's language (`(1 in)`).
pub fn one(unit: &str) -> String {
    match unit {
        "nm" => "(0.000001 mm)".to_owned(),
        _ => format!("(1 {unit})"),
    }
}

/// A length's unit by its name in the file (a design's or a parameter's),
/// as [`Reading`] takes it, and its size in mm.
pub fn length_unit(name: &str) -> Option<(&'static str, f64)> {
    let unit = unit(name.trim()).filter(|u| !matches!(*u, "deg" | "rad"))?;
    Some((unit, unit_size(unit)?))
}

fn parse(s: &str, is_unit: &dyn Fn(&str) -> bool) -> Result<Ast, String> {
    let (toks, spans) = lex_spans(s)?;
    if toks.is_empty() {
        return Err("empty expression".to_owned());
    }
    let mut p = Parser {
        toks,
        spans,
        is_unit,
        pos: 0,
        depth: 0,
    };
    let ast = p.expr()?;
    if p.pos != p.toks.len() {
        return Err(format!("unexpected `{}`", s.trim()));
    }
    Ok(ast)
}

/// The parameter names an expression refers to.
pub fn references(s: &str) -> Vec<String> {
    let Ok(toks) = lex(s) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        if let Tok::Id(id) = t {
            let call = matches!(toks.get(i + 1), Some(Tok::Op('(')));
            if !call && unit(id).is_none() && id != "pi" && id != "PI" && !out.contains(id) {
                out.push(id.clone());
            }
        }
    }
    out
}

/// A number (with an optional unit) and nothing else: its value in mm or
/// radians (bare numbers taken as `bare`, the factor of a unit-less number:
/// 1 for mm, π/180 for degrees).
pub fn literal(s: &str, bare: f64) -> Option<f64> {
    let toks = lex(s).ok()?;
    let (sign, rest) = match toks.first() {
        Some(Tok::Op('-')) => (-1.0, &toks[1..]),
        Some(Tok::Op('+')) => (1.0, &toks[1..]),
        _ => (1.0, &toks[..]),
    };
    match rest {
        [Tok::Num(n)] => Some(sign * n.parse::<f64>().ok()? * bare),
        [Tok::Num(n), Tok::Id(u)] => Some(sign * n.parse::<f64>().ok()? * unit_size(u)?),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> String {
        translate(s, &|n| n.to_owned()).unwrap()
    }

    /// Lengths `w`, `h` and `x`, an angle `ang`, plain numbers `n` and `t`,
    /// an area `area`; anything else cannot be told.
    fn measures(name: &str) -> Measure {
        match name {
            "w" | "h" | "x" => Measure::LENGTH,
            "n" | "t" => Measure::PLAIN,
            "ang" => Measure::ANGLE,
            "area" | "cm²" => Measure::length_power(2),
            _ => Measure::OTHER,
        }
    }

    fn is_unit(name: &str) -> bool {
        name == "cm²"
    }

    /// A length of a feature in a design in inches.
    const IN_INCHES: Reading = Reading {
        lone: None,
        length: Some("in"),
        area: None,
        volume: None,
        wants_length: true,
        degrees: false,
    };

    fn read(s: &str, reading: Reading) -> Result<Translated, String> {
        translate_reading(s, &|n| n.to_owned(), &measures, &is_unit, reading)
    }

    #[test]
    fn plain_numbers_in_sines_become_degrees() {
        let reading = Reading {
            length: None,
            degrees: true,
            ..IN_INCHES
        };
        let t = |s: &str| read(s, reading).map(|r| r.text);
        for (s, want) in [
            ("w * sin(30)", "w * sin(30 deg)"),
            ("w * cos(t * n)", "w * cos(t * n * (1 deg))"),
            ("sin(ang)", "sin(ang)"),
            ("sin(ang * t) + tan(45 deg)", "sin(ang * t) + tan(45 deg)"),
            ("sin(w / (2 mm))", "sin(w / (2 mm) * (1 deg))"),
            // A number beside an angle too (the same fault elsewhere,
            // mitcad#7188).
            ("sin(ang + t)", "sin(ang + t * (1 deg))"),
            (
                "w * cos(max(ang, 5) - 10)",
                "w * cos(max(ang; 5 deg) - 10 deg)",
            ),
        ] {
            assert_eq!(t(s).as_deref(), Ok(want), "{s}");
        }
        assert!(t("sin(w)").is_err());
        assert!(t("sin(ang + w)").is_err());
        // The unit written makes a length of the sum the sine divides.
        let both = Reading {
            degrees: true,
            ..IN_INCHES
        };
        assert_eq!(
            read("w * sin((w - 1) / h) + 2", both).unwrap().text,
            "w * sin((w - 1 in) / h * (1 deg)) + 2 in"
        );
    }

    /// A number without a unit beside a length gets the unit it is read in
    /// (mitcad#7173): in sums, in what functions compare or choose between;
    /// a factor and a count stay plain numbers.
    #[test]
    fn numbers_beside_a_length_get_their_unit() {
        for (s, want) in [
            // Sums.
            ("w - 1", "w - 1 in"),
            ("1 - w", "1 in - w"),
            ("-1 + w", "-1 in + w"),
            ("w / 2 + 3", "w / 2 + 3 in"),
            ("(w + h) - 0.5", "w + h - 0.5 in"),
            ("w - 1 - 2", "w - 1 in - 2 in"),
            ("w - (1 + 2)", "w - (1 + 2) * (1 in)"),
            ("w - 1/2", "w - 1 / 2 * (1 in)"),
            ("w - 2 1/8", "w - (2 + 1 / 8) * (1 in)"),
            ("w - n", "w - n * (1 in)"),
            ("w + 0", "w + 0"),
            ("=w - ,5", "w - .5 in"),
            // Products: factors and counts.
            ("2 * w", "2 * w"),
            ("h * (n - 1)", "h * (n - 1)"),
            ("h * (n - 1) + 2", "h * (n - 1) + 2 in"),
            ("(w - 1) * (n + 1)", "(w - 1 in) * (n + 1)"),
            ("n * (w - 1) / h * h", "n * (w - 1 in) / h * h"),
            ("h * ((w - 1) / x - 2)", "h * ((w - 1 in) / x - 2)"),
            ("w * h / (w - 1)", "w * h / (w - 1 in)"),
            // Mixed units: a number that has one keeps it.
            ("w - 1 mm", "w - 1 mm"),
            ("w - 3 cm + 1", "w - 3 cm + 1 in"),
            ("5 mm + 1", "5 mm + 1 in"),
            ("(w - 1) + 2 ft", "w - 1 in + 2 ft"),
            // Functions.
            ("max(w, 1)", "max(w; 1 in)"),
            ("min(1, 2, w)", "min(1 in; 2 in; w)"),
            ("if(n, w, 1)", "if(n; w; 1 in)"),
            (
                "if(gt(w, 4), h, n * h)",
                "if(if((w) > (4 in); 1; 0); h; n * h)",
            ),
            ("w * sin(atan2(h, 1))", "w * sin(atan2(h; 1 in))"),
            ("sqrt(w^2 + h^2) - 1", "sqrt(w^2 + h^2) - 1 in"),
            ("w % 1", "mod(w; 1 in)"),
            ("abs(w - 1)", "abs(w - 1 in)"),
            // Whole expressions: a lone number is millimetres, any other
            // plain value is in the design's unit.
            ("5", "5"),
            ("-2,5", "-2.5"),
            ("2 1/8", "2 + 1 / 8"),
            ("3 / 8", "3 / 8 * (1 in)"),
            ("n", "n * (1 in)"),
            ("w", "w"),
            // An angle's number is degrees in both programs.
            ("w * cos(ang + 5)", "w * cos(ang + 5)"),
        ] {
            let got = read(s, IN_INCHES).unwrap();
            assert_eq!(
                got,
                Translated {
                    text: want.to_owned(),
                    unclear: false
                },
                "{s}"
            );
        }
    }

    /// What a count or an angle wants stays plain as a whole; the units of
    /// areas and volumes are the lengths' powers.
    #[test]
    fn a_place_reads_its_numbers_its_own_way() {
        let count = Reading {
            wants_length: false,
            ..IN_INCHES
        };
        assert_eq!(read("n - 1", count).unwrap().text, "n - 1");
        assert_eq!(
            read("floor((w - 1) / (2 in))", count).unwrap().text,
            "floor((w - 1 in) / (2 in); 1)"
        );
        assert_eq!(read("area + 1", count).unwrap().text, "area + 1");
        let powers = Reading {
            area: Some("in"),
            volume: Some("in"),
            ..count
        };
        assert_eq!(
            read("area + 1", powers).unwrap().text,
            "area + 1 * (1 in)^2"
        );
        assert_eq!(
            read("area * w - 2", powers).unwrap().text,
            "area * w - 2 * (1 in)^3"
        );
        // A lone number in a parameter of a unit MitCad does not have.
        let nanometres = Reading {
            lone: Some("nm"),
            length: Some("nm"),
            ..IN_INCHES
        };
        assert_eq!(read("5", nanometres).unwrap().text, "5 * 0.000001 mm");
        // Read alike by MitCad: written as it is.
        let alike = Reading {
            length: None,
            ..IN_INCHES
        };
        for s in ["w - 1", "3 / 8", "max(w, 1)", "foo - 1"] {
            let got = read(s, alike).unwrap();
            assert_eq!(got.text, t(s), "{s}");
            assert!(!got.unclear, "{s}");
        }
    }

    /// Where it cannot be told what the number stands beside, nothing of
    /// the expression changes and it says so.
    #[test]
    fn what_cannot_be_told_stays_as_it_is_written() {
        for s in ["foo - 1", "w^n + 2", "max(w - 1, foo, 3)", "w + ang - 1"] {
            let got = read(s, IN_INCHES).unwrap();
            assert!(got.unclear, "{s}");
            assert_eq!(got.text, t(s), "{s}");
        }
        for s in ["foo", "2 * foo", "foo - 1 in", "(w - 1) * foo"] {
            assert!(!read(s, IN_INCHES).unwrap().unclear, "{s}");
        }
    }

    #[test]
    fn a_length_put_into_an_expression_has_its_unit() {
        for (s, want) in [
            ("0.1", "0.1 mm"),
            ("=0.1", "0.1 mm"),
            ("1 1/16", "1 1/16 mm"),
            ("1/16", "(1/16) * 1 in"),
            ("n", "(n) * 1 in"),
            ("w - 1", "w - 1"),
            ("2 mm", "2 mm"),
            ("foo + 0.1", "foo + 0.1"),
        ] {
            assert_eq!(as_length(s, "in", &measures, &is_unit), want, "{s}");
        }
        assert_eq!(measured("w - 1", &measures, &is_unit), Measure::LENGTH);
        assert_eq!(measured("w / h - 1", &measures, &is_unit), Measure::PLAIN);
        assert_eq!(measured("w +", &measures, &is_unit), Measure::OTHER);
        assert_eq!(length_unit(" inch "), Some(("in", 25.4)));
        assert_eq!(length_unit("deg"), None);
        assert_eq!(length_unit(""), None);
    }

    #[test]
    fn expressions_keep_their_reading() {
        assert_eq!(t("40 mm"), "40 mm");
        assert_eq!(t("width / 2"), "width / 2");
        assert_eq!(t("2 * width + 5 mm"), "2 * width + 5 mm");
        assert_eq!(t("2 width"), "2 * width");
        assert_eq!(t("(a + 2) mm"), "(a + 2) * (1 mm)");
        assert_eq!(t("a - (b - c)"), "a - (b - c)");
        assert_eq!(t("a / (b * c)"), "a / (b * c)");
        assert_eq!(t("-2^2"), "-2^2");
        assert_eq!(t("(10 mm)^2"), "(10 mm)^2");
        assert_eq!(t("2,5 mm"), "2.5 mm");
        assert_eq!(t("max(1,2)"), "max(1; 2)");
        assert_eq!(t("atan2(h; w)"), "atan2(h; w)");
        assert_eq!(t("2*pi"), "2 * PI");
        assert_eq!(t("30°"), "30 deg");
        assert_eq!(t("2 1/8\""), "(2 + 1 / 8) * (1 in)");
        assert_eq!(t("hypot(a, b)"), "sqrt((a)^2 + (b)^2)");
        assert_eq!(t("mod(a, 3)"), "mod(a; 3)");
        assert_eq!(t("log10(x)"), "log(x)");
        assert_eq!(t("5 nm"), "5 * 0.000001 mm");
        assert!(translate("foo(1)", &|n| n.to_owned()).is_err());
        assert!(translate("1 +", &|n| n.to_owned()).is_err());
        assert_eq!(translate("E * 2", &|n| format!("{n}_")).unwrap(), "E_ * 2");
    }

    /// A number and the unit after it are one value (mitcad#7185), bound
    /// tighter than a division; the cases are SolidCraft's own.
    #[test]
    fn a_number_and_its_unit_are_one_value() {
        for (s, want) in [
            ("10 mm / 2 mm", "10 mm / (2 mm)"),
            ("10mm/2mm", "10 mm / (2 mm)"),
            ("w / 10 mm", "w / (10 mm)"),
            ("w / (10 mm)", "w / (10 mm)"),
            ("6 mm / 2 mm * 3", "6 mm / (2 mm) * 3"),
            ("7 in % 2 in", "mod(7 in; 2 in)"),
            ("-10 mm / 2 mm", "-10 mm / (2 mm)"),
            ("w / -2 mm", "w / -2 mm"),
            ("w / 2 1/2 in", "w / ((2 + 1 / 2) * (1 in))"),
            // The unit keeps its own power; an exponent is a plain number.
            ("8 mm^3 / 2 mm^2", "8 * (1 mm)^3 / (2 * (1 mm)^2)"),
            ("2^3 mm", "2^3 * (1 mm)"),
            ("w^2 / 2 mm", "w^2 / (2 mm)"),
            // A fraction before a unit is one value; after a division only
            // one without spaces.
            ("1/2 in", "1 / 2 * (1 in)"),
            ("w * 3/4\"", "w * (3 / 4 * (1 in))"),
            ("w * 3 / 4 in", "w * (3 / 4 * (1 in))"),
            ("1 in / 1/2 in", "1 in / (1 / 2 * (1 in))"),
            ("w / 10 / 2 mm", "w / 10 / (2 mm)"),
            ("w / -10 / 2 mm", "w / -10 / (2 mm)"),
            ("w / 10/2 mm", "w / (10 / 2 * (1 mm))"),
            // Feet with inches are their sum.
            ("5' 3\"", "5 ft + 3 in"),
            ("w / 5' 3\"", "w / (5 ft + 3 in)"),
            ("w * 3 / 1' 6 in", "w * (3 / 1 * (1 ft) + 6 in)"),
            ("-5 ft 3 1/2 inch", "-(5 ft + (3 + 1 / 2) * (1 in))"),
            ("2 * 5' 3/4\"", "2 * (5 ft + 3 / 4 * (1 in))"),
            ("5 ft 3", "5 ft * 3"),
            ("5 ft 3 mm", "5 ft * (3 mm)"),
            ("5 ft 3 in^2", "5 ft * (3 * (1 in)^2)"),
            ("5 ft^2 3 in", "5 * (1 ft)^2 * (3 in)"),
            // No unit after the number: a product, as before.
            ("w / 2 h", "w / 2 * h"),
            ("w / 2 (1 mm)", "w / 2 * (1 mm)"),
            ("w / mm", "w / (1 mm)"),
            ("(10 / 2) mm", "10 / 2 * (1 mm)"),
        ] {
            assert_eq!(t(s), want, "{s}");
        }
        // Areas' and volumes' units too, where the word is no value.
        let alike = Reading {
            length: None,
            ..IN_INCHES
        };
        assert_eq!(
            read("area / 2 cm²", alike).unwrap().text,
            "area / (2 * cm²)"
        );
        assert_eq!(t("area / 2 cm²"), "area / 2 * cm²");
        assert_eq!(measured("w / 2 mm", &measures, &is_unit), Measure::PLAIN);
        assert_eq!(
            measured("area / 2 cm²", &measures, &is_unit),
            Measure::PLAIN
        );
        // A count over a length in a design in inches stays a count.
        assert_eq!(
            read("h * (w / 10 mm - 1)", IN_INCHES).unwrap().text,
            "h * (w / (10 mm) - 1)"
        );
    }

    /// A length is rounded in the unit the file reads the place's numbers
    /// in (mitcad#7185), to a step, which float noise does not cross.
    #[test]
    fn roundings_round_in_the_files_unit() {
        for (s, want) in [
            ("floor(w)", "floor(w; 1 in)"),
            ("ceil(w - 1)", "ceil(w - 1 in; 1 in)"),
            ("round(w / 2)", "mround(w / 2; 1 in)"),
            ("trunc(w)", "trunc(w / (1 in)) * (1 in)"),
            ("2 * trunc(w - h)", "2 * (trunc((w - h) / (1 in)) * (1 in))"),
            ("floor(76.2 mm) + 1", "floor(76.2 mm; 1 in) + 1 in"),
            // Counts and angles round alike in both.
            ("h * floor(w / 10 mm)", "h * floor(w / (10 mm); 1)"),
            ("h * trunc(n / 2)", "h * trunc(n / 2)"),
            ("w * cos(floor(ang))", "w * cos(floor(ang; 1))"),
            ("floor(2.7)", "floor(2.7; 1) * (1 in)"),
            // An area of a feature is rounded in square millimetres.
            ("floor(area) / w", "floor(area; 1) / w"),
            // What is no length, angle, area or volume: in millimetres.
            ("w * w * floor(2 / w)", "w * w * floor(2 / w; (1 mm)^-1)"),
        ] {
            let got = read(s, IN_INCHES).unwrap();
            assert_eq!(got.text, want, "{s}");
            assert!(!got.unclear, "{s}");
        }
        let alike = Reading {
            length: None,
            ..IN_INCHES
        };
        for (s, want) in [
            ("floor(w - 1)", "floor(w - 1; 1)"),
            ("round(w)", "mround(w; 1)"),
            ("trunc(w)", "trunc(w)"),
            ("floor(foo)", "floor(foo; 1)"),
        ] {
            assert_eq!(read(s, alike).unwrap().text, want, "{s}");
        }
        let powers = Reading {
            area: Some("in"),
            wants_length: false,
            ..IN_INCHES
        };
        assert_eq!(
            read("ceil(area)", powers).unwrap().text,
            "ceil(area; (1 in)^2)"
        );
        // An equation curve's angles.
        let formula = Reading {
            degrees: true,
            ..IN_INCHES
        };
        assert_eq!(
            read("w * sin(floor(ang)) * sin(floor(t))", formula)
                .unwrap()
                .text,
            "w * sin(floor(ang; 1 deg)) * sin(floor(t; 1) * (1 deg))"
        );
        // A sum that cannot be told stays, its roundings are the file's.
        let got = read("floor(w) + foo - 1", IN_INCHES).unwrap();
        assert!(got.unclear);
        assert_eq!(got.text, "floor(w; 1 in) + foo - 1");
        // What is rounded cannot be told: an error, not another value.
        for s in ["floor(foo)", "w * round(w^n)", "trunc(w + ang)"] {
            let error = read(s, IN_INCHES).unwrap_err();
            assert!(error.contains("cannot be told"), "{s}: {error}");
        }
        assert!(read("floor(w, h)", IN_INCHES).is_err());
        assert_eq!(measured("floor(w)", &measures, &is_unit), Measure::LENGTH);
    }

    /// SolidCraft's hyperbolic functions take and give plain numbers,
    /// Mitcad's angles (mitcad#7185).
    #[test]
    fn hyperbolic_functions_take_and_give_plain_numbers() {
        for (s, want) in [
            ("sinh(1.5)", "sinh(1.5 rad)"),
            ("cosh(n / 2)", "cosh(n / 2 * (1 rad))"),
            ("tanh(n + 1)", "tanh((n + 1) * (1 rad))"),
            ("asinh(n)", "asinh(n) / (1 rad)"),
            ("w * acosh(n)", "w * (acosh(n) / (1 rad))"),
            ("2 / atanh(n)", "2 / (atanh(n) / (1 rad))"),
            ("asinh(n)^2", "(asinh(n) / (1 rad))^2"),
            ("-asinh(sinh(n))", "-(asinh(sinh(n * (1 rad))) / (1 rad))"),
        ] {
            assert_eq!(t(s), want, "{s}");
        }
        // The result is a plain number: a count, not an angle.
        assert_eq!(
            read("w * (asinh(n) - 1) + cosh(w / h) * 1 in", IN_INCHES)
                .unwrap()
                .text,
            "w * (asinh(n) / (1 rad) - 1) + cosh(w / h * (1 rad)) * (1 in)"
        );
        assert_eq!(
            read("asinh(n)", IN_INCHES).unwrap().text,
            "asinh(n) / (1 rad) * (1 in)"
        );
        assert!(translate("sinh(1, 2)", &|n| n.to_owned()).is_err());
    }

    /// SolidCraft's remainder is never negative (mitcad#7188): Mitcad's
    /// `mod` of the divisor's size, the same for the sign and the function.
    #[test]
    fn remainders_are_never_negative() {
        for (s, want) in [
            ("-1 % 3", "mod(-1; 3)"),
            ("mod(-1, 3)", "mod(-1; 3)"),
            ("5 % -3", "mod(5; abs(-3))"),
            ("mod(a, b)", "mod(a; abs(b))"),
            ("3 in % 1 in", "mod(3 in; 1 in)"),
            ("w % 1/2 in", "mod(w; 1 / 2 * (1 in))"),
            ("w % 2 1/2 in", "mod(w; (2 + 1 / 2) * (1 in))"),
            ("(w + h) % (w - h)", "mod(w + h; abs(w - h))"),
            // It binds as the product it stood for.
            ("2 * a % 3 * b", "mod(2 * a; 3) * b"),
            ("w / (a % 3)", "w / mod(a; 3)"),
            ("-a % 3", "mod(-a; 3)"),
            ("-(a % 3)^2", "-mod(a; 3)^2"),
            ("a % b % 3", "mod(mod(a; abs(b)); 3)"),
        ] {
            assert_eq!(t(s), want, "{s}");
        }
        // The numbers beside a length still get the file's unit.
        assert_eq!(
            read("mod(w - 1, 2) + 1", IN_INCHES).unwrap().text,
            "mod(w - 1 in; 2 in) + 1 in"
        );
        for bad in ["mod(1)", "mod(1, 2, 3)", "mod()", "3 %"] {
            assert!(translate(bad, &|n| n.to_owned()).is_err(), "{bad}");
        }
    }

    /// A comma separates arguments only directly in a function's
    /// parentheses; in grouping ones it is a decimal comma (mitcad#7188).
    #[test]
    fn a_decimal_comma_in_grouping_parentheses() {
        for (s, want) in [
            ("(2,5 + w) * 2", "(2.5 + w) * 2"),
            ("-(w-0,5)/2", "-(w - 0.5) / 2"),
            ("((2,5))", "2.5"),
            ("(2,5e1 mm)", "2.5e1 mm"),
            // A number that starts with its comma.
            ("(,5)", ".5"),
            ("(,5 + w) * ,2", "(.5 + w) * .2"),
            // The fraction of a mixed number.
            ("(2 1/8)", "2 + 1 / 8"),
            ("(2 1/8,5)", "2 * 1 / 8.5"),
            ("max(2 1/8,1)", "max(2 + 1 / 8; 1)"),
            // A group in a function and a function in a group.
            ("max((1,5), 1)", "max(1.5; 1)"),
            ("max((1,5),2)", "max(1.5; 2)"),
            ("(max(1,2))", "max(1; 2)"),
            ("(max(1,2) + 1,5)", "max(1; 2) + 1.5"),
            ("max(2 (1,5),3)", "max(2 * 1.5; 3)"),
        ] {
            assert_eq!(t(s), want, "{s}");
        }
        assert_eq!(references("(2,5 + w) * h"), ["w", "h"]);
        for bad in [
            "(2, 5)",
            "(1,5,3)",
            "(1.5,3)",
            "(w ,5)",
            "(1) ,5",
            "w % ,5",
            "max(,5; 2)",
            "(2,5",
        ] {
            assert!(translate(bad, &|n| n.to_owned()).is_err(), "{bad}");
        }
    }

    /// Full-width characters read as their ASCII ones, each of them; a
    /// letter does not (the same fault elsewhere, mitcad#7188).
    #[test]
    fn full_width_characters_read_as_ascii() {
        for ascii in "0123456789.,+-*/^%()".chars() {
            let wide = char::from_u32(u32::from(ascii) + 0xfee0).unwrap();
            assert_eq!(half_width(wide), ascii, "{ascii}");
        }
        for (s, want) in [
            ("\u{ff11}\u{ff12}\u{ff0e}\u{ff15} mm", "12.5 mm"),
            (
                "\u{ff08}\u{ff12}\u{ff0c}\u{ff15} + w\u{ff09}\u{ff0a}2",
                "(2.5 + w) * 2",
            ),
            ("max\u{ff08}1\u{ff0c}2\u{ff09}", "max(1; 2)"),
            ("2\u{3000}1\u{ff0f}8 in", "(2 + 1 / 8) * (1 in)"),
            ("w\u{ff11} \u{ff0d} 1", "w\u{ff11} - 1"),
        ] {
            assert_eq!(t(s), want, "{s}");
        }
        assert_eq!(literal("\u{ff0d}\u{ff13}", 1.0), Some(-3.0));
        assert_eq!(references("w\u{ff0b}h"), ["w", "h"]);
        // No unit: a name of its own.
        assert_eq!(references("5 \u{ff4d}\u{ff4d}"), ["\u{ff4d}\u{ff4d}"]);
    }

    /// Every spelling of a unit has its size, the micro prefix as the Greek
    /// letter too; the signum is told by the sign alone (the same fault
    /// elsewhere, mitcad#7188).
    #[test]
    fn a_greek_micrometre_and_a_signum() {
        assert_eq!(t("5 \u{3bc}m"), "5 um");
        assert!(references("5 \u{3bc}m").is_empty());
        assert_eq!(literal("5 \u{3bc}m", 1.0), literal("5 um", 1.0));
        assert_eq!(length_unit("\u{3bc}m"), Some(("um", 0.001)));
        assert_eq!(t("sign(a)"), "sign(a) - sign(-(a))");
        assert_eq!(t("2 * sign(a - b)"), "2 * (sign(a - b) - sign(-(a - b)))");
    }

    /// A mixed number's fraction is a proper one by its digits, which long
    /// numbers do not lose to a float (the same fault elsewhere,
    /// mitcad#7188).
    #[test]
    fn a_mixed_numbers_fraction_is_compared_by_its_digits() {
        assert_eq!(
            t("2 9007199254740992/9007199254740993"),
            "2 + 9007199254740992 / 9007199254740993"
        );
        assert_eq!(t("2 007/8"), "2 + 007 / 8");
        assert_eq!(t("2 0/8"), "2 + 0 / 8");
        for (s, want) in [
            ("2 3/2", "2 * 3 / 2"),
            ("2 2/02", "2 * 2 / 02"),
            ("2 1/0", "2 * 1 / 0"),
            ("2 0/0", "2 * 0 / 0"),
        ] {
            assert_eq!(t(s), want, "{s}");
        }
    }

    #[test]
    fn a_name_in_a_namespace_is_one_name() {
        assert_eq!(t("Plate.Width / 2"), "Plate.Width / 2");
        assert_eq!(
            references("Plate.Width + Plate.Hole.Spacing * n"),
            ["Plate.Width", "Plate.Hole.Spacing", "n"]
        );
        // A number still takes its point, and a point's coordinate is none.
        assert_eq!(t("2.5 w"), "2.5 * w");
        assert_eq!(
            translate("p1.x + 2", &|n| n.to_owned()).unwrap_err(),
            "a coordinate of a sketch's point"
        );
    }

    #[test]
    fn choices_are_mitcads() {
        assert_eq!(t("if(n, a, b)"), "if(n; a; b)");
        assert_eq!(t("lt(a, 2 mm)"), "if((a) < (2 mm); 1; 0)");
        assert_eq!(t("if(ge(w, h), w, h)"), "if(if((w) >= (h); 1; 0); w; h)");
        assert!(translate("if(n, a)", &|n| n.to_owned()).is_err());
    }

    /// SolidCraft's formula marker (mitcad#4365): one `=` at the start is
    /// dropped; the reading is the one without it.
    #[test]
    fn the_formula_marker_is_dropped() {
        let same = |s: &str| translate(s, &|n| n.to_owned());
        assert_eq!(same("=w / 2"), same("w / 2"));
        assert_eq!(t("=w / 2"), "w / 2");
        assert_eq!(t("  = width"), "width");
        assert_eq!(
            same("=tube_od - (.6 * 2) mm"),
            same("tube_od - (.6 * 2) mm")
        );
        assert!(same("=tube_od - (.6 * 2) mm").is_ok());
        assert_eq!(literal("=5 mm", 1.0), Some(5.0));
        assert_eq!(literal(" =-3", 1.0), Some(-3.0));
        assert_eq!(references("=2*width"), ["width"]);
        // Only once and only at the start.
        for bad in ["==w", "w = 3", "2 * =w", "=", "= "] {
            assert!(same(bad).is_err(), "{bad}: {:?}", same(bad));
        }
        assert_eq!(same("==w").unwrap_err(), "unexpected `=`");
        assert!(references("==w").is_empty());
        assert_eq!(literal("==5", 1.0), None);
    }

    /// A number written with its decimal comma first (mitcad#5088: a
    /// design's dimensions `,8` and `,2m`, which SolidCraft solved as 0.8
    /// and 200 mm) reads as with a point; a comma inside a function's
    /// parentheses still separates its arguments, and one after a value
    /// is still an error.
    #[test]
    fn a_number_may_start_with_its_decimal_comma() {
        let same = |s: &str| translate(s, &|n| n.to_owned());
        assert_eq!(same(",8"), same(".8"));
        assert_eq!(same(",2m"), same(".2m"));
        assert_eq!(same("w - ,5 mm"), same("w - .5 mm"));
        assert_eq!(literal(",8", 1.0), Some(0.8));
        assert_eq!(literal(",2m", 1.0), Some(200.0));
        assert_eq!(literal("-,25", 1.0), Some(-0.25));
        assert_eq!(t("max(1,2)"), "max(1; 2)");
        assert_eq!(t("max(1, 2)"), "max(1; 2)");
        for bad in ["2 ,5", "w ,5", ",", ", 8", "(1) ,5"] {
            assert!(same(bad).is_err(), "{bad}: {:?}", same(bad));
        }
    }
}
