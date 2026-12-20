// SPDX-License-Identifier: MIT
//! A PDF file's functions (mitcad#5319), which its shadings' colors and
//! its separation colors' tints are given by: sampled (type 0, linear
//! between the samples), exponential (2), stitching (3) and PostScript
//! calculator ones (4), as the format's specification defines them.

use super::pdf_file::{Lexer, Obj, PdfFile, Tok};

/// How deep functions within functions are followed.
const MAX_DEPTH: usize = 8;

/// The most samples a sampled function keeps.
const MAX_SAMPLES: usize = 1 << 22;

/// The most operators a calculator function runs per call.
const MAX_STEPS: usize = 100_000;

#[derive(Clone, Debug)]
pub(crate) enum Function {
    Sampled {
        domain: Vec<f64>,
        range: Vec<f64>,
        size: Vec<usize>,
        encode: Vec<f64>,
        decode: Vec<f64>,
        /// The samples, each 0 to 1, outputs fastest.
        samples: Vec<f64>,
    },
    Exponential {
        domain: Vec<f64>,
        range: Vec<f64>,
        c0: Vec<f64>,
        c1: Vec<f64>,
        n: f64,
    },
    Stitching {
        domain: Vec<f64>,
        range: Vec<f64>,
        functions: Vec<Function>,
        bounds: Vec<f64>,
        encode: Vec<f64>,
    },
    Calculator {
        domain: Vec<f64>,
        range: Vec<f64>,
        program: Vec<Ps>,
    },
    /// An array of functions of one output each.
    Each(Vec<Function>),
}

/// A calculator function's operator or operand.
#[derive(Clone, Debug)]
pub(crate) enum Ps {
    Num(f64),
    Op(String),
    /// `{…} if` or `{…} {…} ifelse`.
    If(Vec<Ps>, Option<Vec<Ps>>),
}

fn numbers(file: &PdfFile, o: Option<&Obj>) -> Vec<f64> {
    match o.map(|o| file.resolve(o)) {
        Some(Obj::Array(items)) => items.iter().filter_map(|i| file.resolve(i).num()).collect(),
        Some(Obj::Num(v)) => vec![v],
        _ => Vec::new(),
    }
}

fn clip_to(v: f64, range: &[f64], i: usize) -> f64 {
    match (range.get(2 * i), range.get(2 * i + 1)) {
        (Some(lo), Some(hi)) if lo <= hi => v.clamp(*lo, *hi),
        _ => v,
    }
}

fn interpolate(x: f64, x0: f64, x1: f64, y0: f64, y1: f64) -> f64 {
    if (x1 - x0).abs() <= 1e-300 {
        return y0;
    }
    y0 + (x - x0) * (y1 - y0) / (x1 - x0)
}

impl Function {
    /// A function of a file: a dictionary or stream with its
    /// `/FunctionType`, or an array of such; None for what is not one.
    pub(crate) fn parse(file: &PdfFile, o: &Obj) -> Option<Function> {
        Function::parse_at(file, o, 0)
    }

    fn parse_at(file: &PdfFile, o: &Obj, depth: usize) -> Option<Function> {
        if depth > MAX_DEPTH {
            return None;
        }
        let resolved = file.resolve(o);
        if let Obj::Array(items) = &resolved {
            let all: Option<Vec<Function>> = items
                .iter()
                .map(|i| Function::parse_at(file, i, depth + 1))
                .collect();
            return all.map(Function::Each);
        }
        let dict = resolved.dict()?.clone();
        let kind = file.entry(&dict, "FunctionType").num()? as i64;
        let domain = numbers(file, dict.get("Domain"));
        let range = numbers(file, dict.get("Range"));
        match kind {
            0 => {
                let Obj::Stream(d, raw) = &resolved else {
                    return None;
                };
                let size: Vec<usize> = numbers(file, d.get("Size"))
                    .iter()
                    .map(|v| v.max(1.0) as usize)
                    .collect();
                let m = domain.len() / 2;
                let n = range.len() / 2;
                if m == 0 || n == 0 || size.len() != m {
                    return None;
                }
                let count = size.iter().try_fold(n, |acc, s| acc.checked_mul(*s))?;
                if count > MAX_SAMPLES {
                    return None;
                }
                let bits = file.entry(d, "BitsPerSample").num().unwrap_or(8.0) as u32;
                if !matches!(bits, 1 | 2 | 4 | 8 | 12 | 16 | 24 | 32) {
                    return None;
                }
                let mut encode = numbers(file, d.get("Encode"));
                if encode.len() != 2 * m {
                    encode = size.iter().flat_map(|s| [0.0, (*s as f64) - 1.0]).collect();
                }
                let mut decode = numbers(file, d.get("Decode"));
                if decode.len() != 2 * n {
                    decode = range.clone();
                }
                let data = file.decode(d, raw).ok()?;
                let mut reader = Bits::new(&data);
                let top = ((1u64 << bits) - 1) as f64;
                let samples: Vec<f64> = (0..count)
                    .map(|_| reader.read(bits).map_or(0.0, |v| v as f64 / top))
                    .collect();
                Some(Function::Sampled {
                    domain,
                    range,
                    size,
                    encode,
                    decode,
                    samples,
                })
            }
            2 => {
                let c0 = {
                    let v = numbers(file, dict.get("C0"));
                    if v.is_empty() { vec![0.0] } else { v }
                };
                let c1 = {
                    let v = numbers(file, dict.get("C1"));
                    if v.is_empty() { vec![1.0] } else { v }
                };
                let n = file.entry(&dict, "N").num().unwrap_or(1.0);
                Some(Function::Exponential {
                    domain,
                    range,
                    c0,
                    c1,
                    n,
                })
            }
            3 => {
                let functions: Option<Vec<Function>> = match file.entry(&dict, "Functions") {
                    Obj::Array(items) => items
                        .iter()
                        .map(|i| Function::parse_at(file, i, depth + 1))
                        .collect(),
                    _ => None,
                };
                let functions = functions?;
                let bounds = numbers(file, dict.get("Bounds"));
                let encode = numbers(file, dict.get("Encode"));
                if functions.is_empty() || bounds.len() + 1 != functions.len() {
                    return None;
                }
                Some(Function::Stitching {
                    domain,
                    range,
                    functions,
                    bounds,
                    encode,
                })
            }
            4 => {
                let Obj::Stream(d, raw) = &resolved else {
                    return None;
                };
                let text = file.decode(d, raw).ok()?;
                let mut lex = Lexer::new(&text, 0);
                // The program's outer braces.
                loop {
                    match lex.token()? {
                        Tok::Word(w) if w == b"{" => break,
                        _ => continue,
                    }
                }
                let program = calculator(&mut lex, 0)?;
                Some(Function::Calculator {
                    domain,
                    range,
                    program,
                })
            }
            _ => None,
        }
    }

    /// Its values at `input`.
    pub(crate) fn eval(&self, input: &[f64]) -> Vec<f64> {
        match self {
            Function::Each(list) => list
                .iter()
                .map(|f| f.eval(input).first().copied().unwrap_or(0.0))
                .collect(),
            Function::Exponential {
                domain,
                range,
                c0,
                c1,
                n,
            } => {
                let x = clip_to(input.first().copied().unwrap_or(0.0), domain, 0);
                let xn = x.powf(*n);
                let xn = if xn.is_finite() { xn } else { 0.0 };
                (0..c0.len().max(c1.len()))
                    .map(|j| {
                        let a = c0.get(j).copied().unwrap_or(0.0);
                        let b = c1.get(j).copied().unwrap_or(1.0);
                        clip_to(a + xn * (b - a), range, j)
                    })
                    .collect()
            }
            Function::Stitching {
                domain,
                range,
                functions,
                bounds,
                encode,
            } => {
                let x = clip_to(input.first().copied().unwrap_or(0.0), domain, 0);
                let lo = domain.first().copied().unwrap_or(0.0);
                let hi = domain.get(1).copied().unwrap_or(1.0);
                let k = bounds.iter().take_while(|b| x >= **b).count();
                let k = k.min(functions.len() - 1);
                let a = if k == 0 { lo } else { bounds[k - 1] };
                let b = if k == bounds.len() { hi } else { bounds[k] };
                let e0 = encode.get(2 * k).copied().unwrap_or(0.0);
                let e1 = encode.get(2 * k + 1).copied().unwrap_or(1.0);
                let t = interpolate(x, a, b, e0, e1);
                functions[k]
                    .eval(&[t])
                    .into_iter()
                    .enumerate()
                    .map(|(j, v)| clip_to(v, range, j))
                    .collect()
            }
            Function::Sampled {
                domain,
                range,
                size,
                encode,
                decode,
                samples,
            } => {
                let m = size.len();
                let n = range.len() / 2;
                // Each input's place among the samples: the lower index
                // and the share of the next.
                let mut place = Vec::with_capacity(m);
                for i in 0..m {
                    let x = clip_to(input.get(i).copied().unwrap_or(0.0), domain, i);
                    let e = interpolate(
                        x,
                        domain[2 * i],
                        domain[2 * i + 1],
                        encode[2 * i],
                        encode[2 * i + 1],
                    )
                    .clamp(0.0, (size[i] - 1) as f64);
                    let lo = (e.floor() as usize).min(size[i] - 1);
                    let hi = (lo + 1).min(size[i] - 1);
                    place.push((lo, hi, e - lo as f64));
                }
                let mut out = vec![0.0; n];
                // Linear between the 2^m corners round the input.
                for corner in 0..(1usize << m.min(12)) {
                    let mut weight = 1.0;
                    let mut index = 0usize;
                    let mut stride = 1usize;
                    for (i, (lo, hi, f)) in place.iter().enumerate() {
                        let up = (corner >> i) & 1 == 1;
                        weight *= if up { *f } else { 1.0 - *f };
                        index += (if up { *hi } else { *lo }) * stride;
                        stride *= size[i];
                    }
                    if weight == 0.0 {
                        continue;
                    }
                    for (j, o) in out.iter_mut().enumerate() {
                        *o += weight * samples.get(index * n + j).copied().unwrap_or(0.0);
                    }
                }
                out.iter()
                    .enumerate()
                    .map(|(j, v)| {
                        let d = decode[2 * j] + v * (decode[2 * j + 1] - decode[2 * j]);
                        clip_to(d, range, j)
                    })
                    .collect()
            }
            Function::Calculator {
                domain,
                range,
                program,
            } => {
                let mut stack: Vec<Val> = input
                    .iter()
                    .enumerate()
                    .map(|(i, v)| Val::N(clip_to(*v, domain, i)))
                    .collect();
                let mut steps = 0;
                run(program, &mut stack, &mut steps);
                let n = range.len() / 2;
                let start = stack.len().saturating_sub(n);
                stack[start..]
                    .iter()
                    .enumerate()
                    .map(|(j, v)| clip_to(v.num(), range, j))
                    .collect()
            }
        }
    }
}

/// Reads bits big-endian first.
pub(crate) struct Bits<'a> {
    data: &'a [u8],
    bit: usize,
}

impl<'a> Bits<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Bits { data, bit: 0 }
    }

    /// The next `n` bits (up to 32); None past the end.
    pub(crate) fn read(&mut self, n: u32) -> Option<u32> {
        let mut v: u64 = 0;
        for _ in 0..n {
            let byte = *self.data.get(self.bit / 8)?;
            let b = (byte >> (7 - self.bit % 8)) & 1;
            v = (v << 1) | u64::from(b);
            self.bit += 1;
        }
        Some(v as u32)
    }

    /// On to the next whole byte.
    pub(crate) fn align(&mut self) {
        self.bit = self.bit.div_ceil(8) * 8;
    }

    pub(crate) fn at_end(&self) -> bool {
        self.bit / 8 >= self.data.len()
    }
}

/// A calculator program up to its closing brace.
fn calculator(lex: &mut Lexer<'_>, depth: usize) -> Option<Vec<Ps>> {
    if depth > 32 {
        return None;
    }
    let mut out = Vec::new();
    let mut blocks: Vec<Vec<Ps>> = Vec::new();
    loop {
        match lex.token()? {
            Tok::Num(v, _) => out.push(Ps::Num(v)),
            Tok::Word(w) if w == b"{" => blocks.push(calculator(lex, depth + 1)?),
            Tok::Word(w) if w == b"}" => return Some(out),
            Tok::Word(w) => {
                let op = String::from_utf8_lossy(&w).into_owned();
                match op.as_str() {
                    "if" => {
                        let then = blocks.pop()?;
                        out.push(Ps::If(then, None));
                    }
                    "ifelse" => {
                        let otherwise = blocks.pop()?;
                        let then = blocks.pop()?;
                        out.push(Ps::If(then, Some(otherwise)));
                    }
                    _ => out.push(Ps::Op(op)),
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Val {
    N(f64),
    B(bool),
}

impl Val {
    fn num(self) -> f64 {
        match self {
            Val::N(v) => v,
            Val::B(b) => f64::from(u8::from(b)),
        }
    }

    fn truth(self) -> bool {
        match self {
            Val::B(b) => b,
            Val::N(v) => v != 0.0,
        }
    }
}

fn run(program: &[Ps], stack: &mut Vec<Val>, steps: &mut usize) {
    for item in program {
        *steps += 1;
        if *steps > MAX_STEPS || stack.len() > 1000 {
            return;
        }
        match item {
            Ps::Num(v) => stack.push(Val::N(*v)),
            Ps::If(then, otherwise) => {
                let c = stack.pop().is_some_and(Val::truth);
                if c {
                    run(then, stack, steps);
                } else if let Some(o) = otherwise {
                    run(o, stack, steps);
                }
            }
            Ps::Op(op) => operator(op, stack),
        }
    }
}

fn operator(op: &str, stack: &mut Vec<Val>) {
    let pop = |s: &mut Vec<Val>| s.pop().unwrap_or(Val::N(0.0));
    let one = |s: &mut Vec<Val>, f: &dyn Fn(f64) -> f64| {
        let a = pop(s).num();
        s.push(Val::N(f(a)));
    };
    let two = |s: &mut Vec<Val>, f: &dyn Fn(f64, f64) -> f64| {
        let b = pop(s).num();
        let a = pop(s).num();
        s.push(Val::N(f(a, b)));
    };
    let test = |s: &mut Vec<Val>, f: &dyn Fn(f64, f64) -> bool| {
        let b = pop(s).num();
        let a = pop(s).num();
        s.push(Val::B(f(a, b)));
    };
    match op {
        "abs" => one(stack, &f64::abs),
        "neg" => one(stack, &|a| -a),
        "ceiling" => one(stack, &f64::ceil),
        "floor" => one(stack, &f64::floor),
        "round" => one(stack, &|a| (a + 0.5).floor()),
        "truncate" | "cvi" => one(stack, &f64::trunc),
        "cvr" => {}
        "sqrt" => one(stack, &|a| a.max(0.0).sqrt()),
        "sin" => one(stack, &|a| a.to_radians().sin()),
        "cos" => one(stack, &|a| a.to_radians().cos()),
        "ln" => one(stack, &|a| if a > 0.0 { a.ln() } else { 0.0 }),
        "log" => one(stack, &|a| if a > 0.0 { a.log10() } else { 0.0 }),
        "add" => two(stack, &|a, b| a + b),
        "sub" => two(stack, &|a, b| a - b),
        "mul" => two(stack, &|a, b| a * b),
        "div" => two(stack, &|a, b| if b != 0.0 { a / b } else { 0.0 }),
        "idiv" => two(stack, &|a, b| {
            if b.trunc() != 0.0 {
                (a.trunc() / b.trunc()).trunc()
            } else {
                0.0
            }
        }),
        "mod" => two(stack, &|a, b| {
            if b.trunc() != 0.0 {
                a.trunc() % b.trunc()
            } else {
                0.0
            }
        }),
        "exp" => two(stack, &|a, b| {
            let v = a.powf(b);
            if v.is_finite() { v } else { 0.0 }
        }),
        "atan" => two(stack, &|a, b| {
            let d = a.atan2(b).to_degrees();
            if d < 0.0 { d + 360.0 } else { d }
        }),
        "eq" => test(stack, &|a, b| a == b),
        "ne" => test(stack, &|a, b| a != b),
        "gt" => test(stack, &|a, b| a > b),
        "ge" => test(stack, &|a, b| a >= b),
        "lt" => test(stack, &|a, b| a < b),
        "le" => test(stack, &|a, b| a <= b),
        "and" | "or" | "xor" => {
            let b = pop(stack);
            let a = pop(stack);
            let v = match (a, b) {
                (Val::B(x), Val::B(y)) => Val::B(match op {
                    "and" => x && y,
                    "or" => x || y,
                    _ => x ^ y,
                }),
                (x, y) => {
                    let (x, y) = (x.num() as i64, y.num() as i64);
                    Val::N(match op {
                        "and" => x & y,
                        "or" => x | y,
                        _ => x ^ y,
                    } as f64)
                }
            };
            stack.push(v);
        }
        "not" => {
            let a = pop(stack);
            stack.push(match a {
                Val::B(b) => Val::B(!b),
                Val::N(v) => Val::N(!(v as i64) as f64),
            });
        }
        "bitshift" => two(stack, &|a, b| {
            let (a, b) = (a as i64, b as i64);
            if b >= 0 {
                (a << b.min(62)) as f64
            } else {
                (a >> (-b).min(62)) as f64
            }
        }),
        "true" => stack.push(Val::B(true)),
        "false" => stack.push(Val::B(false)),
        "pop" => {
            stack.pop();
        }
        "dup" => {
            let a = stack.last().copied().unwrap_or(Val::N(0.0));
            stack.push(a);
        }
        "exch" => {
            let n = stack.len();
            if n >= 2 {
                stack.swap(n - 1, n - 2);
            }
        }
        "copy" => {
            let n = pop(stack).num().max(0.0) as usize;
            let len = stack.len();
            if n <= len {
                let top: Vec<Val> = stack[len - n..].to_vec();
                stack.extend(top);
            }
        }
        "index" => {
            let n = pop(stack).num().max(0.0) as usize;
            let len = stack.len();
            if n < len {
                stack.push(stack[len - 1 - n]);
            }
        }
        "roll" => {
            let j = pop(stack).num() as i64;
            let n = pop(stack).num().max(0.0) as usize;
            let len = stack.len();
            if n > 0 && n <= len {
                let part = &mut stack[len - n..];
                let shift = j.rem_euclid(n as i64) as usize;
                part.rotate_right(shift);
            }
        }
        _ => {}
    }
}
