use std::net::IpAddr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub dns1: String,
    pub dns2: String,
}

impl Entry {
    fn new(name: &str, dns1: &str, dns2: &str) -> Self {
        Self {
            name: name.to_owned(),
            dns1: dns1.to_owned(),
            dns2: dns2.to_owned(),
        }
    }

    pub fn addresses(&self) -> Vec<IpAddr> {
        [&self.dns1, &self.dns2]
            .into_iter()
            .filter_map(|value| value.trim().parse().ok())
            .collect()
    }
}

pub fn defaults() -> Vec<Entry> {
    vec![
        Entry::new("Cloudflare", "1.1.1.1", "1.0.0.1"),
        Entry::new("Google DNS", "8.8.8.8", "8.8.4.4"),
        Entry::new("阿里 DNS", "223.5.5.5", "223.6.6.6"),
        Entry::new("腾讯 DNSPod", "119.29.29.29", "182.254.116.116"),
        Entry::new("114 DNS", "114.114.114.114", "114.114.115.115"),
        Entry::new("Quad9", "9.9.9.9", "149.112.112.112"),
        Entry::new("AdGuard DNS", "94.140.14.14", "94.140.15.15"),
        Entry::new("OpenDNS", "208.67.222.222", "208.67.220.220"),
        Entry::new(
            "Cloudflare (IPv6)",
            "2606:4700:4700::1111",
            "2606:4700:4700::1001",
        ),
        Entry::new(
            "Google (IPv6)",
            "2001:4860:4860::8888",
            "2001:4860:4860::8844",
        ),
    ]
}

/// 解析一或两个 DNS 地址（IPv4 / IPv6 均可），空值被忽略。
pub fn parse_servers(primary: &str, secondary: &str) -> Result<Vec<IpAddr>, String> {
    let values: Vec<&str> = [primary.trim(), secondary.trim()]
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect();
    if values.is_empty() {
        return Err("请至少填写一个 DNS 服务器地址。".to_owned());
    }
    values
        .into_iter()
        .map(|value| {
            value
                .parse::<IpAddr>()
                .map_err(|_| format!("“{value}”不是有效的 IP 地址。"))
        })
        .collect()
}
