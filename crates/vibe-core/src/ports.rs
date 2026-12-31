use std::collections::{BTreeMap, BTreeSet};
#[cfg(unix)]
use std::fs;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivePort {
    pub port: u16,
    pub label: String,
    pub url: String,
}

const WATCHED_DEV_PORTS: &[(u16, &str)] = &[
    (3000, "React / Next.js"),
    (3001, "Dev Server"),
    (4000, "API / GraphQL"),
    (4321, "Astro"),
    (5000, "Flask / API"),
    (5173, "Vite / React"),
    (5174, "Vite Secondary"),
    (8000, "FastAPI / Django"),
    (8080, "Java Spring / HTTP"),
    (8787, "Cloudflare Wrangler"),
    (11434, "Ollama Local LLM"),
];

/// Every port on which a program of this person listens, plus the well-known development ports.
/// `ss` names a program only when it belongs to the person who asks, so system services drop out.
pub fn scan_dev_ports() -> Vec<ActivePort> {
    let mut found = programs_on_ports();
    for port in listening_tcp_ports() {
        if WATCHED_DEV_PORTS.iter().any(|(p, _)| *p == port) {
            found.entry(port).or_default();
        }
    }
    let mut active: Vec<ActivePort> = found
        .into_iter()
        .map(|(port, program)| ActivePort {
            port,
            label: port_label(port, &program),
            url: format!("http://localhost:{port}"),
        })
        .collect();
    // Well-known ones first: editors and browsers open many ports of their own
    active.sort_by_key(|a| (!WATCHED_DEV_PORTS.iter().any(|(p, _)| *p == a.port), a.port));
    active
}

fn port_label(port: u16, program: &str) -> String {
    let known = WATCHED_DEV_PORTS.iter().find(|(p, _)| *p == port).map(|(_, l)| *l);
    match (known, program) {
        (Some(label), "") => label.to_string(),
        (Some(label), program) => format!("{label} · {program}"),
        (None, program) => program.to_string(),
    }
}

#[cfg(unix)]
fn programs_on_ports() -> BTreeMap<u16, String> {
    match Command::new("ss").arg("-ltnpH").output() {
        Ok(o) => parse_ss(&String::from_utf8_lossy(&o.stdout)),
        Err(_) => BTreeMap::new(),
    }
}

#[cfg(not(unix))]
fn programs_on_ports() -> BTreeMap<u16, String> {
    BTreeMap::new()
}

/// Lines like `LISTEN 0 511 [::1]:5173 [::]:* users:(("node",pid=42,fd=20))`.
#[cfg_attr(not(unix), allow(dead_code))]
fn parse_ss(text: &str) -> BTreeMap<u16, String> {
    let mut found = BTreeMap::new();
    for line in text.lines() {
        let port = line
            .split_whitespace()
            .nth(3)
            .and_then(|local| local.rsplit_once(':'))
            .and_then(|(_, port)| port.parse::<u16>().ok());
        let program = line.split_once("users:((\"").and_then(|(_, rest)| rest.split('"').next());
        if let (Some(port), Some(program)) = (port, program) {
            found.entry(port).or_insert_with(|| program.to_string());
        }
    }
    found
}

/// Kill any process bound to a given localhost port (Linux `fuser`/`lsof` fallback).
pub fn kill_port(port: u16) -> Result<(), String> {
    #[cfg(unix)]
    {
        let target = format!("{port}/tcp");
        // Ask politely first so databases and dev servers can save their state
        for signal in ["-TERM", "-KILL"] {
            let _ = Command::new("fuser").args(["-k", signal, &target]).status();
            // LISTEN only: without it `lsof` also returns browsers connected to the port
            let script = format!(
                "pids=$(lsof -t -iTCP:{port} -sTCP:LISTEN 2>/dev/null); [ -z \"$pids\" ] || kill {signal} $pids"
            );
            let _ = Command::new("sh").args(["-c", &script]).status();
            for _ in 0..10 {
                if !listening_tcp_ports().contains(&port) {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        Err(format!("Could not stop process on port :{port} (may require sudo/service stop)"))
    }
    #[cfg(windows)]
    {
        let script = format!(
            "Get-NetTCPConnection -LocalPort {port} -ErrorAction SilentlyContinue | ForEach-Object {{ Stop-Process -Id $_.OwningProcess -Force -ErrorAction SilentlyContinue }}"
        );
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .status()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Open a localhost/http/https URL in Chromium / default OS browser.
pub fn open_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("Only http:// and https:// URLs are allowed.".into());
    }
    #[cfg(unix)]
    {
        let mut child = Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .or_else(|_| Command::new("chromium").arg(trimmed).spawn())
            .map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    #[cfg(windows)]
    {
        if trimmed.contains(['&', '|', '^', '%', '"', '\n', '\r']) {
            return Err("Unsafe characters in URL.".into());
        }
        Command::new("cmd")
            .args(["/C", "start", "", trimmed])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Launches a zero-account instant public HTTPS preview tunnel for any localhost port in Alacritty.
pub fn share_port_tunnel(port: u16) -> Result<(), String> {
    let tunnel_cmd = format!(
        "echo 'Opening instant public HTTPS tunnel for http://localhost:{port}...'; echo 'Press Ctrl+C to close tunnel.'; ssh -o StrictHostKeyChecking=accept-new -R 80:localhost:{port} nokey@localhost.run; echo ''; read -r -p 'Press Enter to close...'"
    );
    let mut child = Command::new("alacritty")
        .args(["-e", "bash", "-c", &tunnel_cmd])
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn listening_tcp_ports() -> BTreeSet<u16> {
    let mut ports = BTreeSet::new();

    #[cfg(unix)]
    {
        for proc_path in ["/proc/net/tcp", "/proc/net/tcp6"] {
            if let Ok(content) = fs::read_to_string(proc_path) {
                for line in content.lines().skip(1) {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    // State 0A == TCP_LISTEN
                    if cols.len() >= 4 && cols[3] == "0A" {
                        if let Some((_, hex_port)) = cols[1].rsplit_once(':') {
                            if let Ok(port) = u16::from_str_radix(hex_port, 16) {
                                ports.insert(port);
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    {
        if let Ok(output) = Command::new("netstat").args(["-ano", "-p", "TCP"]).output() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if line.contains("LISTENING") {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    if cols.len() >= 2 {
                        if let Some((_, port_str)) = cols[1].rsplit_once(':') {
                            if let Ok(port) = port_str.parse::<u16>() {
                                ports.insert(port);
                            }
                        }
                    }
                }
            }
        }
    }

    ports
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs_of_this_person_are_listed() {
        let text = "LISTEN 0 128 0.0.0.0:22 0.0.0.0:*\n\
                    LISTEN 0 5 127.0.0.1:9123 0.0.0.0:* users:((\"python3\",pid=812,fd=3))\n\
                    LISTEN 0 511 [::1]:5173 [::]:* users:((\"node\",pid=42,fd=20),(\"node\",pid=43,fd=20))\n\
                    LISTEN 0 4096 127.0.0.53%lo:53 0.0.0.0:*\n";
        let found = parse_ss(text);
        assert_eq!(found.keys().copied().collect::<Vec<_>>(), vec![5173, 9123]);
        assert_eq!(port_label(9123, &found[&9123]), "python3");
        assert_eq!(port_label(5173, &found[&5173]), "Vite / React · node");
        assert_eq!(port_label(11434, ""), "Ollama Local LLM");
    }
}
