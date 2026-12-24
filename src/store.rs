//! DNS 列表持久化：`dnsjumper.ini`（INI 格式，方便记事本直接查看和编辑）。
//!
//! 绿色免安装版默认将 `dnsjumper.ini` 保存在程序同目录；
//! 若为安装版（位于 Program Files 或同目录存在 `uninstall.exe`）或程序目录不可写，
//! 则自动回退到 `%APPDATA%\DNSJumper\dnsjumper.ini`。

use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use crate::dns::{Entry, defaults};

const INI_NAME: &str = "dnsjumper.ini";

fn exe_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.parent().map(Path::to_path_buf)
}

fn appdata_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("DNSJumper").join(INI_NAME))
}

fn is_installed_dir(dir: &Path) -> bool {
    if dir.join("uninstall.exe").exists() {
        return true;
    }
    let normalized = dir.to_string_lossy().to_ascii_lowercase();
    for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(env_key) {
            let prefix = root.to_string_lossy().to_ascii_lowercase();
            if !prefix.is_empty() && normalized.starts_with(&prefix) {
                return true;
            }
        }
    }
    false
}

fn config_path() -> Option<PathBuf> {
    let appdata = appdata_path();
    if let Some(dir) = exe_dir() {
        let local = dir.join(INI_NAME);
        if local.exists() || dir.join("portable").exists() {
            return Some(local);
        }
        if is_installed_dir(&dir) {
            return appdata;
        }
        if appdata.as_ref().is_some_and(|path| path.exists()) {
            return appdata;
        }
        return Some(local);
    }
    appdata
}

fn parse_ini(text: &str) -> Vec<Entry> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut in_dns_section = true;
    let mut entries = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let section = section.trim();
            in_dns_section = section.eq_ignore_ascii_case("DNS")
                || section.eq_ignore_ascii_case("DnsList")
                || section.eq_ignore_ascii_case("IPv6");
            continue;
        }
        if !in_dns_section {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let mut addrs = value
            .split([',', ';', ' ', '\t'])
            .map(str::trim)
            .filter(|part| !part.is_empty());
        let Some(dns1) = addrs.next() else {
            continue;
        };
        let dns2 = addrs.next().unwrap_or("");
        if dns1.parse::<IpAddr>().is_err() || (!dns2.is_empty() && dns2.parse::<IpAddr>().is_err())
        {
            continue;
        }
        entries.push(Entry {
            name: name.to_owned(),
            dns1: dns1.to_owned(),
            dns2: dns2.to_owned(),
        });
    }

    entries
}

fn format_ini(entries: &[Entry]) -> String {
    let mut out =
        String::from("; DNS Jumper 配置文件（格式：名称 = 首选 DNS, 备用 DNS）\r\n[DNS]\r\n");
    for entry in entries {
        let name = entry.name.replace(['=', '\t', '\r', '\n'], " ");
        if entry.dns2.is_empty() {
            out.push_str(&format!("{} = {}\r\n", name.trim(), entry.dns1));
        } else {
            out.push_str(&format!(
                "{} = {}, {}\r\n",
                name.trim(),
                entry.dns1,
                entry.dns2
            ));
        }
    }
    out
}

pub fn load() -> Vec<Entry> {
    let Some(path) = config_path() else {
        return defaults();
    };
    let Ok(text) = fs::read_to_string(path) else {
        return defaults();
    };
    let entries = parse_ini(&text);
    if entries.is_empty() {
        defaults()
    } else {
        entries
    }
}

pub fn save(entries: &[Entry]) -> Result<(), String> {
    let text = format_ini(entries);
    let primary = config_path().ok_or_else(|| "无法确定配置目录。".to_owned())?;
    match write_file(&primary, &text) {
        Ok(()) => Ok(()),
        Err(first_error) => {
            // 若绿色版所在目录只读，自动回退到 %APPDATA%。
            if let Some(fallback) = appdata_path()
                && fallback != primary
            {
                return write_file(&fallback, &text);
            }
            Err(first_error)
        }
    }
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("无法创建配置目录：{error}"))?;
    }
    fs::write(path, text).map_err(|error| format!("无法保存 DNS 列表：{error}"))
}

#[cfg(test)]
mod tests {
    use super::{format_ini, parse_ini};
    use crate::dns::Entry;

    #[test]
    fn ini_roundtrip_comments_and_sections() {
        let valid = vec![
            Entry {
                name: "Cloudflare".to_owned(),
                dns1: "1.1.1.1".to_owned(),
                dns2: "1.0.0.1".to_owned(),
            },
            Entry {
                name: "私人 DNS".to_owned(),
                dns1: "2606:4700:4700::1111".to_owned(),
                dns2: String::new(),
            },
        ];
        let mut raw = format!("\u{feff}{}", format_ini(&valid));
        raw.push_str("# 注释行\r\n");
        raw.push_str("坏条目 = not-an-ip\r\n");
        raw.push_str("坏备用 = 8.8.8.8, invalid\r\n");
        raw.push_str("[Other]\r\nIgnored = 9.9.9.9\r\n");

        assert_eq!(parse_ini(&raw), valid);
    }
}
