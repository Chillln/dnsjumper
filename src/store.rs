//! DNS 列表持久化（每行 `名称<TAB>DNS1<TAB>DNS2`）。
//!
//! 绿色免安装版优先将 `dns.txt` 保存在程序同目录；
//! 若为安装版（位于 Program Files 或同目录存在 `uninstall.exe`）或程序目录不可写，则自动回退到 `%APPDATA%\DNSJumper\dns.txt`。

use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use crate::dns::{Entry, defaults};

fn exe_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.parent().map(Path::to_path_buf)
}

fn appdata_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("DNSJumper").join("dns.txt"))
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
        let local = dir.join("dns.txt");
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

fn parse_entries(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let name = parts.next()?.trim();
            let dns1 = parts.next()?.trim();
            let dns2 = parts.next().unwrap_or("").trim();
            if name.is_empty() || dns1.parse::<IpAddr>().is_err() {
                return None;
            }
            if !dns2.is_empty() && dns2.parse::<IpAddr>().is_err() {
                return None;
            }
            Some(Entry {
                name: name.to_owned(),
                dns1: dns1.to_owned(),
                dns2: dns2.to_owned(),
            })
        })
        .collect()
}

fn format_entries(entries: &[Entry]) -> String {
    entries
        .iter()
        .map(|entry| format!("{}\t{}\t{}\n", entry.name, entry.dns1, entry.dns2))
        .collect()
}

pub fn load() -> Vec<Entry> {
    let Some(path) = config_path() else {
        return defaults();
    };
    let Ok(text) = fs::read_to_string(path) else {
        return defaults();
    };
    let entries = parse_entries(&text);
    if entries.is_empty() {
        defaults()
    } else {
        entries
    }
}

pub fn save(entries: &[Entry]) -> Result<(), String> {
    let text = format_entries(entries);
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
    use super::{format_entries, parse_entries};
    use crate::dns::Entry;

    #[test]
    fn roundtrip_and_skip_corrupt_lines() {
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
        let mut raw = format_entries(&valid);
        raw.push_str("坏条目\tnot-an-ip\t\n");
        raw.push_str("坏备用\t8.8.8.8\tinvalid\n");
        raw.push_str("\t8.8.8.8\t\n");

        assert_eq!(parse_entries(&raw), valid);
    }
}
