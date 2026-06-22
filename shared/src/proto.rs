//! UDP wire protocol. Every datagram = `Header` + a `ClientMsg`/`ServerMsg`,
//! encoded with bincode (see `wire`). See PLAN.md "Protocol".

use serde::{Deserialize, Serialize};

// --- input button bitflags (ClientMsg::Input.buttons) ---
pub const BTN_FWD: u8 = 1;
pub const BTN_BACK: u8 = 2;
pub const BTN_LEFT: u8 = 4;
pub const BTN_RIGHT: u8 = 8;
pub const BTN_SHOOT: u8 = 16;
pub const BTN_SPRINT: u8 = 32;
pub const BTN_CROUCH: u8 = 64;

// --- weapon ids (ClientMsg::Input.weapon, PlayerState.weapon) ---
pub const WEAPON_BLASTER: u8 = 0;
pub const WEAPON_ROCKET: u8 = 1;

/// 12-byte header prefixing every packet. Carries the seq/ack reliability data.
#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct Header {
    pub protocol_id: u32,
    pub seq: u16,
    pub ack: u16,
    pub ack_bits: u32,
}

impl Header {
    pub fn new(seq: u16, ack: u16, ack_bits: u32) -> Header {
        Header {
            protocol_id: crate::config::PROTOCOL_ID,
            seq,
            ack,
            ack_bits,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ClientMsg {
    Connect {
        name: String,
    },
    VoteLevel {
        level: u8, // 1 | 2 | 3
    },
    Input {
        input_seq: u32,
        buttons: u8,
        weapon: u8,
        yaw: f32,
        pitch: f32,
        dt: f32,
    },
    Disconnect,
    Ping {
        t_ms: u32,
    },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Lobby,
    Playing,
    MatchOver,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ServerMsg {
    Accepted {
        player_id: u16,
        tick_rate: u8,
        frag_limit: u16,
    },
    Rejected {
        reason: String,
    },
    Lobby {
        players: Vec<(u16, String)>,
        votes: [u8; 3],
    },
    MatchStart {
        map: String,
    },
    Snapshot {
        tick: u32,
        phase: Phase,
        players: Vec<PlayerState>,
        projectiles: Vec<ProjectileState>,
    },
    MatchOver {
        standings: Vec<PlayerState>,
    },
    Event {
        event_seq: u16,
        kind: EventKind,
    },
    Pong {
        t_ms: u32,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: u16,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub hp: u8,
    pub weapon: u8,
    pub stance: u8, // 0 crouch, 1 walk, 2 sprint
    pub frags: u16,
    pub alive: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectileState {
    pub id: u32,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub owner: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum EventKind {
    Joined { id: u16, name: String },
    Left { id: u16 },
    Fired { shooter: u16, weapon: u8 },
    Hit { shooter: u16, victim: u16, dmg: u8 },
    Explosion { pos: [f32; 3] },
    Death { victim: u16, killer: u16 },
    Respawn { id: u16, pos: [f32; 3] },
}
