use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub message: String,
}

pub fn probe_servers(servers: &[IpAddr]) -> ProbeResult {
    if servers.is_empty() {
        return ProbeResult {
            message: "No DNS addresses to test".to_owned(),
        };
    }

    let results = std::thread::scope(|scope| {
        let workers: Vec<_> = servers
            .iter()
            .copied()
            .map(|server| scope.spawn(move || probe_one(server)))
            .collect();

        workers
            .into_iter()
            .filter_map(|worker| worker.join().ok().flatten())
            .collect::<Vec<_>>()
    });

    match results.iter().min().copied() {
        Some(fastest_ms) => ProbeResult {
            message: format!("Fastest response: {fastest_ms} ms"),
        },
        None => ProbeResult {
            message: "No DNS server replied".to_owned(),
        },
    }
}

fn probe_one(server: IpAddr) -> Option<u128> {
    let bind_address = if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(bind_address).ok()?;
    socket
        .set_read_timeout(Some(Duration::from_millis(1400)))
        .ok()?;
    socket
        .set_write_timeout(Some(Duration::from_millis(1400)))
        .ok()?;

    let destination = SocketAddr::new(server, 53);
    let request = dns_query("example.com");
    let started = Instant::now();
    socket.send_to(&request, destination).ok()?;

    let mut response = [0_u8; 512];
    let (length, _) = socket.recv_from(&mut response).ok()?;
    if length < 12
        || response[0..2] != request[0..2]
        || response[2] & 0x80 == 0
        || response[3] & 0x0f != 0
    {
        return None;
    }

    Some(started.elapsed().as_millis())
}

fn dns_query(domain: &str) -> Vec<u8> {
    let mut query = vec![
        0x4a, 0x31, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    for label in domain.split('.') {
        if let Ok(length) = u8::try_from(label.len()) {
            query.push(length);
            query.extend_from_slice(label.as_bytes());
        }
    }
    query.extend_from_slice(&[0, 0, 1, 0, 1]);
    query
}
