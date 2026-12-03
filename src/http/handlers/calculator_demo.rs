//! 計算機 demo，PHP `CalculatorDemoController`。
//!
//! 前端有一台純客戶端的計算機（狀態全在 renderBlade 的狀態存放區），這裡是「送伺服器重算」
//! 那條路的另一端：伺服器只看得到這次明挑進 params 的值，一律當使用者輸入處理。

use cg_component::runtime::render::RenderInput;
use laravel::prelude::*;
use laravel::view::{Html, View};

pub const NAME: &str = "calculator-demo";

/// 支援的運算子。前端傳什麼都不算數，以這裡為準
const OPERATORS: [&str; 4] = ["+", "-", "*", "/"];

/// 按鍵表：(顯示文字, data-param-key, 額外 class)
const KEYPAD: [(&str, &str, &str); 20] = [
    ("C", "clear", "is-fn"),
    ("←", "back", "is-fn"),
    ("±", "neg", "is-fn"),
    ("÷", "op:/", "is-op"),
    ("7", "7", ""),
    ("8", "8", ""),
    ("9", "9", ""),
    ("×", "op:*", "is-op"),
    ("4", "4", ""),
    ("5", "5", ""),
    ("6", "6", ""),
    ("−", "op:-", "is-op"),
    ("1", "1", ""),
    ("2", "2", ""),
    ("3", "3", ""),
    ("+", "op:+", "is-op"),
    ("0", "0", ""),
    (".", ".", ""),
    ("M+", "mem:add", "is-fn"),
    ("=", "eq", "is-eq"),
];

pub async fn index() -> View {
    view("pages.calculator-demo", data! { keypad => KEYPAD })
}

/// 被 render 端點呼叫時渲染的結果片段
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    let a = input.param("a").unwrap_or_default();
    let b = input.param("b").unwrap_or_default();
    let op = input.param("op").unwrap_or_default();
    let precision = input.param("precision").unwrap_or("auto");

    let error = validate(a, b, op);
    let result = match (&error, numeric(a), numeric(b)) {
        (None, Some(a), Some(b)) => Some(compute(a, op, b, precision)),
        _ => None,
    };

    view(
        "pages.calculator-result",
        data! {
            a => a,
            b => b,
            op => op,
            error => error,
            result => result,
            computed_at => crate::support::now().strftime("%H:%M:%S").to_string(),
        },
    )
    .render()
}

/// `None` 代表通過
fn validate(a: &str, b: &str, op: &str) -> Option<String> {
    let (Some(_), Some(b)) = (numeric(a), numeric(b)) else {
        return Some("運算元不是數字".to_owned());
    };
    if !OPERATORS.contains(&op) {
        return Some(format!("不支援的運算子：{op}"));
    }
    if op == "/" && b == 0.0 {
        return Some("除以零".to_owned());
    }
    None
}

/// PHP `is_numeric` 後轉 float：允許前後空白與指數，不接受 inf / nan 字樣
fn numeric(value: &str) -> Option<f64> {
    let trimmed = value.trim_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
    let digits = trimmed.trim_start_matches(['+', '-']);
    if digits.is_empty() || !digits.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn compute(a: f64, op: &str, b: f64, precision: &str) -> String {
    let value = match op {
        "+" => a + b,
        "-" => a - b,
        "*" => a * b,
        _ => a / b,
    };

    // 'auto' 以外的值只接受 0-6，避免收到亂七八糟的位數
    match numeric(precision).filter(|p| (0.0..=6.0).contains(p)) {
        Some(places) => number_format(value, places as usize),
        None => php_string(value),
    }
}

/// PHP `number_format($value, $places, '.', '')`：四捨五入（遠離零）
fn number_format(value: f64, places: usize) -> String {
    let factor = 10f64.powi(places as i32);
    let rounded = (value * factor).round() / factor;
    let formatted = format!("{rounded:.places$}");
    if formatted.trim_start_matches('-').trim_matches(['0', '.']).is_empty() {
        formatted.trim_start_matches('-').to_owned()
    } else {
        formatted
    }
}

/// PHP `(string) $float`：14 位有效數字，整數不帶小數點
fn php_string(value: f64) -> String {
    let rounded: f64 = format!("{value:.13e}").parse().unwrap_or(value);
    format!("{rounded}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_like_php() {
        assert_eq!(compute(0.1, "+", 0.2, "auto"), "0.3");
        assert_eq!(compute(1.0, "+", 1.0, "auto"), "2");
        assert_eq!(compute(1.0, "/", 3.0, "2"), "0.33");
        assert_eq!(compute(2.5, "*", 1.0, "0"), "3");
        assert_eq!(validate("1", "0", "/").as_deref(), Some("除以零"));
        assert_eq!(validate("x", "1", "+").as_deref(), Some("運算元不是數字"));
        assert_eq!(validate("1", "1", "%").as_deref(), Some("不支援的運算子：%"));
        assert_eq!(numeric(" 1e3 "), Some(1000.0));
        assert_eq!(numeric("inf"), None);
    }
}
