use std::fmt::Write as _;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::Entry;

static QUERY_ID: AtomicU16 = AtomicU16::new(0x4a31);

const PROBE_TIMEOUT: Duration = Duration::from_millis(1400);
const POLL_SLICE: Duration = Duration::from_millis(50);

struct Pending {
    entry_index: usize,
    tx_id: u16,
    destination: SocketAddr,
    sent_at: Instant,
    done: bool,
}

/// 并行测试全部条目的首选 DNS，返回 (最快条目序号, 毫秒)。
///
/// 按 IPv4 / IPv6 最多各复用 1 个 UDP 套接字，并在收到首个有效应答后动态收紧等待截止时间，
/// 避免单台超时服务器拖满 1.4 秒，也避免为每个条目派生独立线程。
pub fn probe_fastest(entries: &[Entry]) -> Option<(usize, u128)> {
    let mut v4 = Vec::new();
    let mut v6 = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(addr) = entry.addresses().into_iter().next() {
            if addr.is_ipv4() {
                v4.push((index, addr));
            } else {
                v6.push((index, addr));
            }
        }
    }

    if v4.is_empty() && v6.is_empty() {
        return None;
    }

    let best_us = AtomicU64::new(u64::MAX);
    let (r4, r6) = match (v4.is_empty(), v6.is_empty()) {
        (false, true) => (probe_family(&v4, false, &best_us), None),
        (true, false) => (None, probe_family(&v6, true, &best_us)),
        (false, false) => std::thread::scope(|scope| {
            let v6_handle = std::thread::Builder::new()
                .stack_size(64 * 1024)
                .spawn_scoped(scope, || probe_family(&v6, true, &best_us));
            let r4 = probe_family(&v4, false, &best_us);
            let r6 = v6_handle
                .ok()
                .and_then(|handle| handle.join().ok())
                .flatten();
            (r4, r6)
        }),
        (true, true) => (None, None),
    };

    match (r4, r6) {
        (Some(a), Some(b)) => Some(if a.1 <= b.1 { a } else { b }),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn probe_family(
    targets: &[(usize, IpAddr)],
    ipv6: bool,
    best_us: &AtomicU64,
) -> Option<(usize, u128)> {
    let bind_address = if ipv6 { "[::]:0" } else { "0.0.0.0:0" };
    let socket = UdpSocket::bind(bind_address).ok()?;
    socket.set_write_timeout(Some(PROBE_TIMEOUT)).ok()?;

    let mut pending = Vec::with_capacity(targets.len());
    let mut last_sent = Instant::now();
    for &(entry_index, server) in targets {
        let destination = SocketAddr::new(server, 53);
        let tx_id = QUERY_ID.fetch_add(1, Ordering::Relaxed);
        let (request, len) = build_probe_packet(tx_id);
        let sent_at = Instant::now();
        if socket.send_to(&request[..len], destination).is_ok() {
            last_sent = sent_at;
            pending.push(Pending {
                entry_index,
                tx_id,
                destination,
                sent_at,
                done: false,
            });
        }
    }

    if pending.is_empty() {
        return None;
    }

    let hard_deadline = last_sent + PROBE_TIMEOUT;
    let mut remaining_count = pending.len();
    let mut local_best: Option<(usize, u64)> = None;
    let mut response = [0_u8; 512];

    while remaining_count > 0 {
        let now = Instant::now();
        let current_best_us = best_us.load(Ordering::Relaxed);
        // 若已有最快结果，则任何在 last_sent + current_best + 2ms 后才到达的应答都不可能更优。
        let effective_deadline = if current_best_us < u64::MAX {
            let smart = last_sent + Duration::from_micros(current_best_us.saturating_add(2_000));
            hard_deadline.min(smart)
        } else {
            hard_deadline
        };

        let Some(remaining) = effective_deadline.checked_duration_since(now) else {
            break;
        };
        let slice = remaining.min(POLL_SLICE).max(Duration::from_millis(1));
        if socket.set_read_timeout(Some(slice)).is_err() {
            break;
        }

        let Ok((length, from)) = socket.recv_from(&mut response) else {
            continue;
        };
        if !is_valid_dns_reply(&response[..length]) {
            continue;
        }
        let reply_id = u16::from_be_bytes([response[0], response[1]]);
        if let Some(item) = pending
            .iter_mut()
            .find(|item| !item.done && item.tx_id == reply_id && item.destination == from)
        {
            item.done = true;
            remaining_count -= 1;
            let elapsed_us = u64::try_from(item.sent_at.elapsed().as_micros()).unwrap_or(u64::MAX);
            best_us.fetch_min(elapsed_us, Ordering::Relaxed);
            if local_best.is_none_or(|(_, best)| elapsed_us < best) {
                local_best = Some((item.entry_index, elapsed_us));
            }
        }
    }

    local_best.map(|(index, us)| (index, u128::from(us / 1_000).max(1)))
}

pub fn probe_one(server: IpAddr) -> Option<u128> {
    let bind_address = if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(bind_address).ok()?;
    socket.set_read_timeout(Some(PROBE_TIMEOUT)).ok()?;
    socket.set_write_timeout(Some(PROBE_TIMEOUT)).ok()?;

    let destination = SocketAddr::new(server, 53);
    let tx_id = QUERY_ID.fetch_add(1, Ordering::Relaxed);
    let (request, len) = build_probe_packet(tx_id);
    let started = Instant::now();
    socket.send_to(&request[..len], destination).ok()?;

    let mut response = [0_u8; 512];
    let (length, from) = socket.recv_from(&mut response).ok()?;
    if from != destination
        || !is_valid_dns_reply(&response[..length])
        || response[0..2] != request[0..2]
    {
        return None;
    }

    Some(started.elapsed().as_millis().max(1))
}

fn is_valid_dns_reply(packet: &[u8]) -> bool {
    packet.len() >= 12 && packet[2] & 0x80 != 0 && matches!(packet[3] & 0x0f, 0 | 3)
}

/// 在栈上构造随机子域名 DNS A 查询报文，避免每次探测产生堆分配。
fn build_probe_packet(tx_id: u16) -> ([u8; 96], usize) {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let mut label = StackBuf::<40>::new();
    let _ = write!(label, "dj{tx_id:04x}{nonce:x}");
    dns_query_packet(&[label.as_bytes(), b"example", b"com"], tx_id)
}

fn dns_query_packet(labels: &[&[u8]], tx_id: u16) -> ([u8; 96], usize) {
    let [hi, lo] = tx_id.to_be_bytes();
    let mut query = [0_u8; 96];
    query[..12].copy_from_slice(&[
        hi, lo, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ]);
    let mut pos = 12;
    for label in labels {
        if let Ok(length) = u8::try_from(label.len())
            && pos + 1 + label.len() + 5 <= query.len()
        {
            query[pos] = length;
            pos += 1;
            query[pos..pos + label.len()].copy_from_slice(label);
            pos += label.len();
        }
    }
    query[pos..pos + 5].copy_from_slice(&[0, 0, 1, 0, 1]);
    (query, pos + 5)
}

struct StackBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> StackBuf<N> {
    const fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl<const N: usize> std::fmt::Write for StackBuf<N> {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let bytes = text.as_bytes();
        let copy_len = bytes.len().min(N - self.len);
        self.buf[self.len..self.len + copy_len].copy_from_slice(&bytes[..copy_len]);
        self.len += copy_len;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::build_probe_packet;

    #[test]
    fn stack_dns_packet_has_valid_header_and_question() {
        let (packet, len) = build_probe_packet(0x1234);
        assert!(len > 28 && len <= packet.len());
        assert_eq!(&packet[0..2], &[0x12, 0x34]);
        assert_eq!(&packet[2..6], &[0x01, 0x00, 0x00, 0x01]);
        assert_eq!(&packet[len - 5..len], &[0, 0, 1, 0, 1]);
    }
}
