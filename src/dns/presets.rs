use std::net::IpAddr;

#[derive(Debug, Clone, Copy)]
pub struct DnsPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub ipv4: &'static [&'static str],
    pub ipv6: &'static [&'static str],
}

impl DnsPreset {
    pub fn addresses(self) -> Vec<IpAddr> {
        self.ipv4
            .iter()
            .chain(self.ipv6.iter())
            .filter_map(|address| address.parse().ok())
            .collect()
    }
}

pub const PRESETS: [DnsPreset; 4] = [
    DnsPreset {
        id: "cloudflare",
        name: "Cloudflare",
        category: "FAST & PRIVATE",
        description: "Fast public resolver with privacy focus",
        ipv4: &["1.1.1.1", "1.0.0.1"],
        ipv6: &["2606:4700:4700::1111", "2606:4700:4700::1001"],
    },
    DnsPreset {
        id: "google",
        name: "Google DNS",
        category: "GLOBAL",
        description: "Reliable worldwide anycast network",
        ipv4: &["8.8.8.8", "8.8.4.4"],
        ipv6: &["2001:4860:4860::8888", "2001:4860:4860::8844"],
    },
    DnsPreset {
        id: "quad9",
        name: "Quad9",
        category: "SECURITY",
        description: "Blocks known malicious domains",
        ipv4: &["9.9.9.9", "149.112.112.112"],
        ipv6: &["2620:fe::fe", "2620:fe::9"],
    },
    DnsPreset {
        id: "adguard",
        name: "AdGuard DNS",
        category: "BLOCKING",
        description: "Blocks ads and common trackers",
        ipv4: &["94.140.14.14", "94.140.15.15"],
        ipv6: &["2a10:50c0::ad1:ff", "2a10:50c0::ad2:ff"],
    },
];

pub fn parse_servers(primary: &str, secondary: &str) -> Result<Vec<IpAddr>, String> {
    let addresses: Vec<_> = [primary.trim(), secondary.trim()]
        .into_iter()
        .filter(|value| !value.is_empty())
        .map(|value| {
            value
                .parse::<IpAddr>()
                .map_err(|_| format!("{value} is not a valid IPv4 or IPv6 address"))
        })
        .collect::<Result<_, _>>()?;

    if addresses.is_empty() {
        return Err("Enter at least one DNS server address".to_owned());
    }

    Ok(addresses)
}
