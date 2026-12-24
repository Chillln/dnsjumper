#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod windows;

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    pub id: String,
    pub name: String,
    pub dns: String,
}

impl fmt::Display for Adapter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.name)
    }
}

#[cfg(not(windows))]
pub use unsupported::{list_adapters, set_dns, use_dhcp};
#[cfg(windows)]
pub use windows::{list_adapters, set_dns, use_dhcp};
