mod presets;
mod probe;

pub use presets::{Entry, defaults, parse_servers};
pub use probe::{probe_fastest, probe_one};
