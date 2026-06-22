//! Tuning constants shared by client and server. See PLAN.md "Tuning constants".

/// Default UDP port the server binds to.
pub const DEFAULT_PORT: u16 = 34254;

/// Wire identifier; packets with a different id are dropped.
pub const PROTOCOL_ID: u32 = 0x4D41_5A45; // "MAZE"

// --- world scale (meters) ---
// 2.5 m cells keep the in-game world a sensible size at the finer ~3.5 m/cell
// map resolution, and give tall-wall / narrow-street old-town corridors.
pub const CELL_SIZE: f32 = 2.5;
pub const WALL_HEIGHT: f32 = 3.0;
pub const PLAYER_RADIUS: f32 = 0.3;
pub const EYE_HEIGHT_WALK: f32 = 1.6;
pub const EYE_HEIGHT_CROUCH: f32 = 1.0;

// --- simulation timing ---
pub const TICK_RATE: u8 = 60;
pub const SNAPSHOT_RATE: u8 = 20;
/// Send a snapshot every Nth tick (60 / 20 = 3).
pub const SNAPSHOT_EVERY: u32 = (TICK_RATE as u32) / (SNAPSHOT_RATE as u32);
pub const CLIENT_TIMEOUT_SECS: f32 = 5.0;

// --- movement (m/s) ---
pub const SPEED_CROUCH: f32 = 2.5;
pub const SPEED_WALK: f32 = 5.0;
pub const SPEED_SPRINT: f32 = 8.0;
pub const PITCH_CLAMP_RAD: f32 = 1.4835; // ~85 degrees

// --- camera ---
pub const FOV_DEG: f32 = 75.0;
pub const FOV_SPRINT_KICK_DEG: f32 = 8.0;
pub const Z_NEAR: f32 = 0.1;
pub const Z_FAR: f32 = 200.0;

// --- combat ---
pub const MAX_HP: u8 = 100;
pub const RESPAWN_DELAY_SECS: f32 = 2.0;
pub const DEFAULT_FRAG_LIMIT: u16 = 20;

pub const BLASTER_DAMAGE: u8 = 34;
pub const BLASTER_COOLDOWN_SECS: f32 = 0.25;

pub const ROCKET_DIRECT_DAMAGE: u8 = 100;
pub const ROCKET_SPLASH_MAX: u8 = 60;
pub const ROCKET_SPLASH_RADIUS: f32 = 3.0;
pub const ROCKET_COOLDOWN_SECS: f32 = 0.9;
pub const ROCKET_SPEED: f32 = 25.0;

// --- capacity ---
pub const MAX_PLAYERS: usize = 16;

/// Convert a grid cell to the world-space coordinate of its center (XZ plane).
pub fn cell_center(col: u32, row: u32) -> (f32, f32) {
    (
        col as f32 * CELL_SIZE + CELL_SIZE * 0.5,
        row as f32 * CELL_SIZE + CELL_SIZE * 0.5,
    )
}

/// Movement stance, derived from the button bitmask. Drives speed + eye height.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Stance {
    Crouch = 0,
    Walk = 1,
    Sprint = 2,
}

impl Stance {
    pub fn speed(self) -> f32 {
        match self {
            Stance::Crouch => SPEED_CROUCH,
            Stance::Walk => SPEED_WALK,
            Stance::Sprint => SPEED_SPRINT,
        }
    }

    pub fn eye_height(self) -> f32 {
        match self {
            Stance::Crouch => EYE_HEIGHT_CROUCH,
            _ => EYE_HEIGHT_WALK,
        }
    }

    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(v: u8) -> Stance {
        match v {
            0 => Stance::Crouch,
            2 => Stance::Sprint,
            _ => Stance::Walk,
        }
    }
}
