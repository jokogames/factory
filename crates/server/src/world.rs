//! World instance state and server-side game rules (no network I/O).

use std::collections::HashMap;
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use factory_shared::ids::{PlayerId, PlayerSecret, SessionId, WorldId};
use factory_shared::protocol::{Monument, PlayerSnapshot, WorldInfo};
use factory_shared::rng::{Rng, hash_seed};
use factory_shared::{Pos, spawn};
use serde::{Deserialize, Serialize};

const SAVE_VERSION: u32 = 1;
/// Max tolerated speed (units/s) before correction.
pub const MAX_SPEED: f32 = 40.0;
pub const DEFAULT_WORLD_RADIUS: f32 = 50_000.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerRecord {
    pub id: PlayerId,
    pub name: String,
    pub spawn: Pos,
    pub last_pos: Pos,
    pub monument_seed: u64,
    pub created_at: u64,
}

impl PlayerRecord {
    pub fn monument(&self) -> Monument {
        Monument {
            owner: self.id,
            owner_name: self.name.clone(),
            pos: self.spawn,
            seed: self.monument_seed,
            created_at: self.created_at,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct WorldSave {
    version: u32,
    info: WorldInfo,
    players: Vec<PlayerRecord>,
}

pub struct Session {
    pub id: PlayerId,
    pub name: String,
    pub pos: Pos,
    pub heading: f32,
    last_update: Instant,
}

pub struct JoinResult {
    pub session: SessionId,
    pub player: PlayerId,
    pub pos: Pos,
    pub first_visit: bool,
    /// Monument created by this arrival, to broadcast to others.
    pub new_monument: Option<Monument>,
    /// Previous session of the same player to close (duplicate connection).
    pub replaced: Option<SessionId>,
}

pub struct World {
    pub info: WorldInfo,
    players: HashMap<PlayerId, PlayerRecord>,
    sessions: HashMap<SessionId, Session>,
    next_session: SessionId,
    rng: Rng,
    pub dirty: bool,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn entropy() -> u64 {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let stack = &t as *const _ as usize as u64;
    hash_seed(&[t as u64, (t >> 64) as u64, stack, std::process::id() as u64])
}

impl World {
    pub fn new(name: &str) -> Self {
        let e = entropy();
        Self {
            info: WorldInfo {
                id: WorldId(hash_seed(&[e, 1])),
                name: name.to_string(),
                seed: hash_seed(&[e, 2]),
                radius: DEFAULT_WORLD_RADIUS,
            },
            players: HashMap::new(),
            sessions: HashMap::new(),
            next_session: 1,
            rng: Rng::new(e),
            dirty: true,
        }
    }

    pub fn load_or_new(path: Option<&Path>, name: &str) -> Self {
        if let Some(path) = path
            && let Ok(bytes) = std::fs::read(path)
        {
            match postcard::from_bytes::<WorldSave>(&bytes) {
                Ok(save) if save.version == SAVE_VERSION => {
                    log::info!("World loaded from {} ({} known players)", path.display(), save.players.len());
                    let mut w = Self::new(name);
                    w.info = save.info;
                    w.players = save.players.into_iter().map(|p| (p.id, p)).collect();
                    w.dirty = false;
                    return w;
                }
                _ => log::warn!("Unreadable save {}, starting a new world", path.display()),
            }
        }
        let w = Self::new(name);
        log::info!("New world \"{}\" id={:016x} seed={:016x}", w.info.name, w.info.id.0, w.info.seed);
        w
    }

    pub fn save(&mut self, path: &Path) -> std::io::Result<()> {
        let save = WorldSave {
            version: SAVE_VERSION,
            info: self.info.clone(),
            players: self.players.values().cloned().collect(),
        };
        let bytes = postcard::to_stdvec(&save).map_err(std::io::Error::other)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, path)?;
        self.dirty = false;
        Ok(())
    }

    pub fn monuments(&self) -> Vec<Monument> {
        self.players.values().map(|p| p.monument()).collect()
    }

    pub fn online_count(&self) -> usize {
        self.sessions.len()
    }

    pub fn join(&mut self, secret: PlayerSecret, name: &str) -> JoinResult {
        let id = secret.public_id();
        let name = sanitize_name(name, id);
        let replaced = self.sessions.iter().find(|(_, s)| s.id == id).map(|(k, _)| *k);
        if let Some(old) = replaced {
            self.sessions.remove(&old);
        }

        let first_visit = !self.players.contains_key(&id);
        let new_spawn = first_visit.then(|| {
            let online: Vec<Pos> = self.sessions.values().map(|s| s.pos).collect();
            let monuments: Vec<Pos> = self.players.values().map(|p| p.spawn).collect();
            spawn::choose_spawn(&mut self.rng, &online, &monuments, self.info.radius)
        });
        let world_seed = self.info.seed;
        let mut new_monument = None;
        let rec = self.players.entry(id).or_insert_with(|| {
            let spawn = new_spawn.unwrap_or_default();
            log::info!("New player {} ({}): monument at {:?}", name, id.short(), spawn);
            let rec = PlayerRecord {
                id,
                name: name.clone(),
                spawn,
                // Arrive just in front of one's own monument.
                last_pos: [spawn[0], spawn[1] + 13.0],
                monument_seed: hash_seed(&[id.0, world_seed]),
                created_at: now_secs(),
            };
            new_monument = Some(rec.monument());
            rec
        });
        if first_visit {
            self.dirty = true;
        }
        if rec.name != name {
            rec.name = name.clone();
            self.dirty = true;
        }
        let pos = rec.last_pos;

        let session = self.next_session;
        self.next_session = self.next_session.wrapping_add(1).max(1);
        self.sessions.insert(session, Session { id, name, pos, heading: 0.0, last_update: Instant::now() });
        JoinResult { session, player: id, pos, first_visit, new_monument, replaced }
    }

    pub fn leave(&mut self, session: SessionId) {
        if let Some(s) = self.sessions.remove(&session)
            && let Some(rec) = self.players.get_mut(&s.id)
        {
            rec.last_pos = s.pos;
            self.dirty = true;
        }
    }

    pub fn has_session(&self, session: SessionId) -> bool {
        self.sessions.contains_key(&session)
    }

    /// Updates the position; returns `false` if the move was rejected.
    pub fn update_state(&mut self, session: SessionId, pos: Pos, heading: f32) -> bool {
        let radius = self.info.radius;
        let Some(s) = self.sessions.get_mut(&session) else {
            return false;
        };
        if !pos[0].is_finite() || !pos[1].is_finite() {
            return false;
        }
        let dt = s.last_update.elapsed().as_secs_f32();
        let allowed = MAX_SPEED * dt + 8.0;
        let d2 = factory_shared::dist2(s.pos, pos);
        if d2 > allowed * allowed {
            return false;
        }
        let r = (pos[0] * pos[0] + pos[1] * pos[1]).sqrt();
        s.pos = if r > radius { [pos[0] / r * radius, pos[1] / r * radius] } else { pos };
        s.heading = heading;
        s.last_update = Instant::now();
        if let Some(rec) = self.players.get_mut(&s.id) {
            rec.last_pos = s.pos;
            self.dirty = true;
        }
        true
    }

    pub fn session_pos(&self, session: SessionId) -> Option<Pos> {
        self.sessions.get(&session).map(|s| s.pos)
    }

    pub fn snapshot(&self) -> Vec<PlayerSnapshot> {
        self.sessions
            .iter()
            .map(|(sid, s)| PlayerSnapshot {
                session: *sid,
                id: s.id,
                name: s.name.clone(),
                pos: s.pos,
                heading: s.heading,
            })
            .collect()
    }
}

fn sanitize_name(name: &str, id: PlayerId) -> String {
    let n: String = name.chars().filter(|c| !c.is_control()).take(24).collect();
    let n = n.trim().to_string();
    if n.is_empty() { id.default_name() } else { n }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_creates_unique_monument_once() {
        let mut w = World::new("test");
        let a = w.join(PlayerSecret(1), "A");
        assert!(a.first_visit && a.new_monument.is_some());
        w.leave(a.session);
        let a2 = w.join(PlayerSecret(1), "A");
        assert!(!a2.first_visit && a2.new_monument.is_none());
        let b = w.join(PlayerSecret(2), "B");
        assert!(b.first_visit);
        assert_eq!(w.monuments().len(), 2);
    }

    #[test]
    fn save_and_reload() {
        let dir = std::env::temp_dir().join(format!("factory-test-{}", std::process::id()));
        let path = dir.join("w.bin");
        let mut w = World::new("persist");
        w.join(PlayerSecret(9), "Z");
        w.save(&path).unwrap();
        let w2 = World::load_or_new(Some(&path), "x");
        assert_eq!(w2.info.id, w.info.id);
        assert_eq!(w2.monuments(), w.monuments());
        let _ = std::fs::remove_dir_all(dir);
    }
}
