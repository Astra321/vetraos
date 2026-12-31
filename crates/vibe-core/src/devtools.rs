use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn format_json(input: &str) -> String {
    respace_json(input, true)
}

pub fn minify_json(input: &str) -> String {
    respace_json(input, false)
}

/// Checks the JSON, then changes only the white space. Rebuilding it from parsed values would
/// sort the keys and round long numbers such as database IDs.
fn respace_json(input: &str, pretty: bool) -> String {
    let src = input.trim();
    if let Err(e) = serde_json::from_str::<Value>(src) {
        return format!("Invalid JSON: {e}");
    }
    let mut out = String::with_capacity(src.len() * 2);
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut chars = src.chars().peekable();
    let newline = |out: &mut String, depth: usize| {
        if pretty {
            out.push('\n');
            out.push_str(&"  ".repeat(depth));
        }
    };
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '{' | '[' => {
                out.push(c);
                while chars.peek().is_some_and(|n| n.is_whitespace()) {
                    chars.next();
                }
                if matches!(chars.peek(), Some('}') | Some(']')) {
                    out.push(chars.next().unwrap_or(' '));
                } else {
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                newline(&mut out, depth);
            }
            ':' => out.push_str(if pretty { ": " } else { ":" }),
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    out
}

pub fn base64_encode(input: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(((bytes.len() + 2) / 3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> Result<String, String> {
    let clean: String = input
        .trim()
        .replace('-', "+")
        .replace('_', "/")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let clean = clean.trim_end_matches('=');
    if clean.contains('=') || clean.len() % 4 == 1 {
        return Err("Not valid base64: wrong length or padding".into());
    }
    let pad = (4 - (clean.len() % 4)) % 4;
    let padded = format!("{clean}{}", "=".repeat(pad));
    let mut out = Vec::new();
    let val_of = |b: u8| -> Result<u32, String> {
        match b {
            b'A'..=b'Z' => Ok((b - b'A') as u32),
            b'a'..=b'z' => Ok((b - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((b - b'0' + 52) as u32),
            b'+' => Ok(62),
            b'/' => Ok(63),
            b'=' => Ok(0),
            _ => Err(format!("Invalid base64 char: {}", b as char)),
        }
    };
    let bytes = padded.as_bytes();
    for chunk in bytes.chunks(4) {
        if chunk.len() < 4 {
            break;
        }
        let n = (val_of(chunk[0])? << 18)
            | (val_of(chunk[1])? << 12)
            | (val_of(chunk[2])? << 6)
            | val_of(chunk[3])?;
        out.push(((n >> 16) & 0xff) as u8);
        if chunk[2] != b'=' {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if chunk[3] != b'=' {
            out.push((n & 0xff) as u8);
        }
    }
    String::from_utf8(out).map_err(|_| "Decoded bytes are not valid UTF-8".into())
}

pub fn decode_jwt(token: &str) -> String {
    let parts: Vec<&str> = token.trim().split('.').collect();
    if parts.len() < 2 {
        return "Paste a valid JWT (header.payload.signature)".into();
    }
    let header = base64_decode(parts[0])
        .map(|s| format_json(&s))
        .unwrap_or_else(|e| format!("Header error: {e}"));
    let payload = base64_decode(parts[1])
        .map(|s| format_json(&s))
        .unwrap_or_else(|e| format!("Payload error: {e}"));
    format!(
        "=== HEADER ===\n{header}\n\n=== PAYLOAD ===\n{payload}\n\nThe signature was not checked: anyone can write a token like this."
    )
}

pub fn generate_uuid_v4() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);

    let mut bytes = [0u8; 16];
    #[allow(unused_mut)] // only changed on Unix
    let mut filled = false;
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(&mut bytes).is_ok() {
                filled = true;
            }
        }
    }
    if !filled {
        let mut seed = (SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1) as u64)
            ^ (std::process::id() as u64).wrapping_mul(0x9e3779b97f4a7c15)
            ^ COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_mul(0xbf58476d1ce4e5b9);
        for b in &mut bytes {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *b = (seed >> 33) as u8;
        }
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        bytes[6], bytes[7],
        bytes[8], bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

pub fn unix_now_summary() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let iso = chrono::Local::now().to_rfc3339();
    format!("Unix: {secs}\nISO:  {iso}")
}

/// Calculates an expression such as `(2 + 3) * 4.5 - 2^3`. `None` when it is not a calculation.
/// `%` is the remainder between two numbers and "percent" after one (`200 * 15%`).
pub fn eval_math(expr: &str) -> Option<String> {
    let chars: Vec<char> = expr
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ',')
        .collect();
    let mut p = MathParser { c: &chars, i: 0, depth: 0 };
    let v = p.sum()?;
    if p.i != chars.len() || !v.is_finite() {
        return None;
    }
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return Some(format!("{}", v as i64));
    }
    // Rounded so that 0.1 + 0.2 reads 0.3
    let digits = 12i32.saturating_sub(v.abs().log10().floor() as i32).clamp(0, 17) as usize;
    let s = format!("{v:.digits$}");
    Some(if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    })
}

struct MathParser<'a> {
    c: &'a [char],
    i: usize,
    depth: usize,
}

impl MathParser<'_> {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }

    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        while let Some(op @ ('+' | '-')) = self.peek() {
            self.i += 1;
            let r = self.product()?;
            v = if op == '+' { v + r } else { v - r };
        }
        Some(v)
    }

    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        while let Some(op @ ('*' | 'x' | '×' | '/' | '÷' | '%')) = self.peek() {
            self.i += 1;
            let r = self.unary()?;
            v = match op {
                '*' | 'x' | '×' => v * r,
                _ if r == 0.0 => return None,
                '%' => v % r,
                _ => v / r,
            };
        }
        Some(v)
    }

    fn unary(&mut self) -> Option<f64> {
        // A limit, because very deep nesting would overflow the stack and end the program
        self.depth += 1;
        if self.depth > 100 {
            return None;
        }
        let v = match self.peek() {
            Some('-') => {
                self.i += 1;
                -self.unary()?
            }
            Some('+') => {
                self.i += 1;
                self.unary()?
            }
            _ => {
                let base = self.atom()?;
                if self.peek() == Some('^') {
                    self.i += 1;
                    base.powf(self.unary()?)
                } else {
                    base
                }
            }
        };
        self.depth -= 1;
        Some(v)
    }

    fn atom(&mut self) -> Option<f64> {
        let mut v = if self.peek() == Some('(') {
            self.i += 1;
            let v = self.sum()?;
            if self.peek() != Some(')') {
                return None;
            }
            self.i += 1;
            v
        } else {
            let start = self.i;
            while matches!(self.peek(), Some('0'..='9' | '.')) {
                self.i += 1;
            }
            self.c[start..self.i].iter().collect::<String>().parse().ok()?
        };
        let next = self.c.get(self.i + 1);
        if self.peek() == Some('%') && !matches!(next, Some('0'..='9' | '.' | '(')) {
            self.i += 1;
            v /= 100.0;
        }
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculator_follows_the_usual_rules() {
        for (expr, want) in [
            ("2+3*4", "14"),
            ("(2 + 3) * 4", "20"),
            ("10-2-3", "5"),
            ("-3 + 5", "2"),
            ("2*-3", "-6"),
            ("2^3^2", "512"),
            ("-2^2", "-4"),
            ("0.1+0.2", "0.3"),
            ("10/4", "2.5"),
            ("1/3", "0.3333333333333"),
            ("1,000 * 2", "2000"),
            ("17 % 5", "2"),
            ("200 * 15%", "30"),
            ("42", "42"),
        ] {
            assert_eq!(eval_math(expr).as_deref(), Some(want), "{expr}");
        }
        for bad in ["", "1/0", "2+", "(1", "1)", "abc", "1..2", "2 3 +"] {
            assert_eq!(eval_math(bad), None, "{bad}");
        }
        assert_eq!(eval_math(&"(".repeat(100_000)), None);
        assert_eq!(eval_math(&"-".repeat(100_000)), None);
    }

    #[test]
    fn json_tools_keep_key_order_and_long_numbers() {
        let src = r#"{"z": 12345678901234567890123, "a": [1, {}, []], "s": "a: {b}, \"c\""}"#;
        assert_eq!(
            minify_json(src),
            r#"{"z":12345678901234567890123,"a":[1,{},[]],"s":"a: {b}, \"c\""}"#
        );
        let pretty = format_json(src);
        assert!(pretty.starts_with("{\n  \"z\": 12345678901234567890123,\n  \"a\": [\n    1,\n    {},\n    []\n  ],"));
        assert_eq!(minify_json(&pretty), minify_json(src));
        assert!(format_json("{oops").starts_with("Invalid JSON"));
    }

    #[test]
    fn base64_round_trip_and_bad_input() {
        for s in ["", "a", "ab", "abc", "مرحبا"] {
            assert_eq!(base64_decode(&base64_encode(s)).unwrap(), s);
        }
        assert_eq!(base64_decode("YWI").unwrap(), "ab");
        assert!(base64_decode("A").is_err());
        assert!(base64_decode("YW=I").is_err());
    }
}
