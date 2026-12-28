// SPDX-License-Identifier: MIT
//! Named parameters and equations (mitcad#6526): the global variables of a
//! part, the dimensions its user named and those equations drive, as the
//! dump's user and model parameters.
//!
//! The configuration's model stream (`Contents/Config-<id>`) keeps the
//! equations after `moRelMgr_c`, each in a `moRelation_c` as one text
//! (`"rad"= "D1@Sketch1" / 2`, `"D2@Gear"="c"*"m"'clearance`): a name in
//! quotes, `=`, an expression of numbers, names in quotes, operators and
//! functions, and after a `'` a comment. A name with an `@` is a dimension of
//! the feature after it, any other a global variable *(the private corpus:
//! eleven parts with 1 to 54 equations)*.
//!
//! An equation counts in the document's length unit and in degrees: `sin`
//! takes degrees, `atn` gives them, a dimension is its number in that unit.
//! The unit is the u16 before the first class tag after the length units'
//! values in `moLengthUserUnits_c`: 0 millimetres, 3 inches *(101 parts of
//! the corpus of millimetres, one of inches; the document properties say the
//! same)*. MitCad's expressions carry units, so a dimension reads
//! `D1_Sketch1 / 1 in` in one and the result is multiplied by the unit
//! again; one of dimensions and numbers alone whose units agree anyway
//! (`Hex_size / 2`) needs none of that.
//!
//! An equation is taken where it gives the value the file keeps for the
//! dimension; any other leaves the dimension with that value.
//!
//! A dimension the user named (`Width` for `D1`) keeps no number in the
//! tree. Its feature's dimensions are read by their numbers: it takes the
//! first one free ([`numbered`]).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::archive::{self, Node};

/// A unit lengths are counted in: as expressions name it, in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LengthUnit {
    pub name: &'static str,
    pub metres: f64,
}

/// An equation as the file keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    pub name: String,
    pub expression: String,
    pub comment: String,
}

/// The nodes with the dimensions their users named (no feature id, no
/// default name) numbered like the others, each with the first number its
/// feature's dimensions leave free; and the names they had, by their places.
/// A hole's and a pattern's parameters keep their own names.
pub fn numbered(mut nodes: Vec<Node>) -> (Vec<Node>, BTreeMap<usize, String>) {
    let mut names = BTreeMap::new();
    let mut hole = false;
    let mut from = 0;
    while from < nodes.len() {
        // A feature and its dimensions, up to the next feature.
        let to = (from + 1..nodes.len())
            .find(|&k| nodes[k].id != u32::MAX)
            .unwrap_or(nodes.len());
        let feature = &nodes[from];
        // (A hole's parameters follow its own sketches.)
        let sketch = feature.class.as_deref() == Some("moProfileFeature_c");
        hole = super::design::is_hole(feature) || (hole && sketch);
        let own_names = hole
            || feature.id == u32::MAX
            || feature
                .class
                .as_deref()
                .is_some_and(|c| c.contains("Pattern"));
        if !own_names {
            let mut used: Vec<usize> = nodes[from + 1..to]
                .iter()
                .filter(|n| n.is_dimension_name())
                .filter_map(|n| n.name[1..].parse().ok())
                .collect();
            for (k, node) in nodes.iter_mut().enumerate().take(to).skip(from + 1) {
                if !archive::renamed_dimension(node) {
                    continue;
                }
                let free = (1..).find(|n| !used.contains(n)).unwrap_or(1);
                used.push(free);
                names.insert(k, std::mem::replace(&mut node.name, format!("D{free}")));
            }
        }
        from = to;
    }
    (nodes, names)
}

/// The equations of a configuration's model stream, in their order.
pub fn relations(d: &[u8]) -> Vec<Relation> {
    let mut out = Vec::new();
    let Some(mut at) = archive::find(d, b"moRelMgr_c", 0) else {
        return out;
    };
    while let Some(q) = archive::find(d, &[0xff, 0xfe, 0xff], at) {
        at = q + 3;
        let Some(&short) = d.get(q + 3) else {
            break;
        };
        // (A text of 255 characters or more keeps its count in a u16.)
        let (start, count) = if short == 0xff {
            match archive::u16_at(d, q + 4) {
                Some(n) => (q + 6, usize::from(n)),
                None => break,
            }
        } else {
            (q + 4, usize::from(short))
        };
        let Some(bytes) = d.get(start..start + 2 * count) else {
            continue;
        };
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let Ok(text) = String::from_utf16(&units) else {
            continue;
        };
        if let Some(r) = relation(&text) {
            at = start + 2 * count;
            out.push(r);
        }
    }
    out
}

/// `"name" = expression 'comment`; the equation's right side is kept again
/// alone, which is none.
fn relation(text: &str) -> Option<Relation> {
    let rest = text.trim_start().strip_prefix('"')?;
    let (name, rest) = rest.split_once('"')?;
    let rest = rest.trim_start().strip_prefix('=')?;
    let (expression, comment) = rest.split_once('\'').unwrap_or((rest, ""));
    (!name.is_empty() && !expression.trim().is_empty()).then(|| Relation {
        name: name.to_owned(),
        expression: expression.trim().to_owned(),
        comment: comment.trim().to_owned(),
    })
}

/// The document's length unit.
pub fn length_unit(d: &[u8]) -> Option<LengthUnit> {
    const NAME: &[u8] = b"moLengthUserUnits_c";
    let from = archive::find(d, NAME, 0)? + NAME.len();
    // The two f64 of its display lie before the unit.
    let tag = (from + 28..from + 100).find(|&q| {
        d.get(q..q + 4) == Some(&[0xff, 0xff, 1, 0][..])
            || (archive::u16_at(d, q).is_some_and(|t| t >= 0x8000)
                && archive::u32_at(d, q + 2) == Some(2))
    })?;
    match archive::u16_at(d, tag - 2)? {
        0 => Some(LengthUnit {
            name: "mm",
            metres: 0.001,
        }),
        3 => Some(LengthUnit {
            name: "in",
            metres: 0.0254,
        }),
        _ => None,
    }
}

/// An equation's expression.
#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Number(f64),
    Name(String),
    Minus(Box<Expr>),
    Two(char, Box<Expr>, Box<Expr>),
    Call(&'static str, Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Word(String),
    Sign(char),
}

fn tokens(text: &str) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c.is_whitespace() {
            rest = &rest[c.len_utf8()..];
        } else if c == '"' {
            let (name, after) = rest[1..].split_once('"')?;
            out.push(Token::Name(name.to_owned()));
            rest = after;
        } else if c.is_ascii_digit() || c == '.' {
            let mut end = rest
                .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                .unwrap_or(rest.len());
            // An exponent.
            let tail = &rest.as_bytes()[end..];
            if tail.first().is_some_and(|b| matches!(b, b'e' | b'E')) {
                let sign = usize::from(tail.get(1).is_some_and(|b| matches!(b, b'+' | b'-')));
                let digits = tail[1 + sign..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
                if digits > 0 {
                    end += 1 + sign + digits;
                }
            }
            out.push(Token::Number(rest[..end].parse().ok()?));
            rest = &rest[end..];
        } else if c.is_ascii_alphabetic() {
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(rest.len());
            out.push(Token::Word(rest[..end].to_ascii_lowercase()));
            rest = &rest[end..];
        } else if "+-*/^()".contains(c) {
            out.push(Token::Sign(c));
            rest = &rest[1..];
        } else {
            return None;
        }
    }
    Some(out)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn sign(&mut self, among: &str) -> Option<char> {
        match self.tokens.get(self.at) {
            Some(Token::Sign(c)) if among.contains(*c) => {
                self.at += 1;
                Some(*c)
            }
            _ => None,
        }
    }

    fn sum(&mut self) -> Option<Expr> {
        let mut a = self.product()?;
        while let Some(c) = self.sign("+-") {
            a = Expr::Two(c, Box::new(a), Box::new(self.product()?));
        }
        Some(a)
    }

    fn product(&mut self) -> Option<Expr> {
        let mut a = self.unary()?;
        while let Some(c) = self.sign("*/") {
            a = Expr::Two(c, Box::new(a), Box::new(self.unary()?));
        }
        Some(a)
    }

    fn unary(&mut self) -> Option<Expr> {
        match self.sign("+-") {
            Some('-') => Some(Expr::Minus(Box::new(self.unary()?))),
            Some(_) => self.unary(),
            None => self.power(),
        }
    }

    fn power(&mut self) -> Option<Expr> {
        let mut a = self.primary()?;
        while self.sign("^").is_some() {
            // (A sign after it is the exponent's.)
            let minus = self.sign("+-") == Some('-');
            let mut b = self.primary()?;
            if minus {
                b = Expr::Minus(Box::new(b));
            }
            a = Expr::Two('^', Box::new(a), Box::new(b));
        }
        Some(a)
    }

    fn primary(&mut self) -> Option<Expr> {
        if self.sign("(").is_some() {
            let inner = self.sum()?;
            self.sign(")")?;
            return Some(inner);
        }
        let token = self.tokens.get(self.at)?.clone();
        self.at += 1;
        match token {
            Token::Number(v) => Some(Expr::Number(v)),
            Token::Name(n) => Some(Expr::Name(n)),
            Token::Word(w) if w == "pi" => Some(Expr::Number(std::f64::consts::PI)),
            Token::Word(w) => {
                let function = match w.as_str() {
                    "sin" => "sin",
                    "cos" => "cos",
                    "tan" => "tan",
                    "atn" => "atan",
                    "arcsin" => "asin",
                    "arccos" => "acos",
                    "abs" => "abs",
                    "sgn" => "sign",
                    "exp" => "exp",
                    "log" => "ln",
                    "sqr" => "sqrt",
                    "int" => "floor",
                    _ => return None,
                };
                self.sign("(")?;
                let inner = self.sum()?;
                self.sign(")")?;
                Some(Expr::Call(function, Box::new(inner)))
            }
            Token::Sign(_) => None,
        }
    }
}

/// The most tokens an equation is read with: its parser recurses.
const MAX_TOKENS: usize = 500;

fn parse(text: &str) -> Option<Expr> {
    let mut p = Parser {
        tokens: tokens(text).filter(|t| t.len() <= MAX_TOKENS)?,
        at: 0,
    };
    let e = p.sum()?;
    (p.at == p.tokens.len()).then_some(e)
}

/// What a value counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Length,
    Angle,
}

/// A parameter equations name: its name in MitCad, what it counts and its
/// value as equations count it.
#[derive(Debug, Clone, PartialEq)]
struct Known {
    name: String,
    kind: Kind,
    value: f64,
}

type Table = BTreeMap<String, Known>;

/// A dimension's name without the part's (`D1@Sketch1@Part1.Part`).
fn plain(name: &str) -> String {
    name.splitn(3, '@').take(2).collect::<Vec<_>>().join("@")
}

/// A number as an expression's text.
fn number(v: f64) -> String {
    if (v - std::f64::consts::PI).abs() < 1e-15 {
        "PI".to_owned()
    } else {
        format!("{v}")
    }
}

impl Expr {
    fn names(&self, out: &mut Vec<String>) {
        match self {
            Expr::Number(_) => {}
            Expr::Name(n) => out.push(plain(n)),
            Expr::Minus(a) | Expr::Call(_, a) => a.names(out),
            Expr::Two(_, a, b) => {
                a.names(out);
                b.names(out);
            }
        }
    }

    /// Its value as equations count.
    fn value(&self, known: &Table) -> Option<f64> {
        let v = match self {
            Expr::Number(v) => *v,
            Expr::Name(n) => known.get(&plain(n))?.value,
            Expr::Minus(a) => -a.value(known)?,
            Expr::Two(op, a, b) => {
                let (a, b) = (a.value(known)?, b.value(known)?);
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => a / b,
                    _ => a.powf(b),
                }
            }
            Expr::Call(f, a) => {
                let a = a.value(known)?;
                match *f {
                    "sin" => a.to_radians().sin(),
                    "cos" => a.to_radians().cos(),
                    "tan" => a.to_radians().tan(),
                    "atan" => a.atan().to_degrees(),
                    "asin" => a.asin().to_degrees(),
                    "acos" => a.acos().to_degrees(),
                    "abs" => a.abs(),
                    "sign" if a == 0.0 => 0.0,
                    "sign" => a.signum(),
                    "exp" => a.exp(),
                    "ln" => a.ln(),
                    "sqrt" => a.sqrt(),
                    _ => a.floor(),
                }
            }
        };
        v.is_finite().then_some(v)
    }

    /// Its text where its dimensions' own units agree, and what it counts:
    /// dimensions and numbers with the four operations only.
    fn with_units(&self, known: &Table) -> Option<(String, Kind, u8)> {
        Some(match self {
            Expr::Number(v) => (number(*v), Kind::Number, 4),
            Expr::Name(n) => {
                let k = known.get(&plain(n)).filter(|_| n.contains('@'))?;
                (k.name.clone(), k.kind, 4)
            }
            Expr::Minus(a) => {
                let (t, k, level) = a.with_units(known)?;
                (format!("-{}", inside(t, level < 3)), k, 2)
            }
            Expr::Two(op, a, b) => {
                let (a, ka, la) = a.with_units(known)?;
                let (b, kb, lb) = b.with_units(known)?;
                let kind = match op {
                    '+' | '-' => (ka == kb).then_some(ka)?,
                    '*' if kb == Kind::Number => ka,
                    '*' if ka == Kind::Number => kb,
                    '/' if kb == Kind::Number => ka,
                    '/' if ka == kb => Kind::Number,
                    _ => return None,
                };
                (two(*op, (a, la), (b, lb)), kind, level(*op))
            }
            Expr::Call(..) => return None,
        })
    }

    /// Its text as a plain number, its dimensions divided by the units it
    /// counts in; and how tightly it binds (1 a sum to 4 a name).
    fn in_numbers(&self, known: &Table, unit: Option<LengthUnit>) -> Option<(String, u8)> {
        Some(match self {
            Expr::Number(v) => (number(*v), 4),
            Expr::Name(n) => {
                let k = known.get(&plain(n))?;
                match k.kind {
                    Kind::Number => (k.name.clone(), 4),
                    Kind::Length => (format!("{} / 1 {}", k.name, unit?.name), 2),
                    Kind::Angle => (format!("{} / 1 deg", k.name), 2),
                }
            }
            Expr::Minus(a) => {
                let (t, level) = a.in_numbers(known, unit)?;
                (format!("-{}", inside(t, level < 3)), 2)
            }
            Expr::Two(op, a, b) => (
                two(*op, a.in_numbers(known, unit)?, b.in_numbers(known, unit)?),
                level(*op),
            ),
            Expr::Call(f, a) => {
                let (t, level) = a.in_numbers(known, unit)?;
                match *f {
                    "sin" | "cos" | "tan" => (format!("{f}({} * 1 deg)", inside(t, level < 2)), 4),
                    "atan" | "asin" | "acos" => (format!("{f}({t}) / 1 deg"), 2),
                    _ => (format!("{f}({t})"), 4),
                }
            }
        })
    }
}

/// How tightly an operator binds.
fn level(op: char) -> u8 {
    match op {
        '+' | '-' => 1,
        '*' | '/' => 2,
        _ => 3,
    }
}

fn inside(text: String, parentheses: bool) -> String {
    if parentheses {
        format!("({text})")
    } else {
        text
    }
}

fn two(op: char, (a, la): (String, u8), (b, lb): (String, u8)) -> String {
    let own = level(op);
    // (A power's sides each in their own; on the right of a minus or a
    // slash what binds as tightly too.)
    let left = inside(a, la < own || (op == '^' && la < 4));
    let right = inside(
        b,
        lb < own || (lb == own && op != '+') || (op == '^' && lb < 4),
    );
    format!("{left} {op} {right}")
}

/// A name MitCad's expressions can take, not one of `taken`.
fn free_name(name: &str, feature: &str, taken: &[String]) -> String {
    let clean = |s: &str| -> String {
        let s: String = s
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        if s.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            s
        } else {
            format!("p{s}")
        }
    };
    let own = clean(name);
    // `D1` says nothing without its feature.
    let first = if archive::dimension_name(name) && !feature.is_empty() {
        format!("{own}_{}", clean(feature))
    } else {
        own.clone()
    };
    let second = format!("{own}_{}", clean(feature));
    if !taken.contains(&first) {
        return first;
    }
    if !feature.is_empty() && !taken.contains(&second) {
        return second;
    }
    (2..)
        .map(|k| format!("{first}_{k}"))
        .find(|n| !taken.contains(n))
        .unwrap_or(first)
}

/// Whether two values are the same but for rounding.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-9)
}

/// A dimension of the tree: its feature, its own name and its number
/// ([`numbered`]), its value (metres, radians or a count).
struct Dimension {
    feature: String,
    name: String,
    number: String,
    value: f64,
}

fn dimensions(stream: &[u8]) -> Vec<Dimension> {
    let (nodes, names) = numbered(archive::nodes(stream));
    let mut feature: Option<&str> = None;
    let mut out = Vec::new();
    for (k, node) in nodes.iter().enumerate() {
        if node.id != u32::MAX {
            feature = Some(&node.name);
        } else if node.is_dimension_name()
            && let (Some(f), Some(value)) = (feature, archive::dimension_value(stream, node))
        {
            out.push(Dimension {
                feature: f.to_owned(),
                name: names.get(&k).unwrap_or(&node.name).clone(),
                number: node.name.clone(),
                value,
            });
        }
    }
    out
}

/// The parameters of an item's detail that keep a dimension's value: a
/// sketch's by its name there, any other's by the value.
fn places<'a>(item: &'a mut Value, dim: &Dimension) -> Vec<&'a mut Value> {
    if item["objectType"] == "Sketch" {
        let name = format!("{}@{}", dim.number, dim.feature);
        return item["detail"]["dimensions"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .filter(|d| d["isDriving"] == true && d["parameter"]["name"] == name.as_str())
            .map(|d| &mut d["parameter"])
            .collect();
    }
    let mut out = Vec::new();
    let mut open = vec![&mut item["detail"]];
    while let Some(v) = open.pop() {
        if v["kind"] == "parameter" {
            let scale = if v["unit"] == "cm" { 100.0 } else { 1.0 };
            if v["value"]
                .as_f64()
                .is_some_and(|x| same(x, dim.value * scale))
            {
                out.push(v);
            }
            continue;
        }
        match v {
            Value::Array(a) => open.extend(a.iter_mut()),
            Value::Object(o) => open.extend(o.values_mut()),
            _ => {}
        }
    }
    out
}

/// Names the parameters of `dump`'s timeline that are the dimensions
/// equations name or the user named, and gives the dump the parameters'
/// table: the global variables as its user parameters, those dimensions as
/// its model parameters, with their equations. `stream` is the tree's,
/// `model` the configuration's model stream.
pub fn apply(dump: &mut Value, stream: &[u8], model: Option<&[u8]>) {
    let relations = model.map(relations).unwrap_or_default();
    let unit = model.and_then(length_unit);
    let parsed: Vec<(&Relation, Option<Expr>)> = relations
        .iter()
        .map(|r| (r, parse(&r.expression)))
        .collect();
    let mut named: Vec<String> = relations.iter().map(|r| plain(&r.name)).collect();
    for (_, e) in &parsed {
        if let Some(e) = e {
            e.names(&mut named);
        }
    }
    let mut known = Table::new();
    let mut taken: Vec<String> = Vec::new();
    let mut model_parameters: Vec<(String, Value)> = Vec::new();
    let Some(items) = dump["timeline"]["items"].as_array_mut() else {
        return;
    };
    for dim in dimensions(stream) {
        let full = format!("{}@{}", dim.name, dim.feature);
        if (!named.contains(&full) && dim.name == dim.number) || known.contains_key(&full) {
            continue;
        }
        let Some(at) = items
            .iter()
            .rposition(|i| i["name"] == dim.feature.as_str())
        else {
            continue;
        };
        let sketch = items[at]["objectType"] == "Sketch";
        let index = items[at]["index"].clone();
        let mut found = places(&mut items[at], &dim);
        // One parameter it is, or none can be told.
        let [place] = &mut found[..] else {
            continue;
        };
        let Some(value) = place["value"].as_f64() else {
            continue;
        };
        let (kind, own_unit, scale) = match place["unit"].as_str() {
            Some("cm") => {
                let u = unit.unwrap_or(LengthUnit {
                    name: "mm",
                    metres: 0.001,
                });
                (Kind::Length, u.name, 0.01 / u.metres)
            }
            Some("rad") => (Kind::Angle, "deg", 180.0 / std::f64::consts::PI),
            _ => (Kind::Number, "", 1.0),
        };
        let name = free_name(&dim.name, &dim.feature, &taken);
        taken.push(name.clone());
        place["name"] = json!(name);
        let counted = value * scale;
        // (Its digits in that unit, without a double's last ones.)
        let short: f64 = format!("{counted:.12}").parse().unwrap_or(counted);
        let shown = if same(short, counted) { short } else { counted };
        let owner = if sketch {
            json!({"kind": "sketch_dimension", "sketch_timeline_index": index})
        } else {
            json!({"kind": "feature", "timeline_index": index})
        };
        model_parameters.push((
            full.clone(),
            json!({"name": name, "value": value, "unit": own_unit,
                   "expression": format!("{} {own_unit}", number(shown)).trim_end(),
                   "createdBy": owner}),
        ));
        known.insert(
            full,
            Known {
                name,
                kind,
                value: counted,
            },
        );
    }
    // The global variables, each once what it is made of is known.
    let mut user: Vec<Value> = Vec::new();
    let mut open: Vec<&(&Relation, Option<Expr>)> = parsed
        .iter()
        .filter(|(r, _)| !r.name.contains('@'))
        .collect();
    loop {
        let before = open.len();
        open.retain(|(r, e)| {
            let Some(e) = e else {
                return false;
            };
            if known.contains_key(&r.name) {
                return false;
            }
            let (Some(value), Some((text, _))) = (e.value(&known), e.in_numbers(&known, unit))
            else {
                return true;
            };
            let name = free_name(&r.name, "", &taken);
            taken.push(name.clone());
            user.push(
                json!({"name": name, "expression": text, "value": value, "unit": "",
                             "comment": r.comment}),
            );
            known.insert(
                r.name.clone(),
                Known {
                    name,
                    kind: Kind::Number,
                    value,
                },
            );
            false
        });
        if open.len() == before {
            break;
        }
    }
    // The dimensions equations drive: the last one of each that gives its
    // value.
    for (full, parameter) in &mut model_parameters {
        let Some(own) = known.get(full.as_str()).cloned() else {
            continue;
        };
        let driven = parsed.iter().rev().find_map(|(r, e)| {
            let e = e.as_ref().filter(|_| plain(&r.name) == *full)?;
            let mut names = Vec::new();
            e.names(&mut names);
            if names.contains(full) || !same(e.value(&known)?, own.value) {
                return None;
            }
            if let Some((text, kind, _)) = e.with_units(&known)
                && kind == own.kind
                && !names.is_empty()
            {
                return Some((text, r.comment.clone()));
            }
            let (text, level) = e.in_numbers(&known, unit)?;
            let by = match own.kind {
                Kind::Number => return Some((text, r.comment.clone())),
                Kind::Length => unit?.name,
                Kind::Angle => "deg",
            };
            Some((
                format!("{} * 1 {by}", inside(text, level < 2)),
                r.comment.clone(),
            ))
        });
        if let Some((text, comment)) = driven {
            parameter["expression"] = json!(text);
            if !comment.is_empty() {
                parameter["comment"] = json!(comment);
            }
        }
    }
    if user.is_empty() && model_parameters.is_empty() {
        return;
    }
    let model_parameters: Vec<Value> = model_parameters.into_iter().map(|p| p.1).collect();
    dump["parameters"] = json!({"user": user, "model": model_parameters});
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(d: &mut Vec<u8>, s: &str) {
        let units: Vec<u16> = s.encode_utf16().collect();
        d.extend_from_slice(&[0xff, 0xfe, 0xff]);
        if units.len() < 0xff {
            d.push(units.len() as u8);
        } else {
            d.push(0xff);
            d.extend_from_slice(&(units.len() as u16).to_le_bytes());
        }
        for u in units {
            d.extend_from_slice(&u.to_le_bytes());
        }
    }

    /// A model stream in `unit` (0 mm, 3 in) with the equations `list`.
    fn model(unit: u16, list: &[&str]) -> Vec<u8> {
        let mut d = vec![0; 20];
        d.extend_from_slice(b"moLengthUserUnits_c");
        d.extend_from_slice(&[2, 0, 0, 0, 1, 0, 0, 0]);
        d.extend_from_slice(&0.0254f64.to_le_bytes());
        d.extend_from_slice(&[4, 0, 0, 0, 1, 0, 0, 0]);
        d.extend_from_slice(&std::f64::consts::FRAC_PI_4.to_le_bytes());
        d.extend_from_slice(&[0; 28]);
        d.extend_from_slice(&unit.to_le_bytes());
        d.extend_from_slice(&[0x0a, 0x80, 2, 0, 0, 0]);
        d.extend_from_slice(&[0; 40]);
        d.extend_from_slice(b"\xff\xff\x01\x00\x0a\x00moRelMgr_c");
        d.extend_from_slice(&(list.len() as u16).to_le_bytes());
        for e in list {
            d.extend_from_slice(b"\xff\xff\x01\x00\x0c\x00moRelation_c");
            text(&mut d, e);
            d.extend_from_slice(&[0; 8]);
            // The right side again.
            text(&mut d, e.split_once('=').unwrap().1);
        }
        d
    }

    fn table(entries: &[(&str, Kind, f64)]) -> Table {
        entries
            .iter()
            .map(|&(n, kind, value)| {
                let (own, feature) = n.split_once('@').unwrap_or((n, ""));
                let name = free_name(own, feature, &[]);
                (n.to_owned(), Known { name, kind, value })
            })
            .collect()
    }

    #[test]
    fn equations_with_their_comments_and_the_unit() {
        let long = format!("\"L\" = \"a\"{}", " + 1".repeat(80));
        let d = model(
            3,
            &["\"ng\"= 60'gear teeth", "\"D1@Sketch1\"=\"ng\" / 2", &long],
        );
        let list = relations(&d);
        assert_eq!(list.len(), 3, "{list:?}");
        assert_eq!(list[0].name, "ng");
        assert_eq!(list[0].expression, "60");
        assert_eq!(list[0].comment, "gear teeth");
        assert_eq!(list[1].expression, "\"ng\" / 2");
        assert_eq!(length_unit(&d).map(|u| u.name), Some("in"));
        assert_eq!(length_unit(&model(0, &[])).map(|u| u.name), Some("mm"));
        assert_eq!(length_unit(&model(7, &[])), None);
    }

    /// A text too long to be an equation is not read (the parser recurses).
    #[test]
    fn a_text_of_very_many_parentheses_is_not_read() {
        let deep = |n: usize| format!("{}1{}", "(".repeat(n), ")".repeat(n));
        assert_eq!(parse(&deep(20)), Some(Expr::Number(1.0)));
        assert_eq!(parse(&deep(30_000)), None);
        assert_eq!(parse(&format!("1{}", " + 1".repeat(20_000))), None);
    }

    /// Equations count in the document's unit and in degrees.
    #[test]
    fn an_equation_in_mitcad_s_expressions() {
        let known = table(&[
            ("e", Kind::Number, 75.0),
            ("ng", Kind::Number, 60.0),
            ("Hex@S3", Kind::Length, 10.0),
            ("D2@S3", Kind::Length, 4.0),
            ("D1@Cut", Kind::Angle, 30.0),
        ]);
        let inch = LengthUnit {
            name: "in",
            metres: 0.0254,
        };
        let read = |t: &str| {
            let e = parse(t).unwrap_or_else(|| panic!("{t}"));
            (
                e.value(&known).unwrap(),
                e.in_numbers(&known, Some(inch)).unwrap().0,
                e.with_units(&known).map(|u| u.0),
            )
        };
        let (v, t, u) = read("atn ( sin ( \"e\" ) / ( ( \"ng\" / 40 ) + cos ( \"e\" ) ) )");
        let s = 75f64.to_radians();
        assert!((v - (s.sin() / (1.5 + s.cos())).atan().to_degrees()).abs() < 1e-12);
        assert_eq!(
            t,
            "atan(sin(e * 1 deg) / (ng / 40 + cos(e * 1 deg))) / 1 deg"
        );
        assert_eq!(u, None);
        let (v, t, u) = read("\"Hex@S3\" / 2 - \"D2@S3\"");
        assert!((v - 1.0).abs() < 1e-12);
        assert_eq!(t, "Hex / 1 in / 2 - D2_S3 / 1 in");
        assert_eq!(u.as_deref(), Some("Hex / 2 - D2_S3"));
        let (v, t, _) = read("2 * (\"D1@Cut\" - \"e\") / -(1 + .5) ^ 2 ++.25");
        assert!((v - (2.0 * -45.0 / -2.25 + 0.25)).abs() < 1e-12, "{v}");
        assert_eq!(t, "2 * (D1_Cut / 1 deg - e) / (-(1 + 0.5) ^ 2) + 0.25");
        assert_eq!(read("360 * pi").1, "360 * PI");
        assert!(parse("iif(1 > 2, 3, 4)").is_none());
        assert!(parse("\"a\" +").is_none());
    }

    fn sketch_item(name: &str, dims: &[(&str, f64)]) -> Value {
        json!({"index": 0, "name": name, "objectType": "Sketch", "detail": {"dimensions":
            dims.iter().map(|(n, v)| json!({"isDriving": true, "value": v,
                "parameter": {"kind": "parameter", "name": format!("{n}@{name}"),
                              "value": v, "unit": "cm"}})).collect::<Vec<_>>()}})
    }

    /// A node of the tree: its class, its name, a dimension's value.
    fn node(name: &str, id: u32, value: f64, d: &mut Vec<u8>) {
        let class: &[u8] = if id == u32::MAX {
            b"moLengthParameter_c"
        } else {
            b"moProfileFeature_c"
        };
        d.extend_from_slice(&[0xff, 0xff, 1, 0]);
        d.extend_from_slice(&(class.len() as u16).to_le_bytes());
        d.extend_from_slice(class);
        d.extend_from_slice(&[0x04, 0x80]);
        text(d, name);
        d.extend_from_slice(&[0; 4]);
        d.extend_from_slice(&0x4000_0000u32.to_le_bytes());
        d.extend_from_slice(&id.to_le_bytes());
        d.extend_from_slice(&[0; 6]);
        d.extend_from_slice(&value.to_le_bytes());
        d.extend_from_slice(&[0; 12]);
    }

    /// A sketch 20 mm wide by its global variable, its height half of that
    /// by an equation, and an extrusion as deep as the sketch is wide.
    #[test]
    fn parameters_of_a_part() {
        let mut stream = vec![0; 8];
        node("Sketch1", 7, 0.0, &mut stream);
        node("Width", u32::MAX, 0.02, &mut stream);
        node("D2", u32::MAX, 0.01, &mut stream);
        let nodes = archive::nodes(&stream);
        assert_eq!(nodes.len(), 3, "{nodes:?}");
        let (nodes, names) = numbered(nodes);
        assert_eq!(nodes[1].name, "D1");
        assert_eq!(names.get(&1).map(String::as_str), Some("Width"));
        let mut dump = json!({"timeline": {"items": [
            sketch_item("Sketch1", &[("D1", 2.0), ("D2", 1.0)])]}});
        let d = model(
            0,
            &[
                "\"w\" = 20 'the plate",
                "\"Width@Sketch1\" = \"w\"",
                "\"D2@Sketch1\" = \"Width@Sketch1\" / 2",
            ],
        );
        apply(&mut dump, &stream, Some(&d));
        let p = &dump["parameters"];
        assert_eq!(p["user"][0]["name"], "w", "{p:#}");
        assert_eq!(p["user"][0]["expression"], "20");
        assert_eq!(p["user"][0]["comment"], "the plate");
        assert_eq!(p["model"][0]["name"], "Width");
        assert_eq!(p["model"][0]["expression"], "w * 1 mm");
        assert_eq!(p["model"][1]["name"], "D2_Sketch1");
        assert_eq!(p["model"][1]["expression"], "Width / 2");
        assert_eq!(p["model"][1]["createdBy"]["sketch_timeline_index"], 0);
        let dims = &dump["timeline"]["items"][0]["detail"]["dimensions"];
        assert_eq!(dims[0]["parameter"]["name"], "Width");
        assert_eq!(dims[1]["parameter"]["name"], "D2_Sketch1");
        // An equation that does not give the value the file keeps: the
        // value.
        let mut dump = json!({"timeline": {"items": [
            sketch_item("Sketch1", &[("D1", 2.0), ("D2", 1.0)])]}});
        apply(
            &mut dump,
            &stream,
            Some(&model(0, &["\"D2@Sketch1\" = \"Width@Sketch1\" / 3"])),
        );
        assert_eq!(dump["parameters"]["model"][1]["expression"], "10 mm");
        assert_eq!(dump["parameters"]["user"], json!([]));
        // A feature's depth is told by its value where only one parameter
        // has it: with two of that value none is named.
        let mut stream = vec![0; 8];
        node("Boss", 8, 0.0, &mut stream);
        node("Thk", u32::MAX, 0.005, &mut stream);
        let extrusion = |second: f64| {
            let length = |v: f64| json!({"kind": "parameter", "value": v, "unit": "cm"});
            json!({"timeline": {"items": [{"index": 0, "name": "Boss",
                "objectType": "ExtrudeFeature", "detail": {
                    "extentOne": {"distance": length(0.5)},
                    "extentTwo": {"distance": length(second)}}}]}})
        };
        let mut dump = extrusion(0.7);
        apply(&mut dump, &stream, None);
        assert_eq!(dump["parameters"]["model"][0]["name"], "Thk");
        let mut dump = extrusion(0.5);
        apply(&mut dump, &stream, None);
        assert!(dump["parameters"].is_null(), "{dump:#}");
    }
}
