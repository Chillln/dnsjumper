use std::net::IpAddr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DnsPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub ipv4: &'static [&'static str],
    pub ipv6: &'static [&'static str],
}

impl std::fmt::Display for DnsPreset {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.name)
    }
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
        category: "高速与隐私",
        description: "快速公共解析服务，注重隐私",
        ipv4: &["1.1.1.1", "1.0.0.1"],
        ipv6: &["2606:4700:4700::1111", "2606:4700:4700::1001"],
    },
    DnsPreset {
        id: "google",
        name: "Google DNS",
        category: "全球网络",
        description: "稳定可靠的全球解析网络",
        ipv4: &["8.8.8.8", "8.8.4.4"],
        ipv6: &["2001:4860:4860::8888", "2001:4860:4860::8844"],
    },
    DnsPreset {
        id: "quad9",
        name: "Quad9",
        category: "安全防护",
        description: "拦截已知的恶意域名",
        ipv4: &["9.9.9.9", "149.112.112.112"],
        ipv6: &["2620:fe::fe", "2620:fe::9"],
    },
    DnsPreset {
        id: "adguard",
        name: "AdGuard DNS",
        category: "广告拦截",
        description: "拦截广告与常见跟踪域名",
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
                .map_err(|_| format!("{value} 不是有效的 IPv4 或 IPv6 地址"))
        })
        .collect::<Result<_, _>>()?;

    if addresses.is_empty() {
        return Err("请至少填写一个 DNS 服务器地址。".to_owned());
    }

    Ok(addresses)
}
