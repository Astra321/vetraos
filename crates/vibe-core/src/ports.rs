use std::collections::BTreeSet;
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

/// Fast, zero-dependency scanner for active localhost dev server ports.
/// Reads `/proc/net/tcp` and `/proc/net/tcp6` on Linux with a `netstat` fallback on Windows.
pub fn scan_dev_ports() -> Vec<ActivePort> {
    let listening = listening_tcp_ports();
    let mut active = Vec::new();
    for (port, label) in WATCHED_DEV_PORTS {
        if listening.contains(port) {
            active.push(ActivePort {
                port: *port,
                label: (*label).to_string(),
                url: format!("http://localhost:{port}"),
            });
        }
    }
    active
}

/// Kill any process bound to a given localhost port (Linux `fuser`/`lsof` fallback).
pub fn kill_port(port: u16) -> Result<(), String> {
    #[cfg(unix)]
    {
        let target = format!("{port}/tcp");
        if Command::new("fuser")
            .args(["-k", &target])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return Ok(());
        }
        let script = format!("pids=$(lsof -ti :{port} 2>/dev/null); [ -n \"$pids\" ] && kill -9 $pids");
        let st = Command::new("sh")
            .args(["-c", &script])
            .status()
            .map_err(|e| e.to_string())?;
        if st.success() {
            Ok(())
        } else {
            Err(format!("Could not stop process on port :{port} (may require sudo/service stop)"))
        }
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
