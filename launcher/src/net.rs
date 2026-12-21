//! The one way out for what the launcher reaches: game servers (their pings) and Horizon's live
//! count, which the people who run the official SMP serve, go through the proxy in use
//! (`mors_core::share`), or not at all. A proxy that can't be read or reached fails that
//! connection, because going out directly would show the server the address the proxy is there to
//! hide. This computer and its own network are reached directly: a proxy could not get there.
//!
//! Everything else (Microsoft sign-in, skins, the registry, downloads, Horizon's program) goes out
//! directly: no game server sees it, and proxies sold for games commonly refuse Microsoft's and
//! Mojang's addresses, which would end every sign-in.

use crate::{broker, home::Home, proxies};
use mors_core::{
    proxy::{self, Kind, Proxy},
    share::Shared,
};
use std::{
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    sync::{Mutex, OnceLock},
    time::Duration,
};

/// What the launcher shares with the game: its own data folder. The first to ask brings what older
/// versions kept elsewhere into it, so no request goes out without the proxy set there.
pub fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| {
        let home = Home::locate();
        let shared = broker::open(&home);
        // Not taken over: tried again at the next start; the program's own setting still stands.
        let _ = proxies::take_over(&home, &shared);
        shared
    })
}

/// The proxy in use for the currently selected account. Read on every request, so what was just chosen holds from the next one.
fn in_use() -> Result<Option<Proxy>, String> {
    shared().proxy_for_account(None)
}

/// `builder` as an agent for the services (not game servers): directly.
pub fn agent(builder: ureq::AgentBuilder) -> Result<ureq::Agent, String> {
    through(builder, None)
}

/// `builder` as an agent that shows the proxy's address, not this computer's: through the proxy in
/// use, or an error when it cannot be read.
pub fn hidden_agent(builder: ureq::AgentBuilder) -> Result<ureq::Agent, String> {
    through(builder, in_use()?.as_ref())
}

/// The name an agent knows its proxy by. ureq reads a proxy from one line of text, where an IPv6
/// address doesn't fit; the resolver below knows where the name leads.
const PROXY_NAME: &str = "proxy.mors.invalid";

pub(crate) fn through(builder: ureq::AgentBuilder, proxy: Option<&Proxy>) -> Result<ureq::Agent, String> {
    let Some(p) = proxy else { return Ok(builder.build()) };
    let scheme = match p.kind {
        Kind::Socks5 => "socks5",
        // 4a: the proxy looks the server's name up, this computer never does.
        Kind::Socks4 => "socks4a",
        Kind::Http => "http",
    };
    let who =
        if p.user.is_empty() && p.password.is_empty() { String::new() } else { format!("{}:{}@", p.user, p.password) };
    let set = ureq::Proxy::new(format!("{scheme}://{who}{PROXY_NAME}:{}", p.port))
        .map_err(|_| "The proxy in use cannot be read: choose it again.".to_owned())?;
    let (host, port) = (p.host.clone(), p.port);
    let resolve = move |address: &str| -> std::io::Result<Vec<SocketAddr>> {
        match address.rsplit_once(':') {
            Some((PROXY_NAME, _)) => (host.as_str(), port).to_socket_addrs().map(|a| a.collect()),
            // Asked only for a server written as a bare address: read, never looked up.
            _ => address.parse().map(|a| vec![a]).map_err(|_| std::io::Error::other("Only the proxy looks names up.")),
        }
    };
    Ok(builder.proxy(set).resolver(resolve).build())
}

/// An agent kept from one request to the next, its connections open, until the proxy changes.
pub struct Kept(Mutex<Option<(Option<Proxy>, ureq::Agent)>>);

impl Kept {
    pub const fn new() -> Kept {
        Kept(Mutex::new(None))
    }

    pub fn agent(&self, builder: impl FnOnce() -> ureq::AgentBuilder) -> Result<ureq::Agent, String> {
        self.agent_for(None, builder)
    }

    fn agent_for(
        &self,
        now: Option<Proxy>,
        builder: impl FnOnce() -> ureq::AgentBuilder,
    ) -> Result<ureq::Agent, String> {
        let mut kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((made_for, agent)) = kept.as_ref() {
            if *made_for == now {
                return Ok(agent.clone());
            }
        }
        let agent = through(builder(), now.as_ref())?;
        *kept = Some((now, agent.clone()));
        Ok(agent)
    }
}

impl Default for Kept {
    fn default() -> Self {
        Kept::new()
    }
}

/// A connection to a game server, through the proxy in use.
pub fn connect(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
    // Asked first: a server on this computer answers whatever state the proxies are in.
    if proxy::is_local(host) {
        return direct(host, port, timeout);
    }
    match in_use()? {
        Some(p) => {
            let (target, target_port) = p.redirect(host, port, timeout)?;
            p.connect(&target, target_port, timeout)
        }
        None => direct(host, port, timeout),
    }
}

fn direct(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
    let mut last = "The name has no address.".to_owned();
    for address in (host, port).to_socket_addrs().map_err(|e| e.to_string())? {
        match TcpStream::connect_timeout(&address, timeout) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    fn a_proxy(kind: Kind, port: u16, user: &str, password: &str) -> Proxy {
        Proxy { kind, host: "127.0.0.1".into(), port, user: user.into(), password: password.into() }
    }

    fn quick() -> ureq::AgentBuilder {
        ureq::AgentBuilder::new().timeout(Duration::from_secs(3))
    }

    /// A SOCKS5 proxy that answers the request itself: the name it was asked for, and the sign-in.
    fn socks5() -> (u16, thread::JoinHandle<(String, String)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let job = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut two = [0u8; 2];
            s.read_exact(&mut two).unwrap();
            let mut methods = vec![0; two[1] as usize];
            s.read_exact(&mut methods).unwrap();
            let mut who = String::new();
            if methods.contains(&2) {
                s.write_all(&[5, 2]).unwrap();
                let mut head = [0u8; 2];
                s.read_exact(&mut head).unwrap();
                let mut user = vec![0; head[1] as usize];
                s.read_exact(&mut user).unwrap();
                let mut len = [0u8; 1];
                s.read_exact(&mut len).unwrap();
                let mut password = vec![0; len[0] as usize];
                s.read_exact(&mut password).unwrap();
                who = format!("{}/{}", String::from_utf8(user).unwrap(), String::from_utf8(password).unwrap());
                s.write_all(&[1, 0]).unwrap();
            } else {
                s.write_all(&[5, 0]).unwrap();
            }
            let mut ask = [0u8; 5];
            s.read_exact(&mut ask).unwrap();
            assert_eq!(ask[3], 3, "asked by name, not by an address looked up here");
            let mut name = vec![0; ask[4] as usize + 2];
            s.read_exact(&mut name).unwrap();
            s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
            let mut seen = Vec::new();
            while !seen.ends_with(b"\r\n\r\n") {
                let mut b = [0u8];
                s.read_exact(&mut b).unwrap();
                seen.push(b[0]);
            }
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi").unwrap();
            name.truncate(name.len() - 2);
            (String::from_utf8(name).unwrap(), who)
        });
        (port, job)
    }

    #[test]
    fn a_request_goes_through_the_proxy_which_looks_the_name_up() {
        let (port, job) = socks5();
        let agent = through(quick(), Some(&a_proxy(Kind::Socks5, port, "me", "p:w@d"))).unwrap();
        let answer = agent.get("http://nowhere.invalid/x").call().unwrap().into_string().unwrap();
        assert_eq!(answer, "hi");
        assert_eq!(job.join().unwrap(), ("nowhere.invalid".to_owned(), "me/p:w@d".to_owned()));
    }

    #[test]
    fn a_dead_proxy_fails_the_request() {
        // A server that would answer directly, and a proxy nobody listens at.
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let url = format!("http://{}/", server.local_addr().unwrap());
        for kind in [Kind::Socks5, Kind::Socks4, Kind::Http] {
            let agent = through(quick(), Some(&a_proxy(kind, gone, "", ""))).unwrap();
            assert!(agent.get(&url).call().is_err());
            assert!(server.accept().is_err(), "{kind:?}: it went out directly");
        }
    }

    #[test]
    fn a_kept_agent_is_made_again_for_another_proxy() {
        let kept = Kept::new();
        let made = std::cell::Cell::new(0);
        let build = || {
            made.set(made.get() + 1);
            quick()
        };
        let one = a_proxy(Kind::Http, 1, "", "");
        kept.agent_for(None, build).unwrap();
        kept.agent_for(None, build).unwrap();
        kept.agent_for(Some(one.clone()), build).unwrap();
        kept.agent_for(Some(one), build).unwrap();
        kept.agent_for(None, build).unwrap();
        assert_eq!(made.get(), 3);
    }

    #[test]
    fn this_computer_is_reached_directly() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        assert!(connect("127.0.0.1", port, Duration::from_secs(2)).is_ok());
    }
}
