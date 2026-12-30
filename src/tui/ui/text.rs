use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn clean(s: &str) -> String {
    s.chars().map(|c|if c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200b}'..='\u{200f}'){'\u{fffd}'}else{c}).collect()
}

pub fn clip(s: &str, width: u16) -> String {
    let safe = clean(s);
    let width = width as usize;
    if safe.width() <= width {
        return safe;
    }
    let suffix = if width >= 3 { "..." } else { "" };
    let mut budget = width - suffix.len();
    let mut value = String::new();
    for c in safe.chars() {
        let w = c.width().unwrap_or(0);
        if w > budget {
            break;
        }
        budget -= w;
        value.push(c);
    }
    value.push_str(suffix);
    value
}

pub fn number(value: impl Into<i128>) -> String {
    let v = value.into();
    let s = v.unsigned_abs().to_string();
    let mut out = if v < 0 {
        String::from("-")
    } else {
        String::new()
    };
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',')
        }
        out.push(ch)
    }
    out
}
pub fn compact(n: u64, width: usize) -> String {
    let full = number(n);
    if full.len() <= width {
        return full;
    }
    for (i, unit) in ["k", "M", "G", "T", "P", "E"].iter().enumerate() {
        let scale = 1000u64.pow(i as u32 + 1);
        if n / scale < 1000 {
            return format!("{:.1}{unit}", n as f64 / scale as f64);
        }
    }
    full
}
pub fn pct(n: u64, d: u64, empty: &str) -> String {
    if d == 0 || n > d {
        return empty.to_owned();
    }
    let x = (u128::from(n) * 1000 + u128::from(d) / 2) / u128::from(d);
    match x {
        0 if n > 0 => "<0.1%".to_owned(),
        1000 if n < d => ">99.9%".to_owned(),
        _ => format!("{}.{:01}%", x / 10, x % 10),
    }
}
pub fn time(s: u64) -> String {
    format!("{:02}:{:02}", s / 60, s % 60)
}
