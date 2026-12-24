use std::net::IpAddr;

use super::Adapter;

pub fn list_adapters() -> Result<Vec<Adapter>, String> {
    Err("Network adapter control is available on Windows only".to_owned())
}

pub fn set_dns(_adapter: &Adapter, _servers: &[IpAddr]) -> Result<(), String> {
    Err("DNS settings can only be changed on Windows".to_owned())
}

pub fn use_dhcp(_adapter: &Adapter) -> Result<(), String> {
    Err("DNS settings can only be changed on Windows".to_owned())
}
