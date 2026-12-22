//! File gpu-fifo (Valkey) : le seul point d'entrée du plugin vers la file qui partage un GPU
//! entre plusieurs services (whisper, Ollama…). Un daemon arrête les services que personne ne
//! détient : un appel hors file tombe sur un service éteint. Protocole (celui du client Python de
//! gpu-fifo, `client.py` et `keys.py`) :
//!
//! 1. en une transaction : `HSET gpu:job:<id>` (`service`, `owner`, `status=queued`,
//!    `queued_at`), `EXPIRE`, `SET gpu:alive:<id> PX 30000`, `RPUSH gpu:queue <id>`,
//!    `LPUSH gpu:wake` ;
//! 2. rafraîchir `gpu:alive:<id>` toutes les 10 s tant qu'on attend ou qu'on détient le GPU ;
//! 3. attendre `status=granted` (un état terminal, `failed`…, porte sa raison dans `reason`) ;
//! 4. libérer : `HSET released`, `LREM gpu:queue`, `DEL gpu:alive:<id>`, `LPUSH gpu:wake`.
//!
//! L'appelant n'écrit jamais `status` ni `gpu:current` : c'est le daemon.

use std::hash::{BuildHasher, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LEASE_MS: u64 = 30_000;
const POLL: Duration = Duration::from_millis(500);
/// Sans daemon (`gpu:daemon` absent) depuis ce délai : on renonce (`daemon_down`).
const DAEMON_GRACE: Duration = Duration::from_secs(30);
const JOB_TTL: u64 = 7 * 86_400;
const TERMINAL: [&str; 4] = ["done", "cancelled", "abandoned", "failed"];

/// Adresse de la file : le réglage, sinon `GPU_FIFO_REDIS_URL`, sinon le fichier du client Python
/// (`~/.config/gpu-fifo/redis-url`). Elle contient un mot de passe : jamais dans un message.
pub fn url(setting: Option<&str>) -> Option<String> {
    let file = || {
        let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".config")))?;
        std::fs::read_to_string(base.join("gpu-fifo").join("redis-url")).ok()
    };
    [setting.map(str::to_string), std::env::var("GPU_FIFO_REDIS_URL").ok(), file()]
        .into_iter()
        .flatten()
        .map(|u| u.trim().to_string())
        .find(|u| !u.is_empty())
}

/// GPU détenu : rendu à la fin (`Drop`).
pub struct Lease {
    url: String,
    job: String,
    beat: Option<Sender<()>>,
    released: bool,
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn job_id() -> String {
    let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    h.write_u32(std::process::id());
    format!("{:016x}{:016x}", h.finish(), random())
}

fn connect(url: &str) -> Result<redis::Connection, String> {
    let client = redis::Client::open(url).map_err(|e| format!("redis:{}", e.kind_name()))?;
    let con = client.get_connection_with_timeout(Duration::from_secs(5)).map_err(|e| format!("redis:{}", e.kind_name()))?;
    let _ = con.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = con.set_write_timeout(Some(Duration::from_secs(10)));
    Ok(con)
}

trait KindName {
    fn kind_name(&self) -> String;
}

impl KindName for redis::RedisError {
    /// La sorte d'erreur, sans le message : il pourrait citer l'adresse (et son mot de passe).
    fn kind_name(&self) -> String {
        format!("{:?}", self.kind())
    }
}

/// Attend le GPU pour `service`, au plus `timeout` (file et démarrage du service compris).
/// `cancel` levé : on renonce (`cancelled`). L'erreur est la raison de gpu-fifo (`queue_timeout`,
/// `boot_timeout`, `daemon_down`, `unknown_service:…`, `redis:…`) : ne pas appeler le service.
pub fn acquire(url: &str, service: &str, owner: &str, timeout: Duration, cancel: &AtomicBool) -> Result<Lease, String> {
    let mut con = connect(url)?;
    let job = job_id();
    let key = format!("gpu:job:{job}");
    let alive = format!("gpu:alive:{job}");
    redis::pipe()
        .atomic()
        .cmd("HSET").arg(&key).arg("service").arg(service).arg("owner").arg(owner).arg("status").arg("queued").arg("queued_at").arg(now()).ignore()
        .cmd("EXPIRE").arg(&key).arg(JOB_TTL).ignore()
        .cmd("SET").arg(&alive).arg("1").arg("PX").arg(LEASE_MS).ignore()
        .cmd("RPUSH").arg("gpu:queue").arg(&job).ignore()
        .cmd("LPUSH").arg("gpu:wake").arg("1").ignore()
        .query::<()>(&mut con)
        .map_err(|e| format!("redis:{}", e.kind_name()))?;
    let mut lease = Lease { url: url.to_string(), job: job.clone(), beat: Some(heartbeat(url.to_string(), alive)), released: false };
    let deadline = Instant::now() + timeout;
    let mut no_daemon: Option<Instant> = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into()); // `lease` libéré en sortant
        }
        let (status, reason): (Option<String>, Option<String>) =
            redis::cmd("HMGET").arg(&key).arg("status").arg("reason").query(&mut con).map_err(|e| format!("redis:{}", e.kind_name()))?;
        match status.as_deref() {
            Some("granted") => return Ok(lease),
            None => return Err("job_missing".into()),
            Some(s) if TERMINAL.contains(&s) => {
                lease.released = true; // déjà terminé côté daemon : rien à rendre
                lease.stop_beat();
                return Err(reason.filter(|r| !r.is_empty()).unwrap_or_else(|| s.to_string()));
            }
            _ => {}
        }
        let daemon: bool = redis::cmd("EXISTS").arg("gpu:daemon").query(&mut con).map_err(|e| format!("redis:{}", e.kind_name()))?;
        if daemon {
            no_daemon = None;
        } else if no_daemon.get_or_insert_with(Instant::now).elapsed() > DAEMON_GRACE {
            return Err("daemon_down".into());
        }
        if Instant::now() > deadline {
            return Err("queue_timeout".into());
        }
        std::thread::sleep(POLL);
    }
}

/// Rafraîchit le bail toutes les 10 s, sur sa propre connexion, jusqu'à la fermeture du canal.
fn heartbeat(url: String, alive: String) -> Sender<()> {
    let (tx, rx) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        let mut con = None;
        let mut warned = false;
        while let Err(RecvTimeoutError::Timeout) = rx.recv_timeout(Duration::from_millis(LEASE_MS / 3)) {
            if con.is_none() {
                con = connect(&url).ok();
            }
            let done = con.as_mut().map(|c| redis::cmd("SET").arg(&alive).arg("1").arg("PX").arg(LEASE_MS).query::<()>(c));
            match done {
                Some(Ok(())) => warned = false,
                _ => {
                    con = None;
                    if !warned {
                        eprintln!("gpu-fifo : bail non rafraîchi, nouvel essai");
                        warned = true;
                    }
                }
            }
        }
    });
    tx
}

impl Lease {
    fn stop_beat(&mut self) {
        self.beat.take();
    }

    /// Rend le GPU (le daemon arrêtera le service plus tard). Sans Valkey, le bail expire en 30 s.
    pub fn release(&mut self) {
        if std::mem::replace(&mut self.released, true) {
            return;
        }
        self.stop_beat();
        let done = connect(&self.url).and_then(|mut con| {
            redis::pipe()
                .atomic()
                .cmd("HSET").arg(format!("gpu:job:{}", self.job)).arg("released").arg(now()).ignore()
                .cmd("LREM").arg("gpu:queue").arg(0).arg(&self.job).ignore()
                .cmd("DEL").arg(format!("gpu:alive:{}", self.job)).ignore()
                .cmd("LPUSH").arg("gpu:wake").arg("1").ignore()
                .query::<()>(&mut con)
                .map_err(|e| format!("redis:{}", e.kind_name()))
        });
        if let Err(e) = done {
            eprintln!("gpu-fifo : libération non transmise ({e}) ; le bail expirera");
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiants_de_job_distincts() {
        let (a, b) = (job_id(), job_id());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[test]
    fn adresse_du_reglage_d_abord() {
        assert_eq!(url(Some(" redis://u:p@h:6379/1 ")).as_deref(), Some("redis://u:p@h:6379/1"));
    }
}
