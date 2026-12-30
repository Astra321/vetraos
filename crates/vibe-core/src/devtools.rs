use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn format_json(input: &str) -> String {
    match serde_json::from_str::<Value>(input.trim()) {
        Ok(val) => serde_json::to_string_pretty(&val).unwrap_or_else(|e| format!("Error: {e}")),
        Err(e) => format!("Invalid JSON: {e}"),
    }
}

pub fn minify_json(input: &str) -> String {
    match serde_json::from_str::<Value>(input.trim()) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|e| format!("Error: {e}")),
        Err(e) => format!("Invalid JSON: {e}"),
    }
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
    format!("=== HEADER ===\n{header}\n\n=== PAYLOAD ===\n{payload}")
}

pub fn generate_uuid_v4() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);

    let mut bytes = [0u8; 16];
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
