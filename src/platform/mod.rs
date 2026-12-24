#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod windows;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    pub id: String,
    pub name: String,
    pub ipv4_dns: Vec<String>,
    pub ipv6_dns: Vec<String>,
}

#[cfg(not(windows))]
pub use unsupported::{
    flush_dns_cache, list_adapters, open_network_connections, set_dns, use_dhcp,
};
#[cfg(windows)]
pub use windows::{flush_dns_cache, list_adapters, open_network_connections, set_dns, use_dhcp};
