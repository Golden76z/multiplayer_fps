//! Maze Wars authoritative server (scaffold).
//!
//! Milestone 1: binds a UDP socket, runs the fixed-rate tick loop, and answers
//! Connect/Ping so a client can prove end-to-end UDP. The real simulation
//! (movement, combat, snapshots, AI) lands in later milestones — see PLAN.md.

use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use clap::Parser;
use shared::config;
use shared::proto::{ClientMsg, Header, ServerMsg};
use shared::wire;

#[derive(Parser, Debug)]
#[command(name = "maze-server", about = "Maze Wars UDP server")]
struct Args {
    /// Port to bind (binds 0.0.0.0 so same-machine + LAN clients both reach it).
    #[arg(long, default_value_t = config::DEFAULT_PORT)]
    port: u16,
    /// Starting level (1..=3).
    #[arg(long, default_value_t = 1)]
    level: u8,
    /// Frags required to win a match.
    #[arg(long, default_value_t = config::DEFAULT_FRAG_LIMIT)]
    frags: u16,
    /// Number of AI bots to spawn (bonus; not yet implemented).
    #[arg(long, default_value_t = 0)]
    bots: u32,
}

struct Conn {
    id: u16,
    name: String,
    last_seen: Instant,
    send_seq: u16,
}

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args = Args::parse();

    let addr = format!("0.0.0.0:{}", args.port);
    let socket = UdpSocket::bind(&addr)?;
    socket.set_nonblocking(true)?;
    log::info!(
        "server listening on {addr} (level {}, frag limit {}, {} bots requested)",
        args.level,
        args.frags,
        args.bots
    );

    let tick = Duration::from_secs_f32(1.0 / config::TICK_RATE as f32);
    let mut conns: HashMap<SocketAddr, Conn> = HashMap::new();
    let mut next_id: u16 = 1;
    let mut buf = [0u8; 2048];

    loop {
        let frame_start = Instant::now();

        // Drain all pending datagrams this tick.
        loop {
            match socket.recv_from(&mut buf) {
                Ok((n, from)) => {
                    if let Err(e) = handle_packet(
                        &socket,
                        &mut conns,
                        &mut next_id,
                        from,
                        &buf[..n],
                        &args,
                    ) {
                        log::debug!("packet from {from} dropped: {e}");
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => {
                    log::warn!("recv error: {e}");
                    break;
                }
            }
        }

        // Drop timed-out connections.
        let now = Instant::now();
        conns.retain(|addr, c| {
            let alive = now.duration_since(c.last_seen).as_secs_f32() < config::CLIENT_TIMEOUT_SECS;
            if !alive {
                log::info!("player {} ({}) at {addr} timed out", c.id, c.name);
            }
            alive
        });

        // TODO(milestone 5+): step simulation and broadcast snapshots here.

        if let Some(rem) = tick.checked_sub(frame_start.elapsed()) {
            std::thread::sleep(rem);
        }
    }
}

fn handle_packet(
    socket: &UdpSocket,
    conns: &mut HashMap<SocketAddr, Conn>,
    next_id: &mut u16,
    from: SocketAddr,
    bytes: &[u8],
    args: &Args,
) -> anyhow::Result<()> {
    let (header, msg) = wire::decode_client(bytes)?;
    if header.protocol_id != config::PROTOCOL_ID {
        anyhow::bail!("bad protocol id");
    }

    match msg {
        ClientMsg::Connect { name } => {
            if !conns.contains_key(&from) {
                if conns.len() >= config::MAX_PLAYERS {
                    reply(socket, conns, from, ServerMsg::Rejected {
                        reason: "server full".into(),
                    })?;
                    return Ok(());
                }
                let id = *next_id;
                *next_id = next_id.wrapping_add(1);
                conns.insert(
                    from,
                    Conn {
                        id,
                        name: name.clone(),
                        last_seen: Instant::now(),
                        send_seq: 0,
                    },
                );
                log::info!("player {id} ({name}) connected from {from}");
            }
            let player_id = conns[&from].id;
            reply(socket, conns, from, ServerMsg::Accepted {
                player_id,
                tick_rate: config::TICK_RATE,
                frag_limit: args.frags,
            })?;
        }
        ClientMsg::Ping { t_ms } => {
            touch(conns, from);
            reply(socket, conns, from, ServerMsg::Pong { t_ms })?;
        }
        ClientMsg::Input { .. } | ClientMsg::VoteLevel { .. } => {
            touch(conns, from);
            // Applied once the simulation exists (milestone 5+).
        }
        ClientMsg::Disconnect => {
            if let Some(c) = conns.remove(&from) {
                log::info!("player {} ({}) disconnected", c.id, c.name);
            }
        }
    }
    Ok(())
}

fn touch(conns: &mut HashMap<SocketAddr, Conn>, from: SocketAddr) {
    if let Some(c) = conns.get_mut(&from) {
        c.last_seen = Instant::now();
    }
}

fn reply(
    socket: &UdpSocket,
    conns: &mut HashMap<SocketAddr, Conn>,
    to: SocketAddr,
    msg: ServerMsg,
) -> anyhow::Result<()> {
    let seq = conns.get_mut(&to).map(|c| {
        let s = c.send_seq;
        c.send_seq = c.send_seq.wrapping_add(1);
        s
    }).unwrap_or(0);
    let header = Header::new(seq, 0, 0);
    let bytes = wire::encode_server(&header, &msg)?;
    socket.send_to(&bytes, to)?;
    Ok(())
}
