use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const PROTO_MAGIC: &[u8; 4] = b"GGSP";
const PROTO_VERSION: u8 = 1;

#[derive(Debug, Clone)]
struct PeerEntry {
    tag: String,
    name: String,
    public_addr: SocketAddr,
    lan_addr: String,
    last_seen: Instant,
}

#[derive(Debug, Default)]
struct RelayState {
    peers: HashMap<String, PeerEntry>,
}

impl RelayState {
    fn sweep_stale(&mut self) {
        let now = Instant::now();
        self.peers
            .retain(|_, p| now.saturating_duration_since(p.last_seen) <= Duration::from_secs(45));
    }

    fn handle_datagram(&mut self, buf: &[u8], src: SocketAddr) -> Vec<(SocketAddr, Vec<u8>)> {
        let mut replies = Vec::new();
        if buf.len() < 6 || &buf[0..4] != PROTO_MAGIC || buf[4] != PROTO_VERSION {
            return replies;
        }
        let kind = buf[5];
        let mut pos = 6usize;

        match kind {
            // 0x10 ServerRegister
            0x10 => {
                let (Some(tag), Some(name), Some(lan_addr)) = (
                    read_len_str(buf, &mut pos),
                    read_len_str(buf, &mut pos),
                    read_len_str(buf, &mut pos),
                ) else {
                    return replies;
                };
                if pos + 8 > buf.len() || tag.trim().is_empty() {
                    return replies;
                }
                let ts_ms = u64::from_le_bytes(buf[pos..pos + 8].try_into().unwrap_or([0; 8]));
                let key = tag.trim().to_lowercase();
                self.peers.insert(
                    key,
                    PeerEntry {
                        tag: tag.trim().to_string(),
                        name: name.trim().to_string(),
                        public_addr: src,
                        lan_addr,
                        last_seen: Instant::now(),
                    },
                );
                replies.push((src, encode_register_ack(&src.to_string(), ts_ms)));
            }
            // 0x12 ServerResolve
            0x12 => {
                let (Some(requester_tag), Some(target_tag)) = (
                    read_len_str(buf, &mut pos),
                    read_len_str(buf, &mut pos),
                ) else {
                    return replies;
                };
                let target_key = target_tag.trim().to_lowercase();
                let req_key = requester_tag.trim().to_lowercase();
                let req_entry = self.peers.get(&req_key).cloned();
                if let Some(target) = self.peers.get(&target_key) {
                    if target.last_seen.elapsed() <= Duration::from_secs(45) {
                        replies.push((
                            src,
                            encode_peer_info(
                                &target.tag,
                                &target.name,
                                &target.public_addr.to_string(),
                                &target.lan_addr,
                            ),
                        ));
                        let (rname, rlan) = req_entry
                            .as_ref()
                            .map(|r| (r.name.as_str(), r.lan_addr.as_str()))
                            .unwrap_or((requester_tag.trim(), ""));
                        replies.push((
                            target.public_addr,
                            encode_punch_notify(
                                requester_tag.trim(),
                                rname,
                                &src.to_string(),
                                rlan,
                            ),
                        ));
                    }
                }
            }
            // 0x15 ServerRelaySend -> 0x16 ServerRelayRecv
            0x15 => {
                let (Some(from_tag), Some(target_tag)) = (
                    read_len_str(buf, &mut pos),
                    read_len_str(buf, &mut pos),
                ) else {
                    return replies;
                };
                if pos + 2 > buf.len() {
                    return replies;
                }
                let plen = u16::from_le_bytes([buf[pos], buf[pos + 1]]) as usize;
                pos += 2;
                if pos + plen > buf.len() {
                    return replies;
                }
                let payload = &buf[pos..pos + plen];
                if let Some(target) = self.peers.get(&target_tag.trim().to_lowercase()) {
                    if target.last_seen.elapsed() <= Duration::from_secs(45) {
                        replies.push((target.public_addr, encode_relay_recv(&from_tag, payload)));
                    }
                }
            }
            _ => {}
        }
        replies
    }
}

fn push_len_str(out: &mut Vec<u8>, s: &str, max_bytes: usize) {
    let bytes = s.as_bytes();
    let mut end = bytes.len().min(max_bytes);
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let slice = &bytes[..end];
    out.extend_from_slice(&(slice.len() as u16).to_le_bytes());
    out.extend_from_slice(slice);
}

fn read_len_str(buf: &[u8], pos: &mut usize) -> Option<String> {
    if *pos + 2 > buf.len() {
        return None;
    }
    let len = u16::from_le_bytes([buf[*pos], buf[*pos + 1]]) as usize;
    *pos += 2;
    if *pos + len > buf.len() {
        return None;
    }
    let s = String::from_utf8_lossy(&buf[*pos..*pos + len]).into_owned();
    *pos += len;
    Some(s)
}

fn encode_register_ack(public_addr: &str, ts_ms: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    out.extend_from_slice(PROTO_MAGIC);
    out.push(PROTO_VERSION);
    out.push(0x11);
    push_len_str(&mut out, public_addr, 64);
    out.extend_from_slice(&ts_ms.to_le_bytes());
    out
}

fn encode_peer_info(target_tag: &str, name: &str, public_addr: &str, lan_addr: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(96);
    out.extend_from_slice(PROTO_MAGIC);
    out.push(PROTO_VERSION);
    out.push(0x13);
    push_len_str(&mut out, target_tag, 64);
    push_len_str(&mut out, name, 64);
    push_len_str(&mut out, public_addr, 64);
    push_len_str(&mut out, lan_addr, 64);
    out
}

fn encode_punch_notify(from_tag: &str, from_name: &str, public_addr: &str, lan_addr: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(96);
    out.extend_from_slice(PROTO_MAGIC);
    out.push(PROTO_VERSION);
    out.push(0x14);
    push_len_str(&mut out, from_tag, 64);
    push_len_str(&mut out, from_name, 64);
    push_len_str(&mut out, public_addr, 64);
    push_len_str(&mut out, lan_addr, 64);
    out
}

fn encode_relay_recv(from_tag: &str, payload: &[u8]) -> Vec<u8> {
    let len = payload.len().min(2048);
    let mut out = Vec::with_capacity(16 + len);
    out.extend_from_slice(PROTO_MAGIC);
    out.push(PROTO_VERSION);
    out.push(0x16);
    push_len_str(&mut out, from_tag, 64);
    out.extend_from_slice(&(len as u16).to_le_bytes());
    out.extend_from_slice(&payload[..len]);
    out
}

fn main() {
    let port: u16 = std::env::var("SPEAKE_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(47891);
    let bind_addr = format!("0.0.0.0:{port}");
    let sock = UdpSocket::bind(&bind_addr).expect("Failed to bind Speake signaling/relay UDP port");
    let _ = sock.set_read_timeout(Some(Duration::from_secs(5)));

    println!("GG-OPT Speake Signaling & Relay Server listening on UDP {bind_addr}");

    let mut state = RelayState::default();
    let mut buf = [0u8; 4096];
    let mut last_sweep = Instant::now();

    loop {
        if last_sweep.elapsed() >= Duration::from_secs(15) {
            state.sweep_stale();
            last_sweep = Instant::now();
        }
        if let Ok((n, src)) = sock.recv_from(&mut buf) {
            for (dst, pkt) in state.handle_datagram(&buf[..n], src) {
                let _ = sock.send_to(&pkt, dst);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_register(tag: &str, name: &str, lan: &str, ts: u64) -> Vec<u8> {
        let mut out = vec![b'G', b'G', b'S', b'P', 1, 0x10];
        push_len_str(&mut out, tag, 64);
        push_len_str(&mut out, name, 64);
        push_len_str(&mut out, lan, 64);
        out.extend_from_slice(&ts.to_le_bytes());
        out
    }

    fn make_resolve(req: &str, target: &str) -> Vec<u8> {
        let mut out = vec![b'G', b'G', b'S', b'P', 1, 0x12];
        push_len_str(&mut out, req, 64);
        push_len_str(&mut out, target, 64);
        out
    }

    fn make_relay_send(from: &str, target: &str, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![b'G', b'G', b'S', b'P', 1, 0x15];
        push_len_str(&mut out, from, 64);
        push_len_str(&mut out, target, 64);
        out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn register_resolve_and_relay_work() {
        let mut st = RelayState::default();
        let addr_a: SocketAddr = "200.1.1.10:51000".parse().unwrap();
        let addr_b: SocketAddr = "189.2.2.20:52000".parse().unwrap();

        let ack_a = st.handle_datagram(&make_register("Bruno#4821", "Bruno", "192.168.1.10:47890", 99), addr_a);
        assert_eq!(ack_a.len(), 1);
        assert_eq!(ack_a[0].0, addr_a);
        assert_eq!(ack_a[0].1[5], 0x11);

        let ack_b = st.handle_datagram(&make_register("Gabriel#7392", "Gabriel", "192.168.0.15:47890", 100), addr_b);
        assert_eq!(ack_b.len(), 1);
        assert_eq!(ack_b[0].0, addr_b);

        // Resolve triggers ServerPeerInfo to A + ServerPunchNotify to B
        let res = st.handle_datagram(&make_resolve("Bruno#4821", "gabriel#7392"), addr_a);
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].0, addr_a);
        assert_eq!(res[0].1[5], 0x13);
        assert_eq!(res[1].0, addr_b);
        assert_eq!(res[1].1[5], 0x14);

        // Relay forwards inner payload from A -> B as 0x16 ServerRelayRecv
        let rel = st.handle_datagram(&make_relay_send("Bruno#4821", "Gabriel#7392", b"GGSP_TEST"), addr_a);
        assert_eq!(rel.len(), 1);
        assert_eq!(rel[0].0, addr_b);
        assert_eq!(rel[0].1[5], 0x16);
    }
}
