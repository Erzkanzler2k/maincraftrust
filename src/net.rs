// LAN multiplayer transport: line-delimited JSON over TCP.
// Host listens on a port, accepts peers, tracks their positions and relays edits/chat/mobs.
// Client connects, sends Hello and shares a reader thread feeding a channel.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const DEFAULT_PORT: u16 = 25565;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NetPlayer {
    pub id: u32,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NetMob {
    pub kind: u8,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub health: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum ClientMsg {
    Hello { name: String },
    Move { x: f32, y: f32, z: f32, yaw: f32, pitch: f32 },
    Block { x: i32, y: i32, z: i32, id: u8 },
    Chat { text: String },
    HitMob { idx: u32, dmg: f32 },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum ServerMsg {
    Welcome {
        id: u32,
        seed: u32,
        time: f64,
        dimension: u8,
        spawn: [f32; 3],
        edits: Vec<(i32, i32, i32, u8)>,
        players: Vec<NetPlayer>,
    },
    Joined { id: u32, name: String },
    Left { id: u32 },
    Players { time: f64, dimension: u8, players: Vec<NetPlayer> },
    Block { x: i32, y: i32, z: i32, id: u8 },
    Chat { from: String, text: String },
    Mobs { list: Vec<NetMob> },
}

pub enum HostEvent {
    Join { id: u32, name: String },
    Block { id: u32, x: i32, y: i32, z: i32, bid: u8 },
    Chat { id: u32, text: String },
    HitMob { idx: u32, dmg: f32 },
    Left { id: u32, name: String },
}

pub enum ClientEvent {
    Msg(ServerMsg),
    Disconnected,
}

enum Inbound {
    Msg(u32, ClientMsg),
    Gone(u32),
}

struct Peer {
    id: u32,
    name: String,
    stream: TcpStream,
}

pub struct Host {
    listener: TcpListener,
    pub port: u16,
    pub ip: String,
    peers: Vec<Peer>,
    next_id: u32,
    tx: Sender<Inbound>,
    rx: Receiver<Inbound>,
    players: HashMap<u32, NetPlayer>,
}

fn write_line<T: Serialize>(stream: &mut TcpStream, msg: &T) -> std::io::Result<()> {
    let mut s = serde_json::to_string(msg).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    s.push('\n');
    stream.write_all(s.as_bytes())
}

pub fn local_ip() -> String {
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if ip != "0.0.0.0" {
                    return ip;
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

pub fn local_name() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Player".to_string())
}

fn clean_name(name: &str, fallback: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control()).take(18).collect();
    let t = n.trim();
    if t.is_empty() {
        fallback.to_string()
    } else {
        t.to_string()
    }
}

impl Host {
    /// Bind on `preferred_port`, falling back to the next 10 ports when it is busy.
    pub fn start(preferred_port: u16) -> Result<Host, String> {
        let mut listener = None;
        let mut bound_port = preferred_port;
        if preferred_port == 0 {
            let l = TcpListener::bind(("0.0.0.0", 0)).map_err(|e| format!("bind: {e}"))?;
            bound_port = l.local_addr().map(|a| a.port()).unwrap_or(0);
            listener = Some(l);
        } else {
            for p in preferred_port..preferred_port.saturating_add(10) {
                if let Ok(l) = TcpListener::bind(("0.0.0.0", p)) {
                    bound_port = p;
                    listener = Some(l);
                    break;
                }
            }
        }
        let listener = listener.ok_or_else(|| "no free port for LAN host".to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let (tx, rx) = mpsc::channel();
        Ok(Host {
            listener,
            port: bound_port,
            ip: local_ip(),
            peers: Vec::new(),
            next_id: 1,
            tx,
            rx,
            players: HashMap::new(),
        })
    }

    pub fn player_count(&self) -> usize {
        self.peers.len()
    }

    pub fn player_name(&self, id: u32) -> String {
        self.players.get(&id).map(|p| p.name.clone()).unwrap_or_else(|| format!("Player{}", id))
    }

    pub fn players(&self) -> Vec<NetPlayer> {
        self.players.values().cloned().collect()
    }

    fn spawn_reader(stream: TcpStream, id: u32, tx: Sender<Inbound>) {
        std::thread::spawn(move || {
            let reader = BufReader::new(stream);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        if l.trim().is_empty() {
                            continue;
                        }
                        if let Ok(m) = serde_json::from_str::<ClientMsg>(&l) {
                            if tx.send(Inbound::Msg(id, m)).is_err() {
                                return;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = tx.send(Inbound::Gone(id));
        });
    }

    pub fn poll(&mut self) -> Vec<HostEvent> {
        // accept new peers
        for _ in 0..4 {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nodelay(true);
                    let id = self.next_id;
                    self.next_id = self.next_id.wrapping_add(1).max(1);
                    match stream.try_clone() {
                        Ok(read_stream) => {
                            Self::spawn_reader(read_stream, id, self.tx.clone());
                            self.peers.push(Peer { id, name: String::new(), stream });
                        }
                        Err(_) => {}
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        let mut events = Vec::new();
        while let Ok(inc) = self.rx.try_recv() {
            match inc {
                Inbound::Msg(id, msg) => match msg {
                    ClientMsg::Hello { name } => {
                        let fallback = format!("Player{}", id);
                        let name = clean_name(&name, &fallback);
                        if let Some(p) = self.peers.iter_mut().find(|p| p.id == id) {
                            p.name = name.clone();
                        }
                        self.players.insert(
                            id,
                            NetPlayer { id, name: name.clone(), x: 0.0, y: 80.0, z: 0.0, yaw: 0.0, pitch: 0.0 },
                        );
                        events.push(HostEvent::Join { id, name });
                    }
                    ClientMsg::Move { x, y, z, yaw, pitch } => {
                        if let Some(p) = self.players.get_mut(&id) {
                            // reject non-finite / absurd coordinates from a broken or hostile client
                            if x.is_finite() && y.is_finite() && z.is_finite() && yaw.is_finite() && pitch.is_finite()
                                && x.abs() < 3_000_000.0 && z.abs() < 3_000_000.0
                            {
                                p.x = x;
                                p.y = y;
                                p.z = z;
                                p.yaw = yaw;
                                p.pitch = pitch;
                            }
                        }
                    }
                    ClientMsg::Block { x, y, z, id: bid } => {
                        events.push(HostEvent::Block { id, x, y, z, bid });
                    }
                    ClientMsg::Chat { text } => {
                        let t: String = text.chars().filter(|c| !c.is_control()).take(180).collect();
                        if !t.trim().is_empty() {
                            events.push(HostEvent::Chat { id, text: t });
                        }
                    }
                    ClientMsg::HitMob { idx, dmg } => {
                        events.push(HostEvent::HitMob { idx, dmg: dmg.clamp(0.0, 60.0) });
                    }
                },
                Inbound::Gone(id) => {
                    let name = self
                        .players
                        .remove(&id)
                        .map(|p| p.name)
                        .unwrap_or_else(|| format!("Player{}", id));
                    self.peers.retain(|p| p.id != id);
                    events.push(HostEvent::Left { id, name });
                }
            }
        }
        events
    }

    pub fn send(&mut self, id: u32, msg: &ServerMsg) {
        if let Some(p) = self.peers.iter_mut().find(|p| p.id == id) {
            let _ = write_line(&mut p.stream, msg);
        }
    }

    pub fn broadcast(&mut self, msg: &ServerMsg) {
        for p in self.peers.iter_mut() {
            let _ = write_line(&mut p.stream, msg);
        }
    }

    pub fn broadcast_except(&mut self, except: u32, msg: &ServerMsg) {
        for p in self.peers.iter_mut() {
            if p.id != except {
                let _ = write_line(&mut p.stream, msg);
            }
        }
    }
}

pub struct Client {
    stream: TcpStream,
    rx: Receiver<ClientEvent>,
    pending: Vec<ServerMsg>,
    pub disconnected: bool,
}

impl Client {
    pub fn connect(addr: &str, name: &str) -> Result<Client, String> {
        let addrs: Vec<_> = addr.to_socket_addrs().map_err(|e| format!("bad address: {e}"))?.collect();
        let sa = addrs.first().ok_or_else(|| "bad address".to_string())?;
        let stream = TcpStream::connect_timeout(sa, Duration::from_secs(3)).map_err(|e| format!("connect: {e}"))?;
        let _ = stream.set_nodelay(true);
        let read_stream = stream.try_clone().map_err(|e| e.to_string())?;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(read_stream);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        if l.trim().is_empty() {
                            continue;
                        }
                        if let Ok(m) = serde_json::from_str::<ServerMsg>(&l) {
                            if tx.send(ClientEvent::Msg(m)).is_err() {
                                return;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = tx.send(ClientEvent::Disconnected);
        });
        let mut c = Client { stream, rx, pending: Vec::new(), disconnected: false };
        c.send(&ClientMsg::Hello { name: name.to_string() });
        Ok(c)
    }

    pub fn send(&mut self, msg: &ClientMsg) {
        if write_line(&mut self.stream, msg).is_err() {
            self.disconnected = true;
        }
    }

    /// Wait for the host's Welcome packet (up to `timeout`), keeping any other packets queued.
    pub fn wait_welcome(&mut self, timeout: Duration) -> Result<ServerMsg, String> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("host did not answer".to_string());
            }
            match self.rx.recv_timeout(left) {
                Ok(ClientEvent::Msg(m)) => match m {
                    ServerMsg::Welcome { .. } => return Ok(m),
                    other => self.pending.push(other),
                },
                Ok(ClientEvent::Disconnected) => return Err("disconnected".to_string()),
                Err(_) => return Err("connection timed out".to_string()),
            }
        }
    }

    pub fn poll(&mut self) -> Vec<ClientEvent> {
        let mut out = Vec::new();
        for m in self.pending.drain(..) {
            out.push(ClientEvent::Msg(m));
        }
        while let Ok(e) = self.rx.try_recv() {
            if matches!(e, ClientEvent::Disconnected) {
                self.disconnected = true;
            }
            out.push(e);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_and_client_exchange_hello_move_and_block() {
        let mut host = Host::start(0).expect("host bind");
        let addr = format!("127.0.0.1:{}", host.port);
        let mut client = Client::connect(&addr, "Tester").expect("client connect");
        // host polls until it sees Join, then replies Welcome
        let mut joined = None;
        for _ in 0..100 {
            for ev in host.poll() {
                if let HostEvent::Join { id, name } = ev {
                    joined = Some((id, name));
                }
            }
            if joined.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let (id, name) = joined.expect("join event");
        assert_eq!(name, "Tester");
        assert_eq!(host.player_count(), 1);
        let welcome = ServerMsg::Welcome {
            id,
            seed: 42,
            time: 100.0,
            dimension: 0,
            spawn: [0.0, 80.0, 0.0],
            edits: vec![(1, 2, 3, 4)],
            players: host.players(),
        };
        host.send(id, &welcome);
        let w = client.wait_welcome(Duration::from_secs(2)).expect("welcome");
        match w {
            ServerMsg::Welcome { id: wid, seed, edits, .. } => {
                assert_eq!(wid, id);
                assert_eq!(seed, 42);
                assert_eq!(edits, vec![(1, 2, 3, 4)]);
            }
            _ => panic!("expected welcome"),
        }
        // client -> host block edit
        client.send(&ClientMsg::Block { x: 5, y: 6, z: 7, id: 1 });
        let mut seen_block = None;
        for _ in 0..100 {
            for ev in host.poll() {
                if let HostEvent::Block { id: sid, x, y, z, bid } = ev {
                    seen_block = Some((sid, x, y, z, bid));
                }
            }
            if seen_block.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(seen_block, Some((id, 5, 6, 7, 1)));
        // host -> client move broadcast
        host.broadcast(&ServerMsg::Players {
            time: 123.0,
            dimension: 0,
            players: vec![NetPlayer { id: 0, name: "Host".into(), x: 1.0, y: 2.0, z: 3.0, yaw: 0.0, pitch: 0.0 }],
        });
        let mut got = false;
        for _ in 0..100 {
            for ev in client.poll() {
                if let ClientEvent::Msg(ServerMsg::Players { time, .. }) = ev {
                    assert_eq!(time, 123.0);
                    got = true;
                }
            }
            if got {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(got, "client receives players broadcast");
    }
}
