use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::broadcast;

use crate::protocol::{
    valid_laps, valid_race_progress, valid_state, PlayerInfo, RaceFinishReason, RacePhase,
    RaceProgressInfo, RaceSnapshot, RoomMode, ServerMessage, StateInfo, MAX_RACE_LAPS,
    MIN_RACE_LAPS, RACE_COUNTDOWN_MS,
};

const BROADCAST_CAPACITY: usize = 64;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const READY_INTERVAL: Duration = Duration::from_millis(250);
const VOTE_INTERVAL: Duration = Duration::from_millis(250);

pub struct Hub {
    rooms: Mutex<HashMap<String, Room>>,
    next_player_id: AtomicU16,
    max_players: usize,
}

struct Room {
    password: Option<String>,
    car: String,
    track: String,
    laps: u32,
    mode: RoomMode,
    players: HashMap<u16, Player>,
    race: Race,
    tx: broadcast::Sender<Arc<String>>,
}

struct Player {
    slot: usize,
    name: String,
    seq: u64,
    tick: u64,
    state: Vec<f32>,
    ready: bool,
    spectating: bool,
    last_progress_at: Option<Instant>,
    last_ready_at: Option<Instant>,
    last_vote_at: Option<Instant>,
}

struct Race {
    phase: RacePhase,
    race_id: u64,
    progress: HashMap<u16, RaceProgressInfo>,
    quit_votes: HashSet<u16>,
}

impl Race {
    fn new() -> Self {
        Self {
            phase: RacePhase::Lobby,
            race_id: 0,
            progress: HashMap::new(),
            quit_votes: HashSet::new(),
        }
    }
}

pub struct JoinRequest {
    pub room: String,
    pub password: String,
    pub name: String,
    pub car: String,
    pub track: String,
    pub mode: RoomMode,
    pub laps: u32,
}

pub struct JoinResult {
    pub player_id: u16,
    pub slot: usize,
    pub receiver: broadcast::Receiver<Arc<String>>,
    pub welcome: ServerMessage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinError {
    InvalidRoom,
    InvalidName,
    InvalidAsset,
    RoomFull,
    WrongPassword,
    AssetMismatch,
}

impl fmt::Display for JoinError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidRoom => "invalid room code",
            Self::InvalidName => "invalid player name",
            Self::InvalidAsset => "invalid car or track",
            Self::RoomFull => "room is full",
            Self::WrongPassword => "wrong room password",
            Self::AssetMismatch => "room is using a different car or track",
        })
    }
}

impl Hub {
    pub fn new(max_players: usize) -> Self {
        Self {
            rooms: Mutex::new(HashMap::new()),
            next_player_id: AtomicU16::new(1),
            max_players: max_players.clamp(2, 10),
        }
    }

    pub fn join(&self, request: JoinRequest) -> Result<JoinResult, JoinError> {
        let room_code = normalize_room(&request.room)?;
        let name = normalize_name(&request.name)?;
        let car = normalize_asset(&request.car)?;
        let track = normalize_asset(&request.track)?;
        let password = normalize_password(&request.password);
        let laps = if valid_laps(request.laps) {
            request.laps
        } else {
            request.laps.clamp(MIN_RACE_LAPS, MAX_RACE_LAPS)
        };

        let mut rooms = self.rooms.lock().expect("room lock poisoned");
        if !rooms.contains_key(&room_code) {
            let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
            rooms.insert(
                room_code.clone(),
                Room {
                    password: password.clone(),
                    car: car.clone(),
                    track: track.clone(),
                    laps,
                    mode: request.mode,
                    players: HashMap::new(),
                    race: Race::new(),
                    tx,
                },
            );
        }
        let room = rooms.get_mut(&room_code).expect("room was just inserted");

        if room.password.is_some() && room.password.as_deref() != password.as_deref() {
            return Err(JoinError::WrongPassword);
        }
        if room.car != car || room.track != track {
            return Err(JoinError::AssetMismatch);
        }
        if room.players.len() >= self.max_players {
            return Err(JoinError::RoomFull);
        }
        let slot = (0..self.max_players)
            .find(|slot| !room.players.values().any(|player| player.slot == *slot))
            .ok_or(JoinError::RoomFull)?;
        let mut player_id = self.next_player_id.fetch_add(1, Ordering::Relaxed);
        if player_id == 0 {
            player_id = self.next_player_id.fetch_add(1, Ordering::Relaxed);
        }

        let spectating = room.mode == RoomMode::Race
            && matches!(room.race.phase, RacePhase::Countdown | RacePhase::Running);
        room.players.insert(
            player_id,
            Player {
                slot,
                name,
                seq: 0,
                tick: 0,
                state: Vec::new(),
                ready: false,
                spectating,
                last_progress_at: None,
                last_ready_at: None,
                last_vote_at: None,
            },
        );

        let players = room.player_list();
        let states = room.state_list();
        let race = room.race_snapshot();
        let laps = room.laps;
        let mode = room.mode;
        let receiver = room.tx.subscribe();
        let welcome = ServerMessage::Welcome {
            player_id,
            slot,
            room: room_code,
            car: room.car.clone(),
            track: room.track.clone(),
            mode,
            laps,
            max_players: self.max_players,
            players: players.clone(),
            states,
            race,
        };
        broadcast_message(&room.tx, &ServerMessage::Roster { players });

        Ok(JoinResult {
            player_id,
            slot,
            receiver,
            welcome,
        })
    }

    pub fn update_state(
        &self,
        room_code: &str,
        player_id: u16,
        seq: u64,
        tick: u64,
        state: Vec<f32>,
    ) -> bool {
        if !valid_state(&state) {
            return false;
        }
        let mut rooms = self.rooms.lock().expect("room lock poisoned");
        let Some(room) = rooms.get_mut(room_code) else {
            return false;
        };
        let Some(player) = room.players.get_mut(&player_id) else {
            return false;
        };
        if seq <= player.seq {
            return false;
        }
        player.seq = seq;
        player.tick = tick;
        player.state.clone_from(&state);
        broadcast_message(
            &room.tx,
            &ServerMessage::State {
                player_id,
                seq,
                tick,
                state,
            },
        );
        true
    }

    pub fn set_ready(&self, room_code: &str, player_id: u16) -> bool {
        self.set_ready_at(room_code, player_id, Instant::now())
    }

    fn set_ready_at(&self, room_code: &str, player_id: u16, now: Instant) -> bool {
        let mut rooms = self.rooms.lock().expect("room lock poisoned");
        let Some(room) = rooms.get_mut(room_code) else {
            return false;
        };
        if room.mode == RoomMode::Free {
            return false;
        }
        let active = matches!(room.race.phase, RacePhase::Countdown | RacePhase::Running);
        {
            let Some(player) = room.players.get_mut(&player_id) else {
                return false;
            };
            // The start is locked once a race is active: no player, racer or
            // spectator, may toggle ready during countdown or running.
            if active {
                return false;
            }
            if !allow_action(&mut player.last_ready_at, now, READY_INTERVAL) {
                return false;
            }
            player.ready = !player.ready;
        }
        broadcast_message(
            &room.tx,
            &ServerMessage::Roster {
                players: room.player_list(),
            },
        );
        if matches!(room.race.phase, RacePhase::Lobby | RacePhase::Finished) && room.can_start() {
            room.start_race();
        }
        true
    }

    pub fn race_progress(
        &self,
        room_code: &str,
        player_id: u16,
        race_id: u64,
        progress: RaceProgressInfo,
    ) -> bool {
        self.race_progress_at(room_code, player_id, race_id, progress, Instant::now())
    }

    fn race_progress_at(
        &self,
        room_code: &str,
        player_id: u16,
        race_id: u64,
        mut progress: RaceProgressInfo,
        now: Instant,
    ) -> bool {
        if !valid_race_progress(&progress) {
            return false;
        }
        let mut rooms = self.rooms.lock().expect("room lock poisoned");
        let Some(room) = rooms.get_mut(room_code) else {
            return false;
        };
        if room.mode == RoomMode::Free {
            return false;
        }
        if !matches!(room.race.phase, RacePhase::Countdown | RacePhase::Running) {
            return false;
        }
        if room.race.race_id != race_id {
            return false;
        }
        {
            let Some(player) = room.players.get_mut(&player_id) else {
                return false;
            };
            if player.spectating {
                return false;
            }
            if !allow_action(&mut player.last_progress_at, now, PROGRESS_INTERVAL) {
                return false;
            }
        }
        progress.player_id = player_id;
        room.race.progress.insert(player_id, progress.clone());
        broadcast_message(&room.tx, &ServerMessage::RaceProgress { race_id, progress });
        if room.all_racers_finished() {
            room.finish_race(RaceFinishReason::Finished);
        }
        true
    }

    pub fn race_quit_vote(&self, room_code: &str, player_id: u16, race_id: u64) -> bool {
        self.race_quit_vote_at(room_code, player_id, race_id, Instant::now())
    }

    fn race_quit_vote_at(
        &self,
        room_code: &str,
        player_id: u16,
        race_id: u64,
        now: Instant,
    ) -> bool {
        let mut rooms = self.rooms.lock().expect("room lock poisoned");
        let Some(room) = rooms.get_mut(room_code) else {
            return false;
        };
        if room.mode == RoomMode::Free {
            return false;
        }
        if !matches!(room.race.phase, RacePhase::Countdown | RacePhase::Running) {
            return false;
        }
        if room.race.race_id != race_id {
            return false;
        }
        {
            let Some(player) = room.players.get_mut(&player_id) else {
                return false;
            };
            if player.spectating {
                return false;
            }
            if !allow_action(&mut player.last_vote_at, now, VOTE_INTERVAL) {
                return false;
            }
        }
        if !room.race.quit_votes.remove(&player_id) {
            room.race.quit_votes.insert(player_id);
        }
        let total = room.racing_count();
        let votes = room.race.quit_votes.len() as u32;
        broadcast_message(
            &room.tx,
            &ServerMessage::RaceQuitVote {
                player_id,
                votes,
                total,
            },
        );
        if votes * 2 > total {
            room.finish_race(RaceFinishReason::Quit);
        }
        true
    }

    pub fn leave(&self, room_code: &str, player_id: u16) {
        let mut rooms = self.rooms.lock().expect("room lock poisoned");
        let Some(room) = rooms.get_mut(room_code) else {
            return;
        };
        let active = matches!(room.race.phase, RacePhase::Countdown | RacePhase::Running);
        if room.players.remove(&player_id).is_none() {
            return;
        }
        if room.players.is_empty() {
            rooms.remove(room_code);
            return;
        }
        if active {
            room.race.progress.remove(&player_id);
            room.race.quit_votes.remove(&player_id);
        }
        let players = room.player_list();
        broadcast_message(
            &room.tx,
            &ServerMessage::Roster {
                players: players.clone(),
            },
        );
        broadcast_message(&room.tx, &ServerMessage::PlayerLeft { player_id });
        if active {
            if !room.players.values().any(|player| !player.spectating) {
                room.finish_race(RaceFinishReason::Quit);
            } else if room.all_racers_finished() {
                room.finish_race(RaceFinishReason::Finished);
            }
        }
    }
}

impl Room {
    fn player_list(&self) -> Vec<PlayerInfo> {
        let mut players = self
            .players
            .iter()
            .map(|(id, player)| PlayerInfo {
                id: *id,
                slot: player.slot,
                name: player.name.clone(),
                ready: player.ready,
                spectating: player.spectating,
            })
            .collect::<Vec<_>>();
        players.sort_by_key(|player| player.slot);
        players
    }

    fn state_list(&self) -> Vec<StateInfo> {
        self.players
            .iter()
            .filter(|(_, player)| !player.state.is_empty())
            .map(|(id, player)| StateInfo {
                player_id: *id,
                seq: player.seq,
                tick: player.tick,
                state: player.state.clone(),
            })
            .collect()
    }

    fn race_snapshot(&self) -> RaceSnapshot {
        RaceSnapshot {
            phase: self.race.phase,
            race_id: self.race.race_id,
            countdown_ms: RACE_COUNTDOWN_MS,
            progress: self.race_progress_list(),
        }
    }

    fn race_progress_list(&self) -> Vec<RaceProgressInfo> {
        let mut progress = self.race.progress.values().cloned().collect::<Vec<_>>();
        progress.sort_by_key(|entry| entry.player_id);
        progress
    }

    fn racing_count(&self) -> u32 {
        self.players
            .values()
            .filter(|player| !player.spectating)
            .count() as u32
    }

    fn can_start(&self) -> bool {
        let racers = self
            .players
            .values()
            .filter(|player| !player.spectating)
            .collect::<Vec<_>>();
        racers.len() >= 2 && racers.iter().all(|player| player.ready)
    }

    fn all_racers_finished(&self) -> bool {
        let mut racers = 0;
        for (id, player) in &self.players {
            if player.spectating {
                continue;
            }
            racers += 1;
            if !self
                .race
                .progress
                .get(id)
                .is_some_and(|progress| progress.finished)
            {
                return false;
            }
        }
        racers > 0
    }

    fn start_race(&mut self) {
        self.race.race_id = self.race.race_id.wrapping_add(1);
        self.race.phase = RacePhase::Running;
        self.race.progress.clear();
        self.race.quit_votes.clear();
        broadcast_message(
            &self.tx,
            &ServerMessage::RaceStart {
                race_id: self.race.race_id,
                laps: self.laps,
                countdown_ms: RACE_COUNTDOWN_MS,
            },
        );
    }

    fn finish_race(&mut self, reason: RaceFinishReason) {
        if !matches!(self.race.phase, RacePhase::Countdown | RacePhase::Running) {
            return;
        }
        self.race.phase = RacePhase::Finished;
        let progress = self.race_progress_list();
        broadcast_message(
            &self.tx,
            &ServerMessage::RaceFinished {
                race_id: self.race.race_id,
                reason,
                progress,
            },
        );
        for player in self.players.values_mut() {
            player.ready = false;
            player.spectating = false;
        }
        self.race.quit_votes.clear();
        broadcast_message(
            &self.tx,
            &ServerMessage::Roster {
                players: self.player_list(),
            },
        );
    }
}

fn allow_action(last: &mut Option<Instant>, now: Instant, interval: Duration) -> bool {
    if let Some(previous) = *last {
        if now.saturating_duration_since(previous) < interval {
            return false;
        }
    }
    *last = Some(now);
    true
}

fn broadcast_message(sender: &broadcast::Sender<Arc<String>>, message: &ServerMessage) {
    if let Ok(text) = serde_json::to_string(message) {
        let _ = sender.send(Arc::new(text));
    }
}

fn normalize_room(value: &str) -> Result<String, JoinError> {
    let room = value.trim().to_ascii_uppercase();
    if room.is_empty()
        || room.len() > 32
        || !room
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
    {
        return Err(JoinError::InvalidRoom);
    }
    Ok(room)
}

fn normalize_name(value: &str) -> Result<String, JoinError> {
    let name = value.trim();
    if name.is_empty() {
        return Err(JoinError::InvalidName);
    }
    Ok(name.chars().take(24).collect())
}

fn normalize_asset(value: &str) -> Result<String, JoinError> {
    let asset = value.trim();
    if asset.is_empty() || asset.len() > 128 {
        return Err(JoinError::InvalidAsset);
    }
    Ok(asset.to_string())
}

fn normalize_password(value: &str) -> Option<String> {
    let password = value.trim();
    if password.is_empty() {
        None
    } else {
        Some(password.chars().take(64).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::DEFAULT_RACE_LAPS;

    fn parse_message(text: &str) -> ServerMessage {
        serde_json::from_str(text).unwrap()
    }

    fn request(room: &str, password: &str, name: &str) -> JoinRequest {
        request_mode_laps(room, password, name, RoomMode::Race, DEFAULT_RACE_LAPS)
    }

    fn request_laps(room: &str, password: &str, name: &str, laps: u32) -> JoinRequest {
        request_mode_laps(room, password, name, RoomMode::Race, laps)
    }

    fn request_mode(room: &str, password: &str, name: &str, mode: RoomMode) -> JoinRequest {
        request_mode_laps(room, password, name, mode, DEFAULT_RACE_LAPS)
    }

    fn request_mode_laps(
        room: &str,
        password: &str,
        name: &str,
        mode: RoomMode,
        laps: u32,
    ) -> JoinRequest {
        JoinRequest {
            room: room.to_string(),
            password: password.to_string(),
            name: name.to_string(),
            car: "mazda-rx7".to_string(),
            track: "skidpad05".to_string(),
            mode,
            laps,
        }
    }

    fn progress(lap: u32, sector: u32, value: f32, finished: bool) -> RaceProgressInfo {
        RaceProgressInfo {
            player_id: 0,
            lap,
            sector,
            progress: value,
            distance_m: value * 1000.0,
            started: true,
            finished,
            finish_time: if finished { Some(10.0) } else { None },
            best_lap_time: None,
        }
    }

    fn drain(receiver: &mut broadcast::Receiver<Arc<String>>) -> Vec<ServerMessage> {
        let mut messages = Vec::new();
        loop {
            match receiver.try_recv() {
                Ok(text) => messages.push(parse_message(&text)),
                Err(broadcast::error::TryRecvError::Empty) => break,
                Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                Err(broadcast::error::TryRecvError::Closed) => break,
            }
        }
        messages
    }

    fn race_phase(hub: &Hub, room: &str) -> RacePhase {
        hub.rooms.lock().unwrap().get(room).unwrap().race.phase
    }

    fn room_mode(hub: &Hub, room: &str) -> RoomMode {
        hub.rooms.lock().unwrap().get(room).unwrap().mode
    }

    fn current_race_id(hub: &Hub, room: &str) -> u64 {
        hub.rooms.lock().unwrap().get(room).unwrap().race.race_id
    }

    fn player_ready(hub: &Hub, room: &str, player_id: u16) -> bool {
        hub.rooms
            .lock()
            .unwrap()
            .get(room)
            .unwrap()
            .players
            .get(&player_id)
            .unwrap()
            .ready
    }

    fn start_two_at(hub: &Hub, room: &str, first: u16, second: u16, now: Instant) -> u64 {
        assert!(hub.set_ready_at(room, first, now));
        assert_eq!(race_phase(hub, room), RacePhase::Lobby);
        assert!(hub.set_ready_at(room, second, now));
        assert_eq!(race_phase(hub, room), RacePhase::Running);
        current_race_id(hub, room)
    }

    #[test]
    fn joins_assign_slots_and_reject_bad_passwords() {
        let hub = Hub::new(4);
        let first = hub.join(request("abc123", "secret", "One")).unwrap();
        assert_eq!(first.slot, 0);
        assert!(matches!(
            hub.join(request("ABC123", "wrong", "Two")),
            Err(JoinError::WrongPassword)
        ));
        let second = hub.join(request("abc123", "secret", "Two")).unwrap();
        assert_eq!(second.slot, 1);
    }

    #[test]
    fn room_assets_are_fixed_by_the_first_join() {
        let hub = Hub::new(4);
        hub.join(request("ROOM", "", "One")).unwrap();
        let mut mismatch = request("ROOM", "", "Two");
        mismatch.car = "sc-deckard-conejo".to_string();
        assert!(matches!(hub.join(mismatch), Err(JoinError::AssetMismatch)));
    }

    #[test]
    fn room_capacity_is_enforced() {
        let hub = Hub::new(2);
        hub.join(request("ROOM", "", "One")).unwrap();
        hub.join(request("ROOM", "", "Two")).unwrap();
        assert!(matches!(
            hub.join(request("ROOM", "", "Three")),
            Err(JoinError::RoomFull)
        ));
    }

    #[test]
    fn laps_come_from_the_first_join_clamped_or_defaulted() {
        let hub = Hub::new(4);
        let first = hub.join(request_laps("ROOM", "", "One", 50)).unwrap();
        assert!(matches!(
            first.welcome,
            ServerMessage::Welcome { laps, .. } if laps == MAX_RACE_LAPS
        ));
        let second = hub.join(request_laps("ROOM", "", "Two", 2)).unwrap();
        assert!(matches!(
            second.welcome,
            ServerMessage::Welcome { laps, .. } if laps == MAX_RACE_LAPS
        ));

        let low = Hub::new(4);
        let joined = low.join(request_laps("LOW", "", "One", 0)).unwrap();
        assert!(matches!(
            joined.welcome,
            ServerMessage::Welcome { laps, .. } if laps == MIN_RACE_LAPS
        ));

        let default = Hub::new(4);
        let joined = default.join(request("DEF", "", "One")).unwrap();
        assert!(matches!(
            joined.welcome,
            ServerMessage::Welcome { laps, .. } if laps == DEFAULT_RACE_LAPS
        ));
    }

    #[tokio::test]
    async fn state_is_relayed_and_stale_sequences_are_ignored() {
        let hub = Hub::new(4);
        let first = hub.join(request("ROOM", "", "One")).unwrap();
        let second = hub.join(request("ROOM", "", "Two")).unwrap();
        let mut first_rx = second.receiver;
        let mut second_rx = first.receiver;

        while !matches!(
            first_rx.try_recv().map(|text| parse_message(&text)),
            Ok(ServerMessage::Roster { .. })
        ) {}
        while !matches!(
            second_rx.try_recv().map(|text| parse_message(&text)),
            Ok(ServerMessage::Roster { .. })
        ) {}
        assert!(hub.update_state("ROOM", first.player_id, 1, 10, vec![1.0; 64]));
        assert!(!hub.update_state("ROOM", first.player_id, 1, 11, vec![2.0; 64]));
        let message = loop {
            let text = second_rx.recv().await.unwrap();
            let message = parse_message(&text);
            if matches!(message, ServerMessage::State { .. }) {
                break message;
            }
        };
        match message {
            ServerMessage::State { player_id, seq, .. } => {
                assert_eq!(player_id, first.player_id);
                assert_eq!(seq, 1);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }

    #[test]
    fn invalid_state_is_rejected() {
        let hub = Hub::new(4);
        let joined = hub.join(request("ROOM", "", "One")).unwrap();
        assert!(!hub.update_state("ROOM", joined.player_id, 1, 0, vec![1.0; 63]));
        assert!(!hub.update_state("ROOM", joined.player_id, 1, 0, vec![f32::NAN; 64]));
    }

    #[test]
    fn leaving_removes_empty_rooms() {
        let hub = Hub::new(4);
        let joined = hub.join(request("ROOM", "", "One")).unwrap();
        hub.leave("ROOM", joined.player_id);
        let again = hub.join(request("ROOM", "new", "Two")).unwrap();
        assert_eq!(again.slot, 0);
    }

    #[test]
    fn ready_needs_two_players_and_unanimity_and_locks_start() {
        let hub = Hub::new(4);
        let first = hub.join(request("ROOM", "", "One")).unwrap();
        let second = hub.join(request("ROOM", "", "Two")).unwrap();
        let mut receiver = second.receiver;
        let now = Instant::now();

        assert!(hub.set_ready_at("ROOM", first.player_id, now));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Lobby);
        assert!(!drain(&mut receiver)
            .iter()
            .any(|message| matches!(message, ServerMessage::RaceStart { .. })));

        assert!(hub.set_ready_at("ROOM", second.player_id, now));
        let messages = drain(&mut receiver);
        let start = messages
            .iter()
            .find_map(|message| match message {
                ServerMessage::RaceStart {
                    race_id,
                    laps,
                    countdown_ms,
                } => Some((*race_id, *laps, *countdown_ms)),
                _ => None,
            })
            .expect("race should start once every racer is ready");
        assert_eq!(start.0, 1);
        assert_eq!(start.1, DEFAULT_RACE_LAPS);
        assert_eq!(start.2, RACE_COUNTDOWN_MS);
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Running);

        // Readiness cannot change while a race is active.
        assert!(!hub.set_ready_at("ROOM", first.player_id, now + Duration::from_millis(300)));
        assert!(player_ready(&hub, "ROOM", first.player_id));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Running);
        assert!(!drain(&mut receiver).iter().any(|message| matches!(
            message,
            ServerMessage::RaceStart { .. } | ServerMessage::RaceFinished { .. }
        )));
    }

    #[test]
    fn late_joiner_is_spectator_and_cannot_ready_until_finished() {
        let hub = Hub::new(4);
        let first = hub.join(request("ROOM", "", "One")).unwrap();
        let second = hub.join(request("ROOM", "", "Two")).unwrap();
        let now = Instant::now();
        let race_id = start_two_at(&hub, "ROOM", first.player_id, second.player_id, now);

        let late = hub.join(request("ROOM", "", "Three")).unwrap();
        let late_id = late.player_id;
        match &late.welcome {
            ServerMessage::Welcome { players, race, .. } => {
                let info = players.iter().find(|player| player.id == late_id).unwrap();
                assert!(info.spectating);
                assert!(!info.ready);
                assert_eq!(race.phase, RacePhase::Running);
                assert_eq!(race.race_id, race_id);
            }
            other => panic!("unexpected message: {other:?}"),
        }

        // A spectator cannot ready while the race is active.
        assert!(!hub.set_ready_at("ROOM", late_id, now));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Running);

        let progress_now = now + Duration::from_millis(500);
        assert!(hub.race_progress_at(
            "ROOM",
            first.player_id,
            race_id,
            progress(1, 1, 1.0, true),
            progress_now,
        ));
        assert!(hub.race_progress_at(
            "ROOM",
            second.player_id,
            race_id,
            progress(1, 1, 1.0, true),
            progress_now,
        ));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Finished);

        // Finishing clears spectating so the spectator can ready for the next race.
        assert!(hub.set_ready_at("ROOM", late_id, progress_now + Duration::from_secs(1)));
        assert!(player_ready(&hub, "ROOM", late_id));
    }

    #[test]
    fn race_progress_is_relayed_stamped_and_finishes() {
        let hub = Hub::new(4);
        let first = hub.join(request("ROOM", "", "One")).unwrap();
        let second = hub.join(request("ROOM", "", "Two")).unwrap();
        let mut receiver = second.receiver;
        let now = Instant::now();
        let race_id = start_two_at(&hub, "ROOM", first.player_id, second.player_id, now);
        drain(&mut receiver);

        assert!(hub.race_progress_at(
            "ROOM",
            first.player_id,
            race_id,
            progress(2, 3, 0.4, false),
            now + Duration::from_millis(10),
        ));
        let messages = drain(&mut receiver);
        let relayed = messages
            .iter()
            .find_map(|message| match message {
                ServerMessage::RaceProgress {
                    race_id: id,
                    progress,
                } => Some((*id, progress)),
                _ => None,
            })
            .expect("progress should be relayed");
        assert_eq!(relayed.0, race_id);
        assert_eq!(relayed.1.player_id, first.player_id);
        assert_eq!(relayed.1.lap, 2);
        assert_eq!(relayed.1.sector, 3);
        assert!((relayed.1.progress - 0.4).abs() < f32::EPSILON);

        assert!(hub.race_progress_at(
            "ROOM",
            first.player_id,
            race_id,
            progress(3, 1, 1.0, true),
            now + Duration::from_millis(200),
        ));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Running);

        assert!(hub.race_progress_at(
            "ROOM",
            second.player_id,
            race_id,
            progress(3, 1, 1.0, true),
            now + Duration::from_millis(10),
        ));
        let messages = drain(&mut receiver);
        let finished = messages
            .iter()
            .find_map(|message| match message {
                ServerMessage::RaceFinished {
                    race_id: id,
                    reason,
                    progress,
                } => Some((*id, *reason, progress.clone())),
                _ => None,
            })
            .expect("race should finish when every racer is finished");
        assert_eq!(finished.0, race_id);
        assert_eq!(finished.1, RaceFinishReason::Finished);
        assert_eq!(finished.2.len(), 2);
        assert_eq!(finished.2[0].player_id, first.player_id);
        assert_eq!(finished.2[1].player_id, second.player_id);
        assert!(finished.2.iter().all(|entry| entry.finished));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Finished);
    }

    #[test]
    fn quit_vote_majority_finishes_with_current_progress() {
        let hub = Hub::new(4);
        let first = hub.join(request("ROOM", "", "One")).unwrap();
        let second = hub.join(request("ROOM", "", "Two")).unwrap();
        let mut receiver = second.receiver;
        let now = Instant::now();
        let race_id = start_two_at(&hub, "ROOM", first.player_id, second.player_id, now);
        drain(&mut receiver);

        assert!(hub.race_progress_at(
            "ROOM",
            first.player_id,
            race_id,
            progress(1, 2, 0.25, false),
            now + Duration::from_millis(10),
        ));
        drain(&mut receiver);

        assert!(hub.race_quit_vote_at(
            "ROOM",
            first.player_id,
            race_id,
            now + Duration::from_millis(20),
        ));
        let messages = drain(&mut receiver);
        let vote = messages
            .iter()
            .find_map(|message| match message {
                ServerMessage::RaceQuitVote {
                    player_id,
                    votes,
                    total,
                } => Some((*player_id, *votes, *total)),
                _ => None,
            })
            .expect("quit vote should be broadcast");
        assert_eq!(vote, (first.player_id, 1, 2));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Running);

        assert!(hub.race_quit_vote_at(
            "ROOM",
            second.player_id,
            race_id,
            now + Duration::from_millis(20),
        ));
        let messages = drain(&mut receiver);
        assert!(messages.iter().any(|message| matches!(
            message,
            ServerMessage::RaceQuitVote {
                votes: 2,
                total: 2,
                ..
            }
        )));
        let finished = messages
            .iter()
            .find_map(|message| match message {
                ServerMessage::RaceFinished {
                    reason, progress, ..
                } => Some((*reason, progress.clone())),
                _ => None,
            })
            .expect("quit majority should finish the race");
        assert_eq!(finished.0, RaceFinishReason::Quit);
        assert_eq!(finished.1.len(), 1);
        assert_eq!(finished.1[0].player_id, first.player_id);
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Finished);
    }

    #[test]
    fn rematch_resets_ready_and_increments_race_id() {
        let hub = Hub::new(4);
        let first = hub.join(request("ROOM", "", "One")).unwrap();
        let second = hub.join(request("ROOM", "", "Two")).unwrap();
        let now = Instant::now();
        let first_race = start_two_at(&hub, "ROOM", first.player_id, second.player_id, now);

        assert!(hub.race_progress_at(
            "ROOM",
            first.player_id,
            first_race,
            progress(1, 1, 1.0, true),
            now + Duration::from_millis(10),
        ));
        assert!(hub.race_progress_at(
            "ROOM",
            second.player_id,
            first_race,
            progress(1, 1, 1.0, true),
            now + Duration::from_millis(10),
        ));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Finished);
        assert!(!player_ready(&hub, "ROOM", first.player_id));
        assert!(!player_ready(&hub, "ROOM", second.player_id));

        let next = now + Duration::from_secs(1);
        assert!(hub.set_ready_at("ROOM", first.player_id, next));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Finished);
        assert!(hub.set_ready_at("ROOM", second.player_id, next));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Running);
        assert_eq!(current_race_id(&hub, "ROOM"), first_race + 1);
    }

    #[test]
    fn leaving_during_race_drops_racer_and_removes_empty_room() {
        let hub = Hub::new(4);
        let first = hub.join(request("ROOM", "", "One")).unwrap();
        let second = hub.join(request("ROOM", "", "Two")).unwrap();
        let mut receiver = second.receiver;
        let now = Instant::now();
        let race_id = start_two_at(&hub, "ROOM", first.player_id, second.player_id, now);
        drain(&mut receiver);

        hub.leave("ROOM", first.player_id);
        let messages = drain(&mut receiver);
        let roster = messages
            .iter()
            .find_map(|message| match message {
                ServerMessage::Roster { players } => Some(players.clone()),
                _ => None,
            })
            .expect("roster should be broadcast");
        assert_eq!(roster.len(), 1);
        assert_eq!(roster[0].id, second.player_id);
        assert!(messages.iter().any(
            |message| matches!(message, ServerMessage::PlayerLeft { player_id } if *player_id == first.player_id)
        ));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Running);

        // The remaining racer finishing ends the race without the departed DNF.
        assert!(hub.race_progress_at(
            "ROOM",
            second.player_id,
            race_id,
            progress(1, 1, 1.0, true),
            now + Duration::from_millis(500),
        ));
        let messages = drain(&mut receiver);
        let finished = messages
            .iter()
            .find_map(|message| match message {
                ServerMessage::RaceFinished { progress, .. } => Some(progress.clone()),
                _ => None,
            })
            .expect("remaining finished racer should end the race");
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].player_id, second.player_id);

        hub.leave("ROOM", second.player_id);
        let again = hub.join(request("ROOM", "new", "Three")).unwrap();
        assert_eq!(again.slot, 0);
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Lobby);
    }

    #[test]
    fn welcome_snapshot_shows_current_race_progress() {
        let hub = Hub::new(4);
        let first = hub.join(request("ROOM", "", "One")).unwrap();
        let second = hub.join(request("ROOM", "", "Two")).unwrap();
        let now = Instant::now();
        let race_id = start_two_at(&hub, "ROOM", first.player_id, second.player_id, now);
        assert!(hub.race_progress_at(
            "ROOM",
            first.player_id,
            race_id,
            progress(2, 4, 0.6, false),
            now + Duration::from_millis(10),
        ));

        let late = hub.join(request("ROOM", "", "Three")).unwrap();
        let late_id = late.player_id;
        match late.welcome {
            ServerMessage::Welcome {
                laps,
                players,
                race,
                ..
            } => {
                assert_eq!(laps, DEFAULT_RACE_LAPS);
                assert_eq!(race.phase, RacePhase::Running);
                assert_eq!(race.race_id, race_id);
                assert_eq!(race.countdown_ms, RACE_COUNTDOWN_MS);
                assert_eq!(race.progress.len(), 1);
                assert_eq!(race.progress[0].player_id, first.player_id);
                assert!((race.progress[0].progress - 0.6).abs() < f32::EPSILON);
                let info = players.iter().find(|player| player.id == late_id).unwrap();
                assert!(info.spectating);
                assert!(!info.ready);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }

    #[test]
    fn race_progress_rejects_stale_malformed_and_rate_limited_updates() {
        let hub = Hub::new(4);
        let first = hub.join(request("ROOM", "", "One")).unwrap();
        let second = hub.join(request("ROOM", "", "Two")).unwrap();
        let now = Instant::now();
        let race_id = start_two_at(&hub, "ROOM", first.player_id, second.player_id, now);
        let at = now + Duration::from_millis(10);

        assert!(hub.race_progress_at(
            "ROOM",
            first.player_id,
            race_id,
            progress(1, 1, 0.1, false),
            at,
        ));
        assert!(!hub.race_progress_at(
            "ROOM",
            first.player_id,
            race_id,
            progress(1, 1, 0.2, false),
            at + Duration::from_millis(50),
        ));
        assert!(hub.race_progress_at(
            "ROOM",
            first.player_id,
            race_id,
            progress(1, 1, 0.2, false),
            at + Duration::from_millis(100),
        ));

        let safe = at + Duration::from_secs(1);
        assert!(!hub.race_progress_at(
            "ROOM",
            first.player_id,
            race_id + 1,
            progress(1, 1, 0.3, false),
            safe,
        ));
        let mut nan = progress(1, 1, 0.3, false);
        nan.progress = f32::NAN;
        assert!(!hub.race_progress_at("ROOM", first.player_id, race_id, nan, safe));
        let mut infinite = progress(1, 1, 0.3, false);
        infinite.distance_m = f32::INFINITY;
        assert!(!hub.race_progress_at("ROOM", first.player_id, race_id, infinite, safe,));
        assert!(!hub.race_progress_at(
            "ROOM",
            first.player_id,
            race_id,
            progress(0, 1, 0.3, false),
            safe,
        ));

        let late = hub.join(request("ROOM", "", "Three")).unwrap();
        assert!(!hub.race_progress_at(
            "ROOM",
            late.player_id,
            race_id,
            progress(1, 1, 0.3, false),
            safe,
        ));
    }

    #[test]
    fn ready_and_quit_vote_are_rate_limited_and_toggle() {
        let hub = Hub::new(4);
        let first = hub.join(request("ROOM", "", "One")).unwrap();
        let now = Instant::now();

        assert!(hub.set_ready_at("ROOM", first.player_id, now));
        assert!(player_ready(&hub, "ROOM", first.player_id));
        assert!(!hub.set_ready_at("ROOM", first.player_id, now + Duration::from_millis(100)));
        assert!(player_ready(&hub, "ROOM", first.player_id));
        assert!(hub.set_ready_at("ROOM", first.player_id, now + Duration::from_millis(250)));
        assert!(!player_ready(&hub, "ROOM", first.player_id));

        let second = hub.join(request("ROOM", "", "Two")).unwrap();
        let start = now + Duration::from_secs(1);
        let race_id = start_two_at(&hub, "ROOM", first.player_id, second.player_id, start);

        let vote_at = start + Duration::from_secs(1);
        assert!(hub.race_quit_vote_at("ROOM", first.player_id, race_id, vote_at));
        assert!(!hub.race_quit_vote_at(
            "ROOM",
            first.player_id,
            race_id,
            vote_at + Duration::from_millis(100)
        ));
        assert!(hub.race_quit_vote_at(
            "ROOM",
            first.player_id,
            race_id,
            vote_at + Duration::from_millis(250)
        ));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Running);
    }

    #[test]
    fn room_mode_is_fixed_by_first_join_and_welcome_carries_it() {
        let hub = Hub::new(4);

        let first = hub
            .join(request_mode("FREE", "", "One", RoomMode::Free))
            .unwrap();
        match &first.welcome {
            ServerMessage::Welcome { mode, .. } => assert_eq!(*mode, RoomMode::Free),
            other => panic!("unexpected message: {other:?}"),
        }
        // Later joins use the room's mode, ignoring the joiner's request.
        let second = hub
            .join(request_mode("FREE", "", "Two", RoomMode::Race))
            .unwrap();
        match &second.welcome {
            ServerMessage::Welcome { mode, .. } => assert_eq!(*mode, RoomMode::Free),
            other => panic!("unexpected message: {other:?}"),
        }
        assert_eq!(room_mode(&hub, "FREE"), RoomMode::Free);

        let first = hub
            .join(request_mode("RACE", "", "One", RoomMode::Race))
            .unwrap();
        match &first.welcome {
            ServerMessage::Welcome { mode, .. } => assert_eq!(*mode, RoomMode::Race),
            other => panic!("unexpected message: {other:?}"),
        }
        let second = hub
            .join(request_mode("RACE", "", "Two", RoomMode::Free))
            .unwrap();
        match &second.welcome {
            ServerMessage::Welcome { mode, .. } => assert_eq!(*mode, RoomMode::Race),
            other => panic!("unexpected message: {other:?}"),
        }
        assert_eq!(room_mode(&hub, "RACE"), RoomMode::Race);
    }

    #[test]
    fn free_mode_ignores_ready_and_race_messages_and_never_starts() {
        let hub = Hub::new(4);
        let first = hub
            .join(request_mode("ROOM", "", "One", RoomMode::Free))
            .unwrap();
        let second = hub
            .join(request_mode("ROOM", "", "Two", RoomMode::Free))
            .unwrap();
        let now = Instant::now();

        assert!(!hub.set_ready_at("ROOM", first.player_id, now));
        assert!(!player_ready(&hub, "ROOM", first.player_id));
        assert!(!hub.set_ready_at("ROOM", second.player_id, now));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Lobby);
        assert_eq!(current_race_id(&hub, "ROOM"), 0);

        assert!(!hub.race_progress_at("ROOM", first.player_id, 0, progress(1, 1, 0.5, false), now,));
        assert!(!hub.race_quit_vote_at("ROOM", first.player_id, 0, now));
        assert_eq!(race_phase(&hub, "ROOM"), RacePhase::Lobby);

        // Free-drive late joiners are not race spectators.
        let late = hub
            .join(request_mode("ROOM", "", "Three", RoomMode::Race))
            .unwrap();
        match &late.welcome {
            ServerMessage::Welcome {
                mode,
                players,
                race,
                ..
            } => {
                assert_eq!(*mode, RoomMode::Free);
                assert_eq!(race.phase, RacePhase::Lobby);
                let info = players
                    .iter()
                    .find(|player| player.id == late.player_id)
                    .unwrap();
                assert!(!info.spectating);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }
}
