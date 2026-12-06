use serde::{Deserialize, Serialize};

pub const STATE_FLOATS: usize = 64;
pub const DEFAULT_RACE_LAPS: u32 = 5;
pub const MIN_RACE_LAPS: u32 = 1;
pub const MAX_RACE_LAPS: u32 = 10;
pub const RACE_COUNTDOWN_MS: u32 = 5_000;

fn default_race_laps() -> u32 {
    DEFAULT_RACE_LAPS
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomMode {
    /// Free driving: garage-bay spawns, no ready/countdown/standings.
    #[default]
    Free,
    /// Ready-up race with a countdown and shared standings.
    Race,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Join {
        room: String,
        #[serde(default)]
        password: String,
        name: String,
        car: String,
        track: String,
        #[serde(default)]
        mode: RoomMode,
        #[serde(default = "default_race_laps")]
        laps: u32,
    },
    State {
        seq: u64,
        tick: u64,
        state: Vec<f32>,
    },
    Ready {
        ready: bool,
    },
    RaceProgress {
        race_id: u64,
        lap: u32,
        sector: u32,
        progress: f32,
        distance_m: f32,
        started: bool,
        finished: bool,
        #[serde(default)]
        finish_time: Option<f64>,
        #[serde(default)]
        best_lap_time: Option<f64>,
    },
    RaceQuitVote {
        race_id: u64,
        vote: bool,
    },
    Ping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RacePhase {
    Lobby,
    Countdown,
    Running,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaceFinishReason {
    Finished,
    Quit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub id: u16,
    pub slot: usize,
    pub name: String,
    pub ready: bool,
    pub spectating: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateInfo {
    pub player_id: u16,
    pub seq: u64,
    pub tick: u64,
    pub state: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceProgressInfo {
    pub player_id: u16,
    pub lap: u32,
    pub sector: u32,
    pub progress: f32,
    pub distance_m: f32,
    pub started: bool,
    pub finished: bool,
    pub finish_time: Option<f64>,
    pub best_lap_time: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceSnapshot {
    pub phase: RacePhase,
    pub race_id: u64,
    pub countdown_ms: u32,
    pub progress: Vec<RaceProgressInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Welcome {
        player_id: u16,
        slot: usize,
        room: String,
        car: String,
        track: String,
        mode: RoomMode,
        laps: u32,
        max_players: usize,
        players: Vec<PlayerInfo>,
        states: Vec<StateInfo>,
        race: RaceSnapshot,
    },
    Roster {
        players: Vec<PlayerInfo>,
    },
    State {
        player_id: u16,
        seq: u64,
        tick: u64,
        state: Vec<f32>,
    },
    RaceStart {
        race_id: u64,
        laps: u32,
        countdown_ms: u32,
    },
    RaceProgress {
        race_id: u64,
        progress: RaceProgressInfo,
    },
    RaceQuitVote {
        player_id: u16,
        votes: u32,
        total: u32,
    },
    RaceFinished {
        race_id: u64,
        reason: RaceFinishReason,
        progress: Vec<RaceProgressInfo>,
    },
    PlayerLeft {
        player_id: u16,
    },
    Error {
        message: String,
    },
    Pong,
}

impl ClientMessage {
    pub fn parse(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| format!("invalid message: {error}"))
    }
}

pub fn valid_state(state: &[f32]) -> bool {
    state.len() == STATE_FLOATS && state.iter().all(|value| value.is_finite())
}

pub fn valid_laps(laps: u32) -> bool {
    (MIN_RACE_LAPS..=MAX_RACE_LAPS).contains(&laps)
}

fn non_negative_finite(value: Option<f64>) -> bool {
    match value {
        Some(value) => value.is_finite() && value >= 0.0,
        None => true,
    }
}

pub fn valid_race_progress(progress: &RaceProgressInfo) -> bool {
    progress.lap >= 1
        && progress.sector >= 1
        && progress.progress.is_finite()
        && (0.0..=1.0).contains(&progress.progress)
        && progress.distance_m.is_finite()
        && progress.distance_m >= 0.0
        && non_negative_finite(progress.finish_time)
        && non_negative_finite(progress.best_lap_time)
        && (!progress.finished || progress.finish_time.is_some())
}
