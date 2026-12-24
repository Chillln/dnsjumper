mod presets;
mod probe;

pub use presets::{DnsPreset, PRESETS, parse_servers};
pub use probe::{ProbeResult, probe_servers};
