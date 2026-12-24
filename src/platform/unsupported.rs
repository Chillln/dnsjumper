use std::net::IpAddr;

use super::Adapter;

pub fn list_adapters() -> Result<Vec<Adapter>, String> {
    Err("网卡管理功能仅支持 Windows。".to_owned())
}

pub fn set_dns(_adapter: &Adapter, _servers: &[IpAddr]) -> Result<(), String> {
    Err("只能在 Windows 上修改 DNS 设置。".to_owned())
}

pub fn use_dhcp(_adapter: &Adapter) -> Result<(), String> {
    Err("只能在 Windows 上修改 DNS 设置。".to_owned())
}
