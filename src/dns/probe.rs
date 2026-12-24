use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use super::Entry;

static QUERY_ID: AtomicU16 = AtomicU16::new(0x4a31);

/// 并行测试全部条目的首选 DNS，返回 (最快条目序号, 毫秒)。
pub fn probe_fastest(entries: &[Entry]) -> Option<(usize, u128)> {
    let tasks: Vec<(usize, IpAddr)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            entry
                .addresses()
                .into_iter()
                .next()
                .map(|addr| (index, addr))
        })
        .collect();

    let measurements: Vec<(usize, Option<u128>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = tasks
            .into_iter()
            .map(|(index, addr)| scope.spawn(move || (index, probe_one(addr))))
            .collect();
        workers
            .into_iter()
            .filter_map(|worker| worker.join().ok())
            .collect()
    });

    measurements
        .into_iter()
        .filter_map(|(index, elapsed)| elapsed.map(|ms| (index, ms)))
        .min_by_key(|&(_, ms)| ms)
}

pub fn probe_one(server: IpAddr) -> Option<u128> {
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
    let tx_id = QUERY_ID.fetch_add(1, Ordering::Relaxed);
    // 混入原子递增的 tx_id 与时间戳，避免并行测速在 Windows 粗粒度时钟下生成重复子域名。
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let request = dns_query(&format!("dj{tx_id:04x}{nonce:x}.example.com"), tx_id);
    let started = Instant::now();
    socket.send_to(&request, destination).ok()?;

    let mut response = [0_u8; 512];
    let (length, from) = socket.recv_from(&mut response).ok()?;
    if from != destination {
        return None;
    }
    if length < 12
        || response[0..2] != request[0..2]
        || response[2] & 0x80 == 0
        || !matches!(response[3] & 0x0f, 0 | 3)
    {
        return None;
    }

    Some(started.elapsed().as_millis().max(1))
}

fn dns_query(domain: &str, tx_id: u16) -> Vec<u8> {
    let [hi, lo] = tx_id.to_be_bytes();
    let mut query = vec![
        hi, lo, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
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
