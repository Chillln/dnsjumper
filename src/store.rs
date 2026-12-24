//! DNS 列表的本地持久化：%APPDATA%\DNSJumper\dns.txt，每行 `名称<TAB>DNS1<TAB>DNS2`。

use std::fs;
use std::path::PathBuf;

use crate::dns::{Entry, defaults};

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("DNSJumper").join("dns.txt"))
}

pub fn load() -> Vec<Entry> {
    let Some(path) = path() else {
        return defaults();
    };
    let Ok(text) = fs::read_to_string(path) else {
        return defaults();
    };
    let entries: Vec<Entry> = text
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let name = parts.next()?.trim();
            let dns1 = parts.next()?.trim();
            let dns2 = parts.next().unwrap_or("").trim();
            (!name.is_empty() && !dns1.is_empty()).then(|| Entry {
                name: name.to_owned(),
                dns1: dns1.to_owned(),
                dns2: dns2.to_owned(),
            })
        })
        .collect();
    if entries.is_empty() {
        defaults()
    } else {
        entries
    }
}

pub fn save(entries: &[Entry]) -> Result<(), String> {
    let path = path().ok_or_else(|| "无法确定配置目录。".to_owned())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("无法创建配置目录：{error}"))?;
    }
    let text: String = entries
        .iter()
        .map(|entry| format!("{}\t{}\t{}\n", entry.name, entry.dns1, entry.dns2))
        .collect();
    fs::write(path, text).map_err(|error| format!("无法保存 DNS 列表：{error}"))
}
