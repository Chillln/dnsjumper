use std::net::IpAddr;

use super::Adapter;

pub fn list_adapters() -> Result<Vec<Adapter>, String> {
    Err("网卡管理功能仅支持 Windows。".to_owned())
}

pub fn set_dns(_adapters: &[Adapter], _servers: &[IpAddr]) -> Result<usize, String> {
    Err("只能在 Windows 上修改 DNS 设置。".to_owned())
}

pub fn use_dhcp(_adapters: &[Adapter]) -> Result<usize, String> {
    Err("只能在 Windows 上修改 DNS 设置。".to_owned())
}

pub fn flush_dns_cache() -> Result<(), String> {
    Err("只能在 Windows 上清除 DNS 缓存。".to_owned())
}

pub fn open_network_connections() -> Result<(), String> {
    Err("只能在 Windows 上打开网络连接。".to_owned())
}
