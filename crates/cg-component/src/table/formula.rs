//! Excel-like formulas (PHP `Table\Formula\Expression`): parsed once into an AST, evaluated with
//! a whitelist of functions. No eval, no arbitrary calls.
//!
//! ```text
//! =price * qty
//! =IF(qty >= 10, price * qty * 0.9, price * qty)
//! =ROUND([customer.discount] * total, 2)
//! =SUM(subtotal) / COUNT(subtotal)      ← summary context: references resolve to whole columns
//! ="#" & number & " (" & UPPER(status) & ")"
//! ```

use std::fmt;

use serde_json::Value;

use crate::php;

pub const FUNCTIONS: &[&str] = &[
    "IF", "IFS", "AND", "OR", "NOT", "IFNULL", "COALESCE", "ISBLANK", "ROUND", "FLOOR", "CEILING", "ABS", "MOD",
    "POWER", "SQRT", "SUM", "AVG", "AVERAGE", "COUNT", "COUNTA", "MIN", "MAX", "CONCAT", "UPPER", "LOWER", "LEN",
    "TRIM", "LEFT", "RIGHT",
];

/// A formula error: `code` is the Excel error value shown in the cell (`#DIV/0!`, `#VALUE!`,
/// `#NAME?`, `#CYCLE!`, `#SYNTAX!`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormulaError {
    pub code: &'static str,
    pub message: String,
}

impl FormulaError {
    fn syntax(message: impl Into<String>) -> Self {
        Self {
            code: "#SYNTAX!",
            message: message.into(),
        }
    }

    fn value(message: impl Into<String>) -> Self {
        Self {
            code: "#VALUE!",
            message: message.into(),
        }
    }

    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for FormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.code, self.message)
    }
}

impl std::error::Error for FormulaError {}

/// A formula value: PHP's `null`, `bool`, `int`, `float`, `string`, or (in summaries) a list.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<Self>),
}

impl Val {
    #[must_use]
    pub fn from_json(value: &Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(b) => Self::Bool(*b),
            Value::Number(n) => n
                .as_i64()
                .map_or_else(|| Self::Float(n.as_f64().unwrap_or(0.0)), Self::Int),
            Value::String(s) => Self::Str(s.clone()),
            Value::Array(items) => Self::List(items.iter().map(Self::from_json).collect()),
            Value::Object(map) => Self::List(map.values().map(Self::from_json).collect()),
        }
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Bool(b) => Value::Bool(*b),
            Self::Int(i) => Value::from(*i),
            Self::Float(f) => serde_json::Number::from_f64(*f).map_or(Value::Null, Value::Number),
            Self::Str(s) => Value::String(s.clone()),
            Self::List(items) => Value::Array(items.iter().map(Self::to_json).collect()),
        }
    }

    fn is_blank(&self) -> bool {
        matches!(self, Self::Null) || matches!(self, Self::Str(s) if s.is_empty())
    }
}

#[derive(Clone, Debug)]
enum Node {
    Num(Val),
    Str(String),
    Bool(bool),
    Ref(String),
    Pct(Box<Self>),
    Unary(char, Box<Self>),
    Bin(&'static str, Box<Self>, Box<Self>),
    Call(String, Vec<Self>),
}

/// A parsed formula.
#[derive(Clone, Debug)]
pub struct Expression {
    pub source: String,
    ast: Node,
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(Val),
    Str(String),
    Bool(bool),
    Ref(String),
    Fn(String),
    Op(&'static str),
    Open,
    Close,
    Comma,
    End,
}

impl Expression {
    /// # Errors
    ///
    /// Returns `#SYNTAX!` (or `#NAME?` for an unknown function) when the formula doesn't parse.
    pub fn parse(formula: &str) -> Result<Self, FormulaError> {
        let source = formula.trim().trim_start_matches('=');
        if source.trim().is_empty() {
            return Err(FormulaError::syntax("公式不可為空。"));
        }
        if source.len() > 2000 {
            return Err(FormulaError::syntax("公式長度不可超過 2000 字元。"));
        }

        let tokens = tokenize(source)?;
        let mut parser = Parser { tokens, position: 0 };
        let ast = parser.comparison()?;
        if parser.peek() != &Token::End {
            return Err(FormulaError::syntax(format!(
                "公式有多餘的內容：「{}」。",
                token_text(parser.peek())
            )));
        }

        Ok(Self {
            source: formula.to_owned(),
            ast,
        })
    }

    /// Every reference the formula uses.
    #[must_use]
    pub fn references(&self) -> Vec<String> {
        fn walk(node: &Node, out: &mut Vec<String>) {
            match node {
                Node::Ref(name) if !out.contains(name) => out.push(name.clone()),
                Node::Pct(inner) | Node::Unary(_, inner) => walk(inner, out),
                Node::Bin(_, left, right) => {
                    walk(left, out);
                    walk(right, out);
                }
                Node::Call(_, args) => args.iter().for_each(|arg| walk(arg, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        walk(&self.ast, &mut out);
        out
    }

    /// Evaluates with `resolve` for references: a scalar per row, or a whole column (`Val::List`)
    /// in summaries.
    ///
    /// # Errors
    ///
    /// Returns the Excel error the formula hits, or one `resolve` returns.
    pub fn evaluate(&self, resolve: &mut dyn FnMut(&str) -> Result<Val, FormulaError>) -> Result<Val, FormulaError> {
        node(&self.ast, resolve)
    }
}

type Resolve<'a> = dyn FnMut(&str) -> Result<Val, FormulaError> + 'a;

fn node(n: &Node, resolve: &mut Resolve<'_>) -> Result<Val, FormulaError> {
    Ok(match n {
        Node::Num(v) => v.clone(),
        Node::Str(s) => Val::Str(s.clone()),
        Node::Bool(b) => Val::Bool(*b),
        Node::Ref(name) => resolve(name)?,
        Node::Pct(inner) => binary("/", &number(&node(inner, resolve)?)?.into_val(), &Val::Int(100))?,
        Node::Unary(op, inner) => {
            let value = number(&node(inner, resolve)?)?;
            if *op == '-' { value.neg() } else { value.into_val() }
        }
        Node::Bin(op, left, right) => {
            let left = node(left, resolve)?;
            let right = node(right, resolve)?;
            binary(op, &left, &right)?
        }
        Node::Call(name, args) => call(name, args, resolve)?,
    })
}

/// PHP `int|float`.
#[derive(Clone, Copy, Debug)]
enum Num {
    Int(i64),
    Float(f64),
}

impl Num {
    const fn as_f64(self) -> f64 {
        match self {
            Self::Int(i) => i as f64,
            Self::Float(f) => f,
        }
    }

    const fn into_val(self) -> Val {
        match self {
            Self::Int(i) => Val::Int(i),
            Self::Float(f) => Val::Float(f),
        }
    }

    fn neg(self) -> Val {
        match self {
            Self::Int(i) => i.checked_neg().map_or(Val::Float(-(i as f64)), Val::Int),
            Self::Float(f) => Val::Float(-f),
        }
    }

    fn is_zero(self) -> bool {
        self.as_f64() == 0.0
    }
}

/// PHP int arithmetic that overflows to float.
fn arith(a: Num, b: Num, int: fn(i64, i64) -> Option<i64>, float: fn(f64, f64) -> f64) -> Val {
    match (a, b) {
        (Num::Int(x), Num::Int(y)) => int(x, y).map_or_else(|| Val::Float(float(x as f64, y as f64)), Val::Int),
        _ => Val::Float(float(a.as_f64(), b.as_f64())),
    }
}

fn binary(op: &str, left: &Val, right: &Val) -> Result<Val, FormulaError> {
    if op == "&" {
        return Ok(Val::Str(text(left)? + &text(right)?));
    }
    if matches!(op, "=" | "<>" | "!=" | "<" | ">" | "<=" | ">=") {
        return compare(op, left, right).map(Val::Bool);
    }
    let a = number(left)?;
    let b = number(right)?;
    Ok(match op {
        "+" => arith(a, b, i64::checked_add, |x, y| x + y),
        "-" => arith(a, b, i64::checked_sub, |x, y| x - y),
        "*" => arith(a, b, i64::checked_mul, |x, y| x * y),
        "/" => {
            if b.is_zero() {
                return Err(FormulaError::new("#DIV/0!", "除以零。"));
            }
            // PHP: int / int is an int when it divides exactly.
            match (a, b) {
                (Num::Int(x), Num::Int(y)) if x % y == 0 => Val::Int(x / y),
                _ => Val::Float(a.as_f64() / b.as_f64()),
            }
        }
        "^" => match (a, b) {
            (Num::Int(x), Num::Int(y)) if y >= 0 => u32::try_from(y)
                .ok()
                .and_then(|y| x.checked_pow(y))
                .map_or_else(|| Val::Float((x as f64).powf(y as f64)), Val::Int),
            _ => Val::Float(a.as_f64().powf(b.as_f64())),
        },
        _ => return Err(FormulaError::syntax(format!("未知的運算子 {op}。"))),
    })
}

fn call(name: &str, arguments: &[Node], resolve: &mut Resolve<'_>) -> Result<Val, FormulaError> {
    // IF 短路：不計算沒被選到的分支（例如 IF(qty=0, 0, total/qty)）。
    if name == "IF" {
        if !(2..=3).contains(&arguments.len()) {
            return Err(FormulaError::value("IF 需要 2 到 3 個參數。"));
        }
        let branch = if truthy(&node(&arguments[0], resolve)?)? { 1 } else { 2 };
        return match arguments.get(branch) {
            Some(argument) => node(argument, resolve),
            None => Ok(Val::Bool(false)),
        };
    }
    if name == "IFS" {
        if arguments.is_empty() || !arguments.len().is_multiple_of(2) {
            return Err(FormulaError::value("IFS 需要成對的條件與結果。"));
        }
        for pair in arguments.chunks(2) {
            if truthy(&node(&pair[0], resolve)?)? {
                return node(&pair[1], resolve);
            }
        }
        return Ok(Val::Null);
    }
    if name == "IFNULL" || name == "COALESCE" {
        for argument in arguments {
            let value = node(argument, resolve)?;
            if !value.is_blank() {
                return Ok(value);
            }
        }
        return Ok(Val::Null);
    }

    let values = arguments
        .iter()
        .map(|argument| node(argument, resolve))
        .collect::<Result<Vec<_>, _>>()?;
    let flat = flatten(&values);
    let numbers = || -> Result<Vec<Num>, FormulaError> { flat.iter().filter(|v| !v.is_blank()).map(number).collect() };
    let single = |values: &[Val]| -> Result<Val, FormulaError> {
        match values {
            [value] if !matches!(value, Val::List(_)) => Ok(value.clone()),
            _ => Err(FormulaError::value(format!("{name} 需要一個值。"))),
        }
    };
    let arg = |index: usize| values.get(index).cloned().unwrap_or(Val::Null);

    Ok(match name {
        "AND" => Val::Bool(
            flat.iter()
                .map(truthy)
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .all(|b| b),
        ),
        "OR" => Val::Bool(
            flat.iter()
                .map(truthy)
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .any(|b| b),
        ),
        "NOT" => Val::Bool(!truthy(&single(&values)?)?),
        "ISBLANK" => Val::Bool(single(&values)?.is_blank()),
        "ROUND" => {
            let places = number(values.get(1).unwrap_or(&Val::Int(0)))?.as_f64() as i32;
            Val::Float(php::round(number(&arg(0))?.as_f64(), places))
        }
        "FLOOR" => Val::Float(number(&single(&values)?)?.as_f64().floor()),
        "CEILING" => Val::Float(number(&single(&values)?)?.as_f64().ceil()),
        "ABS" => match number(&single(&values)?)? {
            Num::Int(i) => i.checked_abs().map_or(Val::Float((i as f64).abs()), Val::Int),
            Num::Float(f) => Val::Float(f.abs()),
        },
        "SQRT" => {
            let value = number(&single(&values)?)?.as_f64();
            if value < 0.0 {
                return Err(FormulaError::value("SQRT 不接受負數。"));
            }
            Val::Float(value.sqrt())
        }
        "MOD" => {
            let divisor = number(values.get(1).unwrap_or(&Val::Int(0)))?;
            if divisor.is_zero() {
                return Err(FormulaError::new("#DIV/0!", "MOD 除以零。"));
            }
            Val::Float(number(&arg(0))?.as_f64() % divisor.as_f64())
        }
        "POWER" => binary("^", &arg(0), values.get(1).unwrap_or(&Val::Int(1)))?,
        "SUM" => sum(&numbers()?),
        "AVG" | "AVERAGE" => {
            let numbers = numbers()?;
            if numbers.is_empty() {
                return Err(FormulaError::new("#DIV/0!", "AVERAGE 沒有數值。"));
            }
            let total = sum(&numbers);
            binary("/", &total, &Val::Int(i64::try_from(numbers.len()).unwrap_or(i64::MAX)))?
        }
        "COUNT" => Val::Int(count(flat.iter().filter(|v| is_numeric_value(v)))),
        "COUNTA" => Val::Int(count(flat.iter().filter(|v| !v.is_blank()))),
        "MIN" | "MAX" => {
            let numbers = numbers()?;
            let pick = numbers.into_iter().reduce(|a, b| {
                let replace = if name == "MIN" {
                    b.as_f64() < a.as_f64()
                } else {
                    b.as_f64() > a.as_f64()
                };
                if replace { b } else { a }
            });
            pick.map_or(Val::Int(0), Num::into_val)
        }
        "CONCAT" => Val::Str(flat.iter().map(text).collect::<Result<String, _>>()?),
        "UPPER" => Val::Str(text(&single(&values)?)?.to_uppercase()),
        "LOWER" => Val::Str(text(&single(&values)?)?.to_lowercase()),
        "TRIM" => Val::Str(text(&single(&values)?)?.trim().to_owned()),
        "LEN" => Val::Int(count(text(&single(&values)?)?.chars())),
        "LEFT" => {
            let length = number(values.get(1).unwrap_or(&Val::Int(1)))?.as_f64() as i64;
            let text = text(&arg(0))?;
            Val::Str(text.chars().take(usize::try_from(length.max(0)).unwrap_or(0)).collect())
        }
        "RIGHT" => {
            let length = (number(values.get(1).unwrap_or(&Val::Int(1)))?.as_f64() as i64).max(1);
            let chars: Vec<char> = text(&arg(0))?.chars().collect();
            let skip = chars.len().saturating_sub(usize::try_from(length).unwrap_or(0));
            Val::Str(chars[skip..].iter().collect())
        }
        _ => return Err(FormulaError::new("#NAME?", format!("未知函式 {name}。"))),
    })
}

fn count<T>(items: impl Iterator<Item = T>) -> i64 {
    i64::try_from(items.count()).unwrap_or(i64::MAX)
}

fn sum(numbers: &[Num]) -> Val {
    numbers.iter().fold(Val::Int(0), |total, n| match total {
        Val::Int(t) => arith(Num::Int(t), *n, i64::checked_add, |x, y| x + y),
        Val::Float(t) => Val::Float(t + n.as_f64()),
        other => other,
    })
}

fn flatten(values: &[Val]) -> Vec<Val> {
    let mut flat = Vec::new();
    for value in values {
        match value {
            Val::List(items) => flat.extend(flatten(items)),
            other => flat.push(other.clone()),
        }
    }
    flat
}

/// PHP `is_numeric`.
pub(crate) fn is_numeric_text(text: &str) -> bool {
    let trimmed = text
        .trim_start_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C'])
        .trim_end_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
    let digits = trimmed.trim_start_matches(['+', '-']);
    !digits.is_empty()
        && digits.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        && !digits.contains(['x', 'X'])
        && trimmed.parse::<f64>().is_ok_and(f64::is_finite)
        && !trimmed.eq_ignore_ascii_case("inf")
}

fn is_numeric_value(value: &Val) -> bool {
    match value {
        Val::Int(_) | Val::Float(_) => true,
        Val::Str(s) => is_numeric_text(s),
        _ => false,
    }
}

/// `"12"` → int 12, `"1.5"` → float (PHP `$string + 0`).
pub(crate) fn numeric_text(text: &str) -> Option<Val> {
    if !is_numeric_text(text) {
        return None;
    }
    let trimmed = text.trim();
    if let Ok(i) = trimmed.parse::<i64>() {
        return Some(Val::Int(i));
    }
    trimmed.parse::<f64>().ok().map(Val::Float)
}

fn number(value: &Val) -> Result<Num, FormulaError> {
    Ok(match value {
        Val::Null => Num::Int(0),
        Val::Bool(b) => Num::Int(i64::from(*b)),
        Val::Int(i) => Num::Int(*i),
        Val::Float(f) => Num::Float(*f),
        Val::Str(s) if s.is_empty() => Num::Int(0),
        Val::Str(s) => match numeric_text(s) {
            Some(Val::Int(i)) => Num::Int(i),
            Some(Val::Float(f)) => Num::Float(f),
            _ => return Err(FormulaError::value(format!("「{s}」不是數值。"))),
        },
        Val::List(_) => {
            return Err(FormulaError::value(
                "這裡需要單一值，請用 SUM、AVG 等彙總函式處理整欄。",
            ));
        }
    })
}

/// Formula text: `TRUE`/`FALSE`, whole floats without decimals.
pub(crate) fn text(value: &Val) -> Result<String, FormulaError> {
    Ok(match value {
        Val::Null => String::new(),
        Val::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        Val::Int(i) => i.to_string(),
        Val::Float(f) if f.floor() == *f && f.abs() < 1e15 => format!("{}", *f as i64),
        Val::Float(f) => php::float_string(*f),
        Val::Str(s) => s.clone(),
        Val::List(_) => return Err(FormulaError::value("這裡需要單一值，請用彙總函式處理整欄。")),
    })
}

fn truthy(value: &Val) -> Result<bool, FormulaError> {
    Ok(match value {
        Val::Bool(b) => *b,
        Val::Str(s) if !is_numeric_text(s) => matches!(s.to_uppercase().as_str(), "TRUE" | "YES" | "Y"),
        other => number(other)?.as_f64() != 0.0,
    })
}

fn compare(op: &str, left: &Val, right: &Val) -> Result<bool, FormulaError> {
    let numeric = |v: &Val| {
        matches!(v, Val::Null | Val::Int(_) | Val::Float(_) | Val::Bool(_))
            || matches!(v, Val::Str(s) if is_numeric_text(s))
    };
    let ordering = if numeric(left) && numeric(right) {
        number(left)?
            .as_f64()
            .partial_cmp(&number(right)?.as_f64())
            .unwrap_or(std::cmp::Ordering::Equal)
    } else {
        // Excel 的字串比較不分大小寫。
        text(left)?.to_lowercase().cmp(&text(right)?.to_lowercase())
    };
    Ok(match op {
        "=" => ordering.is_eq(),
        "<>" | "!=" => !ordering.is_eq(),
        "<" => ordering.is_lt(),
        ">" => ordering.is_gt(),
        "<=" => ordering.is_le(),
        _ => ordering.is_ge(),
    })
}

// ---------------------------------------------------------------- parsing

fn token_text(token: &Token) -> String {
    match token {
        Token::Num(v) => text(v).unwrap_or_default(),
        Token::Str(s) | Token::Ref(s) | Token::Fn(s) => s.clone(),
        Token::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        Token::Op(op) => (*op).to_owned(),
        Token::Open => "(".to_owned(),
        Token::Close => ")".to_owned(),
        Token::Comma => ",".to_owned(),
        Token::End => String::new(),
    }
}

fn tokenize(source: &str) -> Result<Vec<Token>, FormulaError> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }

        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit)) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    i = j;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let literal: String = chars[start..i].iter().collect();
            let value = if literal.contains(['.', 'e', 'E']) {
                Val::Float(
                    literal
                        .parse()
                        .map_err(|_| FormulaError::syntax(format!("無法辨識的數字「{literal}」。")))?,
                )
            } else {
                literal
                    .parse()
                    .map(Val::Int)
                    .unwrap_or_else(|_| Val::Float(literal.parse().unwrap_or(0.0)))
            };
            tokens.push(Token::Num(value));
            continue;
        }

        if c == '"' {
            let mut value = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None => return Err(FormulaError::syntax("字串缺少結尾的引號。")),
                    Some('"') if chars.get(i + 1) == Some(&'"') => {
                        value.push('"');
                        i += 2;
                    }
                    Some('"') => {
                        i += 1;
                        break;
                    }
                    Some(other) => {
                        value.push(*other);
                        i += 1;
                    }
                }
            }
            tokens.push(Token::Str(value));
            continue;
        }

        if c == '[' {
            let Some(end) = chars[i..].iter().position(|&ch| ch == ']') else {
                return Err(FormulaError::syntax("參照缺少結尾的 ]。"));
            };
            let name: String = chars[i + 1..i + end].iter().collect::<String>().trim().to_owned();
            if name.is_empty() {
                return Err(FormulaError::syntax("[] 參照不可為空。"));
            }
            tokens.push(Token::Ref(name));
            i += end + 1;
            continue;
        }

        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let upper = word.to_uppercase();
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            tokens.push(match upper.as_str() {
                "TRUE" => Token::Bool(true),
                "FALSE" => Token::Bool(false),
                _ if chars.get(j) == Some(&'(') => Token::Fn(upper),
                _ => Token::Ref(word),
            });
            continue;
        }

        let two: String = chars[i..chars.len().min(i + 2)].iter().collect();
        if let Some(op) = ["<=", ">=", "<>", "!="].into_iter().find(|op| *op == two) {
            tokens.push(Token::Op(op));
            i += 2;
            continue;
        }

        let token = match c {
            '(' => Token::Open,
            ')' => Token::Close,
            ',' => Token::Comma,
            '+' => Token::Op("+"),
            '-' => Token::Op("-"),
            '*' => Token::Op("*"),
            '/' => Token::Op("/"),
            '^' => Token::Op("^"),
            '&' => Token::Op("&"),
            '=' => Token::Op("="),
            '<' => Token::Op("<"),
            '>' => Token::Op(">"),
            '%' => Token::Op("%"),
            other => return Err(FormulaError::syntax(format!("無法辨識的字元「{other}」。"))),
        };
        tokens.push(token);
        i += 1;
    }

    tokens.push(Token::End);
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.position]
    }

    fn next(&mut self) -> Token {
        let token = self.tokens[self.position].clone();
        if self.position + 1 < self.tokens.len() {
            self.position += 1;
        }
        token
    }

    fn accept(&mut self, operators: &[&'static str]) -> Option<&'static str> {
        if let Token::Op(op) = self.peek()
            && let Some(found) = operators.iter().find(|candidate| *candidate == op)
        {
            let found = *found;
            self.position += 1;
            return Some(found);
        }
        None
    }

    fn binary_level(
        &mut self,
        operators: &[&'static str],
        next: fn(&mut Self) -> Result<Node, FormulaError>,
    ) -> Result<Node, FormulaError> {
        let mut left = next(self)?;
        while let Some(op) = self.accept(operators) {
            left = Node::Bin(op, Box::new(left), Box::new(next(self)?));
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Node, FormulaError> {
        self.binary_level(&["=", "<>", "!=", "<", ">", "<=", ">="], Self::concat)
    }

    fn concat(&mut self) -> Result<Node, FormulaError> {
        self.binary_level(&["&"], Self::additive)
    }

    fn additive(&mut self) -> Result<Node, FormulaError> {
        self.binary_level(&["+", "-"], Self::multiplicative)
    }

    fn multiplicative(&mut self) -> Result<Node, FormulaError> {
        self.binary_level(&["*", "/"], Self::power)
    }

    fn power(&mut self) -> Result<Node, FormulaError> {
        let base = self.unary()?;
        if self.accept(&["^"]).is_some() {
            return Ok(Node::Bin("^", Box::new(base), Box::new(self.power()?)));
        }
        Ok(base)
    }

    fn unary(&mut self) -> Result<Node, FormulaError> {
        if let Some(op) = self.accept(&["-", "+"]) {
            return Ok(Node::Unary(if op == "-" { '-' } else { '+' }, Box::new(self.unary()?)));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Node, FormulaError> {
        let mut node = self.primary()?;
        while self.accept(&["%"]).is_some() {
            node = Node::Pct(Box::new(node));
        }
        Ok(node)
    }

    fn primary(&mut self) -> Result<Node, FormulaError> {
        match self.next() {
            Token::Num(value) => Ok(Node::Num(value)),
            Token::Str(text) => Ok(Node::Str(text)),
            Token::Bool(b) => Ok(Node::Bool(b)),
            Token::Ref(name) => Ok(Node::Ref(name)),
            Token::Open => {
                let inner = self.comparison()?;
                self.expect(&Token::Close, ")")?;
                Ok(inner)
            }
            Token::Fn(name) => {
                if !FUNCTIONS.contains(&name.as_str()) {
                    return Err(FormulaError::new(
                        "#NAME?",
                        format!("未知函式 {name}。可用：{}。", FUNCTIONS.join("、")),
                    ));
                }
                self.expect(&Token::Open, "(")?;
                let mut arguments = Vec::new();
                if self.peek() != &Token::Close {
                    arguments.push(self.comparison()?);
                    while self.peek() == &Token::Comma {
                        self.position += 1;
                        arguments.push(self.comparison()?);
                    }
                }
                self.expect(&Token::Close, ")")?;
                Ok(Node::Call(name, arguments))
            }
            Token::End => Err(FormulaError::syntax("公式意外結束。")),
            other => Err(FormulaError::syntax(format!("非預期的「{}」。", token_text(&other)))),
        }
    }

    fn expect(&mut self, token: &Token, label: &str) -> Result<(), FormulaError> {
        if &self.next() == token {
            Ok(())
        } else {
            Err(FormulaError::syntax(format!("缺少「{label}」。")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(formula: &str, record: &[(&str, Val)]) -> Result<Val, FormulaError> {
        Expression::parse(formula)?.evaluate(&mut |name| {
            Ok(record
                .iter()
                .find(|(k, _)| *k == name)
                .map_or(Val::Null, |(_, v)| v.clone()))
        })
    }

    #[test]
    fn evaluates_like_php() {
        let row = [
            ("price", Val::Int(120)),
            ("qty", Val::Int(12)),
            ("status", Val::Str("paid".into())),
        ];
        assert_eq!(eval("=price * qty", &row), Ok(Val::Int(1440)));
        assert_eq!(
            eval("=IF(qty >= 10, price * qty * 0.9, price * qty)", &row),
            Ok(Val::Float(1296.0))
        );
        assert_eq!(eval("=ROUND(price / 7, 2)", &row), Ok(Val::Float(17.14)));
        assert_eq!(eval("=price / 4", &row), Ok(Val::Int(30)));
        assert_eq!(
            eval("=\"#\" & qty & \" (\" & UPPER(status) & \")\"", &row),
            Ok(Val::Str("#12 (PAID)".into()))
        );
        assert_eq!(eval("=2 ^ 3 ^ 2", &row), Ok(Val::Int(512)));
        assert_eq!(eval("=50%", &row), Ok(Val::Float(0.5)));
        assert_eq!(eval("=-qty + 2", &row), Ok(Val::Int(-10)));
        assert_eq!(eval("=status = \"PAID\"", &row), Ok(Val::Bool(true)));
        assert_eq!(eval("=price / 0", &row).unwrap_err().code, "#DIV/0!");
        assert_eq!(eval("=status * 2", &row).unwrap_err().code, "#VALUE!");
        assert_eq!(Expression::parse("=NOPE(1)").unwrap_err().code, "#NAME?");
        assert_eq!(Expression::parse("=(1 + 2").unwrap_err().code, "#SYNTAX!");
        assert_eq!(
            Expression::parse("=a + [b.c] * SUM(d)").unwrap().references(),
            ["a", "b.c", "d"]
        );
    }

    #[test]
    fn summarises_lists() {
        let column = [("subtotal", Val::List(vec![Val::Int(100), Val::Int(250), Val::Null]))];
        assert_eq!(eval("=SUM(subtotal)", &column), Ok(Val::Int(350)));
        assert_eq!(eval("=ROUND(SUM(subtotal) * 1.05, 0)", &column), Ok(Val::Float(368.0)));
        assert_eq!(eval("=AVERAGE(subtotal)", &column), Ok(Val::Int(175)));
        assert_eq!(eval("=COUNT(subtotal)", &column), Ok(Val::Int(2)));
        assert_eq!(eval("=MAX(subtotal)", &column), Ok(Val::Int(250)));
    }
}
