// Swarm, the game side: a host that lines are broadcast from and workers that carry them out (core `swarm`).
// The network is plain std (a thread each); the game is touched from the tick only. Added as `game::mors_swarm`.
use crate::game::Game;
use ::mors::core::modules::{infinity_miner, swarm as sw};
use ::mors::core::registry::NoticeKind;
use ::mors::core::runtime;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, PartialEq)]
struct Config {
    host: bool,
    ip: String,
    port: u16,
    key: String,
    network: bool,
}

struct Net {
    config: Config,
    stop: Arc<AtomicBool>,
    /// Host: the workers connected, by address.
    workers: Arc<Mutex<Vec<(String, TcpStream)>>>,
    /// Worker: the commands that came in, not yet carried out.
    inbox: Arc<Mutex<VecDeque<String>>>,
    /// Worker: the link to the host is up. Host: the listener works.
    up: Arc<AtomicBool>,
}

static NET: Mutex<Option<Net>> = Mutex::new(None);

fn net() -> std::sync::MutexGuard<'static, Option<Net>> {
    NET.lock().unwrap_or_else(|e| e.into_inner())
}

/// One short line, at most 3 seconds in total (a slow trickle of bytes does not hold the thread).
fn read_line(r: &mut BufReader<TcpStream>) -> Option<String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    while line.len() < 256 && std::time::Instant::now() < deadline {
        match r.read(&mut byte) {
            Ok(0) => return None,
            Ok(_) if byte[0] == b'\n' => return Some(String::from_utf8_lossy(&line).trim_end().to_owned()),
            Ok(_) => line.push(byte[0]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(_) => return None,
        }
    }
    None
}

/// Workers the host serves at once, and the handshakes under way (counted apart, so strangers cannot use up the workers' places).
static OPEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PENDING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const MAX_OPEN: usize = 32;
const MAX_PENDING: usize = 8;

/// A place taken in one of the counters; given back when dropped, also if the thread never starts.
struct Slot(&'static std::sync::atomic::AtomicUsize);
impl Slot {
    fn take(counter: &'static std::sync::atomic::AtomicUsize, max: usize) -> Option<Slot> {
        if counter.fetch_add(1, Ordering::Relaxed) >= max {
            counter.fetch_sub(1, Ordering::Relaxed);
            return None;
        }
        Some(Slot(counter))
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn start(config: &Config) -> Net {
    let stop = Arc::new(AtomicBool::new(false));
    let workers = Arc::new(Mutex::new(Vec::new()));
    let inbox = Arc::new(Mutex::new(VecDeque::new()));
    let up = Arc::new(AtomicBool::new(false));
    if config.host {
        let (c, stop, workers, up) = (config.clone(), stop.clone(), workers.clone(), up.clone());
        let _ = std::thread::Builder::new().name("mors-swarm-host".into()).spawn(move || {
            let bind = if c.network { "0.0.0.0" } else { "127.0.0.1" };
            let Ok(listener) = TcpListener::bind((bind, c.port)) else {
                log::warn!("Mors: swarm host could not listen on {bind}:{}", c.port);
                return;
            };
            let _ = listener.set_nonblocking(true);
            up.store(true, Ordering::Relaxed);
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, addr)) => {
                        let Some(pending) = Slot::take(&PENDING, MAX_PENDING) else { continue };
                        let (key, workers, stop) = (c.key.clone(), workers.clone(), stop.clone());
                        let _ = std::thread::Builder::new().name("mors-swarm-worker".into()).spawn(move || {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
                            let pending = pending;
                            let Ok(clone) = stream.try_clone() else { return };
                            let mut reader = BufReader::new(stream);
                            let ok = read_line(&mut reader).is_some_and(|l| sw::welcome(&l, &key));
                            let mut out = clone;
                            drop(pending);
                            let Some(_place) = (if ok { Slot::take(&OPEN, MAX_OPEN) } else { None }) else { return };
                            if out.write_all(b"OK\n").is_err() {
                                return;
                            }
                            let _ = out.set_write_timeout(Some(Duration::from_secs(2)));
                            let name = addr.to_string();
                            if let Ok(w) = out.try_clone() {
                                workers.lock().unwrap_or_else(|e| e.into_inner()).push((name.clone(), w));
                            }
                            // Wait for the worker to go: its stream closes.
                            let _ = reader.get_ref().set_read_timeout(Some(Duration::from_millis(500)));
                            let mut buf = [0u8; 64];
                            loop {
                                if stop.load(Ordering::Relaxed) {
                                    break;
                                }
                                match reader.get_mut().read(&mut buf) {
                                    Ok(0) => break,
                                    Ok(_) => {}
                                    Err(e)
                                        if matches!(
                                            e.kind(),
                                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                                        ) => {}
                                    Err(_) => break,
                                }
                            }
                            workers.lock().unwrap_or_else(|e| e.into_inner()).retain(|(n, _)| *n != name);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(100))
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(500)),
                }
            }
            up.store(false, Ordering::Relaxed);
        });
    } else {
        let (c, stop, inbox, up) = (config.clone(), stop.clone(), inbox.clone(), up.clone());
        let _ = std::thread::Builder::new().name("mors-swarm-link".into()).spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let addr = (c.ip.as_str(), c.port).to_socket_addrs().ok().and_then(|mut a| a.next());
                let stream = addr.and_then(|a| TcpStream::connect_timeout(&a, Duration::from_secs(3)).ok());
                if let Some(stream) = stream {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
                    let mut out = stream.try_clone().ok();
                    let mut reader = BufReader::new(stream);
                    let hello =
                        out.as_mut().is_some_and(|o| o.write_all(format!("HELLO {}\n", c.key).as_bytes()).is_ok());
                    if hello && read_line(&mut reader).as_deref() == Some("OK") {
                        up.store(true, Ordering::Relaxed);
                        let _ = reader.get_ref().set_read_timeout(Some(Duration::from_millis(500)));
                        loop {
                            if stop.load(Ordering::Relaxed) {
                                break;
                            }
                            let mut line = String::new();
                            match reader.by_ref().take(1024).read_line(&mut line) {
                                Ok(0) => break,
                                Ok(_) => {
                                    if let Some(cmd) = line.trim_end().strip_prefix("CMD ") {
                                        let mut q = inbox.lock().unwrap_or_else(|e| e.into_inner());
                                        if q.len() < 64 {
                                            q.push_back(cmd.to_owned());
                                        }
                                    }
                                }
                                Err(e)
                                    if matches!(
                                        e.kind(),
                                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                                    ) => {}
                                Err(_) => break,
                            }
                        }
                        up.store(false, Ordering::Relaxed);
                    }
                }
                for _ in 0..30 {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
    }
    Net { config: config.clone(), stop, workers, inbox, up }
}

fn stop_net() {
    if let Some(n) = net().take() {
        n.stop.store(true, Ordering::Relaxed);
        for (_, w) in n.workers.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            let _ = w.shutdown(std::net::Shutdown::Both);
        }
    }
}

fn config() -> Option<Config> {
    runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(sw::ID) {
            return None;
        }
        Some(Config {
            host: r.choice(sw::ID, "mode") == "Host",
            ip: r.text(sw::ID, "ip").trim().to_owned(),
            port: r.int(sw::ID, "port").clamp(1, 65535) as u16,
            key: r.text(sw::ID, "key").to_owned(),
            network: r.bool(sw::ID, "network"),
        })
    })
}

/// A command line as typed in chat.
fn send(game: &mut Game<'_>, line: &str) {
    runtime::with(|rt| rt.set_passthrough(true));
    game.handle_chat_input(&format!("/{line}"));
    runtime::with(|rt| rt.set_passthrough(false));
}

fn baritone_installed(game: &Game<'_>) -> bool {
    game.settings.mods.installed.iter().any(|m| m.id == "baritone")
}

fn notify(kind: NoticeKind, text: &str) {
    runtime::with(|rt| rt.registry.notify(kind, ::mors::core::lang::tr(text).into_owned()));
}

/// A worker carries a command out.
fn act(game: &mut Game<'_>, line: &str) {
    use sw::Action as A;
    let Ok(action) = sw::parse(line) else { return };
    let walks = matches!(action, A::Follow(_) | A::Goto(_) | A::Mine(_) | A::Stop | A::Scatter(_));
    if walks && !baritone_installed(game) {
        notify(NoticeKind::Warn, "Swarm: this worker has no Baritone mod");
        return;
    }
    match action {
        A::Follow(Some(name)) => send(game, &format!("b follow player {name}")),
        A::Follow(None) => {}
        A::Goto(v) => send(game, &format!("b goto {}", v.iter().map(i32::to_string).collect::<Vec<_>>().join(" "))),
        A::Mine(ids) => send(game, &format!("b mine {}", ids.join(" "))),
        A::Stop => send(game, "b stop"),
        A::Chat(text) => {
            let _ = game.send_chat(&text);
        }
        A::Disconnect => {
            let _ = game.disconnect(Some(horizon_client::text::Text::literal(
                ::mors::core::lang::tr("Swarm: the host sent the workers away").into_owned(),
            )));
        }
        A::Toggle(name) => {
            runtime::with(|rt| {
                if let Ok(i) = rt.registry.find(&name)
                    && rt.registry.info(i).id != sw::ID
                {
                    rt.registry.toggle(i);
                }
            });
        }
        A::Scatter(radius) => {
            let Some(p) = game.player.as_ref().map(|p| (p.position.x, p.position.z)) else { return };
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos())
                as i64;
            let mix = |n: i64| {
                ((n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 33) & 0xFFFF) as f64
                    / 65535.0
            };
            let angle = mix(t) * std::f64::consts::TAU;
            let dist = f64::from(radius) * (0.4 + 0.6 * mix(t ^ 0x5DEECE66D));
            send(
                game,
                &format!(
                    "b goto {} {}",
                    (p.0 + angle.cos() * dist).round() as i32,
                    (p.1 + angle.sin() * dist).round() as i32
                ),
            );
        }
        A::InfinityMiner(ids) => runtime::with(|rt| {
            if !ids.is_empty()
                && let Some(i) = rt.registry.index(infinity_miner::ID)
                && let Ok(j) = rt.registry.find_setting(i, "blocks")
            {
                let _ = rt.registry.set_value(i, j, ::mors::core::setting::Value::List(ids));
            }
            if let Some(i) = rt.registry.index(infinity_miner::ID) {
                rt.registry.set_on(i, true);
            }
        }),
    }
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let want = config();
    {
        let mut guard = net();
        let same = match (&*guard, &want) {
            (Some(n), Some(c)) => n.config == *c,
            (None, None) => true,
            _ => false,
        };
        if !same {
            drop(guard);
            stop_net();
            if let Some(c) = &want {
                if c.key.len() < 8 {
                    notify(NoticeKind::Warn, "Swarm: set a shared key of 8 or more characters first");
                    runtime::with(|rt| {
                        if let Some(i) = rt.registry.index(sw::ID) {
                            rt.registry.set_on(i, false);
                        }
                    });
                    return;
                }
                *net() = Some(start(c));
            }
            return;
        }
    }
    // Worker: carry out what came in.
    let lines: Vec<String> = match &*net() {
        Some(n) if !n.config.host => n.inbox.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect(),
        _ => Vec::new(),
    };
    for line in lines {
        act(game, &line);
    }
}

/// `.swarm ...` typed on the host: the lines to show.
pub(in crate::game) fn command(game: &mut Game<'_>, args: &str) -> Vec<String> {
    let first = args.split_whitespace().next().unwrap_or("").to_lowercase();
    if first == "help" || first.is_empty() {
        return sw::HELP.iter().map(|(c, d)| format!("{c}   {}", ::mors::core::lang::tr(d))).collect();
    }
    let guard = net();
    let Some(n) = guard.as_ref() else {
        return vec![
            ::mors::core::lang::tr("Swarm is off: turn the module on (host or worker, a shared key)").into_owned(),
        ];
    };
    if first == "connections" {
        return if n.config.host {
            let w = n.workers.lock().unwrap_or_else(|e| e.into_inner());
            let mut v = vec![::mors::core::lang::trf(
                "{workers} connected",
                &[("workers", &::mors::core::lang::trn(w.len(), "{n} worker", "{n} workers"))],
            )];
            v.extend(w.iter().map(|(a, _)| format!("  {a}")));
            v
        } else {
            vec![if n.up.load(Ordering::Relaxed) {
                ::mors::core::lang::trf(
                    "connected to {ip}:{port}",
                    &[("ip", &n.config.ip), ("port", &n.config.port.to_string())],
                )
            } else {
                ::mors::core::lang::tr("not connected").into_owned()
            }]
        };
    }
    if !n.config.host {
        return vec![::mors::core::lang::tr("This is a worker: give the commands on the host").into_owned()];
    }
    let mut line = args.trim().to_owned();
    match sw::parse(&line) {
        Ok(sw::Action::Follow(None)) => line = format!("follow {}", game.options.player_name()),
        Ok(_) => {}
        Err(e) => return vec![e],
    }
    let mut w = n.workers.lock().unwrap_or_else(|e| e.into_inner());
    let msg = format!("CMD {line}\n");
    w.retain_mut(|(_, s)| s.write_all(msg.as_bytes()).is_ok());
    vec![::mors::core::lang::trf(
        "Sent to {workers}: {line}",
        &[("workers", &::mors::core::lang::trn(w.len(), "{n} worker", "{n} workers")), ("line", &line)],
    )]
}
