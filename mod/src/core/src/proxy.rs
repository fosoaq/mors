//! Proxies for the connection to a server (SOCKS5, SOCKS4a, HTTP CONNECT): the saved list, the one
//! in use and the handshakes. The game side hands over a server's address and takes the socket.
//!
//! The list is one proxy a line, the one in use marked with `*`:
//!
//! ```text
//! socks5://name:password@203.0.113.7:1080
//! * http://203.0.113.9:8080
//! ```
//!
//! A proxy in use is never quietly dropped: what cannot be read or reached fails the connection,
//! because connecting directly would show the server the address the proxy was there to hide.

use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, TcpStream, ToSocketAddrs},
    path::Path,
    time::Duration,
};

use crate::profile::Store;

/// The list's name in the profile store (a name no profile can have).
pub const FILE: &str = ".proxies";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Socks5,
    Socks4,
    Http,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Socks5 => "SOCKS5",
            Kind::Socks4 => "SOCKS4",
            Kind::Http => "HTTP",
        }
    }
    fn scheme(self) -> &'static str {
        match self {
            Kind::Socks5 => "socks5",
            // 4a, as `connect` does: with plain socks4 a pack download would look the name up here.
            Kind::Socks4 => "socks4a",
            Kind::Http => "http",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proxy {
    pub kind: Kind,
    /// A name or an address, an IPv6 one without its brackets.
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

const FORMS: &str = "Write host:port, host:port:name:password or socks5://name:password@host:port (socks4://, http://).";

fn split_host_port(s: &str) -> Option<(&str, u16)> {
    let (host, port) = match s.strip_prefix('[') {
        Some(rest) => {
            let (host, after) = rest.split_once(']')?;
            (host, after.strip_prefix(':')?)
        }
        None => {
            let (host, port) = s.split_once(':')?;
            (host, port)
        }
    };
    let port: u16 = port.parse().ok()?;
    (!host.is_empty() && port != 0 && !host.contains(['/', '@'])).then_some((host, port))
}

impl Proxy {
    /// Reads the forms proxies are sold and shared in; without a scheme it is SOCKS5.
    pub fn parse(text: &str) -> Result<Proxy, String> {
        let text = text.trim();
        if text.is_empty() || text.contains(|c: char| c.is_whitespace() || c.is_control()) {
            return Err(FORMS.into());
        }
        let (kind, rest) = match text.split_once("://") {
            Some((scheme, rest)) => {
                let kind = match scheme.to_ascii_lowercase().as_str() {
                    "socks5" | "socks5h" | "socks" => Kind::Socks5,
                    "socks4" | "socks4a" => Kind::Socks4,
                    "http" => Kind::Http,
                    other => return Err(format!("No proxy type {other}: socks5, socks4 or http.")),
                };
                (kind, rest)
            }
            None => (Kind::Socks5, text),
        };
        // host:port:name:password, where a password may hold anything; else name:password@host:port.
        let parts: Vec<&str> = rest.splitn(4, ':').collect();
        let (address, user, password) = match parts[..] {
            [host, port, user, password] if !host.starts_with('[') && !host.contains('@') && !user.contains('@') && port.parse::<u16>().is_ok() => {
                (&rest[..host.len() + 1 + port.len()], user, password)
            }
            _ => match rest.rsplit_once('@') {
                Some((who, address)) => {
                    let (user, password) = who.split_once(':').unwrap_or((who, ""));
                    (address.trim_end_matches('/'), user, password)
                }
                None => (rest.trim_end_matches('/'), "", ""),
            },
        };
        let (host, port) = split_host_port(address).ok_or(FORMS)?;
        if user.len() > 255 || password.len() > 255 {
            return Err("A proxy's name and password are 255 characters at most.".into());
        }
        Ok(Proxy { kind, host: host.to_owned(), port, user: user.to_owned(), password: password.to_owned() })
    }

    /// `host:port`, without who signs in: what is shown.
    pub fn address(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub fn url(&self) -> String {
        let who = if self.user.is_empty() && self.password.is_empty() {
            String::new()
        } else {
            format!("{}:{}@", self.user, self.password)
        };
        format!("{}://{who}{}", self.kind.scheme(), self.address())
    }

    /// A socket to `host:port` through this proxy. The name is resolved by the proxy.
    pub fn connect(&self, host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
        let fail = |why: String| format!("Proxy {}: {why}", self.address());
        let mut stream = self.reach(timeout).map_err(fail)?;
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|()| stream.set_write_timeout(Some(timeout)))
            .map_err(|e| fail(e.to_string()))?;
        match self.kind {
            Kind::Socks5 => self.socks5(&mut stream, host, port),
            Kind::Socks4 => self.socks4(&mut stream, host, port),
            Kind::Http => self.http(&mut stream, host, port),
        }
        .map_err(fail)?;
        stream
            .set_read_timeout(None)
            .and_then(|()| stream.set_write_timeout(None))
            .map_err(|e| fail(e.to_string()))?;
        Ok(stream)
    }

    fn reach(&self, timeout: Duration) -> Result<TcpStream, String> {
        let mut last = "the name has no address".to_string();
        for address in (self.host.as_str(), self.port).to_socket_addrs().map_err(|e| format!("unknown host: {e}"))? {
            match TcpStream::connect_timeout(&address, timeout) {
                Ok(stream) => return Ok(stream),
                Err(e) => last = format!("not reached: {e}"),
            }
        }
        Err(last)
    }

    /// RFC 1928, with RFC 1929's name and password when there are any.
    fn socks5(&self, s: &mut TcpStream, host: &str, port: u16) -> Result<(), String> {
        let signs = !self.user.is_empty() || !self.password.is_empty();
        send(s, if signs { &[5, 2, 0, 2] } else { &[5, 1, 0] })?;
        match read::<2>(s)? {
            [5, 0] => {}
            [5, 2] if signs => {
                let mut hello = vec![1, self.user.len() as u8];
                hello.extend_from_slice(self.user.as_bytes());
                hello.push(self.password.len() as u8);
                hello.extend_from_slice(self.password.as_bytes());
                send(s, &hello)?;
                if read::<2>(s)?[1] != 0 {
                    return Err("the name or password was refused".into());
                }
            }
            [5, _] => return Err("it wants a sign-in it was not given".into()),
            _ => return Err("not a SOCKS5 proxy".into()),
        }
        let mut ask = vec![5, 1, 0];
        match host.parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) => {
                ask.push(1);
                ask.extend_from_slice(&ip.octets());
            }
            Ok(IpAddr::V6(ip)) => {
                ask.push(4);
                ask.extend_from_slice(&ip.octets());
            }
            Err(_) => {
                let len = u8::try_from(host.len()).map_err(|_| "the server's name is too long")?;
                ask.extend([3, len]);
                ask.extend_from_slice(host.as_bytes());
            }
        }
        ask.extend_from_slice(&port.to_be_bytes());
        send(s, &ask)?;
        let [version, reply, _, kind] = read::<4>(s)?;
        if version != 5 {
            return Err("not a SOCKS5 proxy".into());
        }
        if reply != 0 {
            let why = match reply {
                2 => "its rules forbid that server",
                3 => "the server's network is unreachable",
                4 => "the server's host is unreachable",
                5 => "the server refused the connection",
                6 => "the connection timed out",
                _ => "it could not connect to the server",
            };
            return Err(why.into());
        }
        // The address it bound, which nothing here needs, is still to be read off the stream.
        let rest = match kind {
            1 => 4 + 2,
            4 => 16 + 2,
            3 => usize::from(read::<1>(s)?[0]) + 2,
            _ => return Err("an answer it should not give".into()),
        };
        s.read_exact(&mut vec![0; rest]).map_err(|e| e.to_string())
    }

    /// SOCKS4, and 4a's way of sending a name.
    fn socks4(&self, s: &mut TcpStream, host: &str, port: u16) -> Result<(), String> {
        let ip = host.parse::<Ipv4Addr>().ok();
        let mut ask = vec![4, 1];
        ask.extend_from_slice(&port.to_be_bytes());
        ask.extend_from_slice(&ip.map_or([0, 0, 0, 1], |ip| ip.octets()));
        ask.extend_from_slice(self.user.as_bytes());
        ask.push(0);
        if ip.is_none() {
            ask.extend_from_slice(host.as_bytes());
            ask.push(0);
        }
        send(s, &ask)?;
        match read::<8>(s)? {
            [0, 0x5a, ..] => Ok(()),
            [0, ..] => Err("it refused the connection".into()),
            _ => Err("not a SOCKS4 proxy".into()),
        }
    }

    fn http(&self, s: &mut TcpStream, host: &str, port: u16) -> Result<(), String> {
        let target = if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
        let mut ask = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n");
        if !self.user.is_empty() || !self.password.is_empty() {
            let who = base64(format!("{}:{}", self.user, self.password).as_bytes());
            ask.push_str(&format!("Proxy-Authorization: Basic {who}\r\n"));
        }
        ask.push_str("\r\n");
        send(s, ask.as_bytes())?;
        // A byte at a time: what follows the answer belongs to the server.
        let mut answer = Vec::new();
        while !answer.ends_with(b"\r\n\r\n") {
            if answer.len() >= 8192 {
                return Err("its answer is too long".into());
            }
            answer.push(read::<1>(s)?[0]);
        }
        let status = String::from_utf8_lossy(&answer);
        let line = status.lines().next().unwrap_or_default();
        match line.split_whitespace().nth(1) {
            Some("200") if line.starts_with("HTTP/") => Ok(()),
            Some("407") => Err("the name or password was refused".into()),
            Some(code) if line.starts_with("HTTP/") => Err(format!("it answered {code} to CONNECT")),
            _ => Err("not an HTTP proxy".into()),
        }
    }
}

fn send(s: &mut TcpStream, data: &[u8]) -> Result<(), String> {
    s.write_all(data).map_err(|e| e.to_string())
}

fn read<const N: usize>(s: &mut TcpStream) -> Result<[u8; N], String> {
    let mut out = [0; N];
    s.read_exact(&mut out).map_err(|e| match e.kind() {
        std::io::ErrorKind::UnexpectedEof => "it closed the connection".to_string(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => "it did not answer".to_string(),
        _ => e.to_string(),
    })?;
    Ok(out)
}

fn base64(data: &[u8]) -> String {
    const CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let mut b = [0; 3];
        b[..chunk.len()].copy_from_slice(chunk);
        let n = u32::from_be_bytes([0, b[0], b[1], b[2]]);
        for i in 0..4 {
            out.push(if i <= chunk.len() { CHARS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// This machine or its own network: reached directly, a proxy could not get there.
pub fn is_local(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase();
    let v4 = |ip: Ipv4Addr| ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified();
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => v4(ip),
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip.to_ipv4_mapped().is_some_and(v4)
        }
        Err(_) => host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local"),
    }
}

/// The saved proxies and the one in use.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct List {
    pub proxies: Vec<Proxy>,
    pub current: Option<usize>,
}

impl List {
    pub fn parse(text: &str) -> List {
        let mut list = List::default();
        for line in text.lines() {
            let (used, line) = match line.trim().strip_prefix('*') {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            if let Ok(proxy) = Proxy::parse(line) {
                if used {
                    list.current = Some(list.proxies.len());
                }
                list.proxies.push(proxy);
            }
        }
        list
    }

    pub fn text(&self) -> String {
        self.proxies
            .iter()
            .enumerate()
            .map(|(i, p)| format!("{}{}\n", if self.current == Some(i) { "* " } else { "" }, p.url()))
            .collect()
    }

    pub fn load(store: &dyn Store) -> List {
        List::parse(&store.read(FILE).unwrap_or_default())
    }

    pub fn save(&self, store: &mut dyn Store) -> Result<(), String> {
        store.write(FILE, &self.text())
    }

    /// Adds one that is not there yet; where it is in the list.
    pub fn add(&mut self, text: &str) -> Result<usize, String> {
        let proxy = Proxy::parse(text)?;
        if let Some(i) = self.proxies.iter().position(|p| *p == proxy) {
            return Ok(i);
        }
        self.proxies.push(proxy);
        Ok(self.proxies.len() - 1)
    }

    pub fn remove(&mut self, index: usize) -> Option<Proxy> {
        if index >= self.proxies.len() {
            return None;
        }
        self.current = match self.current {
            Some(c) if c == index => None,
            Some(c) if c > index => Some(c - 1),
            c => c,
        };
        Some(self.proxies.remove(index))
    }

    /// By its number in the list (from 1) or its `host:port`.
    pub fn find(&self, what: &str) -> Option<usize> {
        match what.parse::<usize>() {
            Ok(n) => (1..=self.proxies.len()).contains(&n).then(|| n - 1),
            Err(_) => self.proxies.iter().position(|p| p.address().eq_ignore_ascii_case(what)),
        }
    }
}

/// The proxy in use, read from the mod's data folder (`dir`): the network thread asks on every
/// connection, so what the menu or a command chose holds from the next one.
pub fn in_use(dir: &Path) -> Result<Option<Proxy>, String> {
    let path = dir.join("profiles").join(format!("{FILE}.txt"));
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("The proxy list cannot be read: {e}")),
    };
    match text.lines().find_map(|l| l.trim().strip_prefix('*')) {
        Some(line) => Proxy::parse(line).map(Some).map_err(|_| "The proxy in use cannot be read: choose it again.".into()),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn proxy(kind: Kind, host: &str, port: u16, user: &str, password: &str) -> Proxy {
        Proxy { kind, host: host.into(), port, user: user.into(), password: password.into() }
    }

    #[test]
    fn the_forms_proxies_come_in() {
        assert_eq!(Proxy::parse("1.2.3.4:1080"), Ok(proxy(Kind::Socks5, "1.2.3.4", 1080, "", "")));
        assert_eq!(Proxy::parse("p.example:80:bob:s3:c@t"), Ok(proxy(Kind::Socks5, "p.example", 80, "bob", "s3:c@t")));
        assert_eq!(Proxy::parse("http://bob:p@ss@p.example:8080/"), Ok(proxy(Kind::Http, "p.example", 8080, "bob", "p@ss")));
        assert_eq!(Proxy::parse("SOCKS4://[2001:db8::1]:9"), Ok(proxy(Kind::Socks4, "2001:db8::1", 9, "", "")));
        for bad in ["", "p.example", "p.example:0", "p.example:x", "https://p.example:1", "a b:1", "::1:1080"] {
            assert!(Proxy::parse(bad).is_err(), "{bad}");
        }
        for text in ["socks5://bob:p@ss@[::1]:1080", "http://1.2.3.4:3128", "socks4://me:@h:1"] {
            let p = Proxy::parse(text).unwrap();
            assert_eq!(Proxy::parse(&p.url()), Ok(p));
        }
    }

    #[test]
    fn local_addresses_are_not_proxied() {
        for local in ["localhost", "127.0.0.1", "192.168.1.5", "10.0.0.2", "[::1]", "nas.local", "::ffff:127.0.0.1"] {
            assert!(is_local(local), "{local}");
        }
        for away in ["play.example.com", "8.8.8.8", "2001:4860::1"] {
            assert!(!is_local(away), "{away}");
        }
    }

    /// A proxy that expects `asks` in turn and gives each its `answers`, then says `hi` as the server.
    fn fake(script: Vec<(Vec<u8>, Vec<u8>)>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            for (ask, answer) in script {
                let mut got = vec![0; ask.len()];
                s.read_exact(&mut got).unwrap();
                assert_eq!(got, ask);
                s.write_all(&answer).unwrap();
            }
            let _ = s.write_all(b"hi");
        });
        port
    }

    fn through(kind: Kind, port: u16, user: &str, password: &str) -> Result<String, String> {
        let p = proxy(kind, "127.0.0.1", port, user, password);
        let mut stream = p.connect("mc.example", 25565, Duration::from_secs(5))?;
        let mut said = [0; 2];
        stream.read_exact(&mut said).map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&said).into_owned())
    }

    fn bytes(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    #[test]
    fn socks5_signs_in_and_sends_the_name() {
        let port = fake(vec![
            (vec![5, 2, 0, 2], vec![5, 2]),
            (bytes(&[&[1, 3], b"bob", &[2], b"pw"]), vec![1, 0]),
            (bytes(&[&[5, 1, 0, 3, 10], b"mc.example", &[0x63, 0xdd]]), vec![5, 0, 0, 1, 0, 0, 0, 0, 0, 0]),
        ]);
        assert_eq!(through(Kind::Socks5, port, "bob", "pw"), Ok("hi".into()));
    }

    #[test]
    fn socks5_says_why_it_failed() {
        let port = fake(vec![
            (vec![5, 1, 0], vec![5, 0]),
            (bytes(&[&[5, 1, 0, 3, 10], b"mc.example", &[0x63, 0xdd]]), vec![5, 5, 0, 1, 0, 0, 0, 0, 0, 0]),
        ]);
        assert!(through(Kind::Socks5, port, "", "").unwrap_err().ends_with("the server refused the connection"));
    }

    #[test]
    fn socks4a_sends_the_name() {
        let ask = bytes(&[&[4, 1, 0x63, 0xdd, 0, 0, 0, 1], b"bob", &[0], b"mc.example", &[0]]);
        let port = fake(vec![(ask, vec![0, 0x5a, 0, 0, 0, 0, 0, 0])]);
        assert_eq!(through(Kind::Socks4, port, "bob", ""), Ok("hi".into()));
    }

    #[test]
    fn http_connects_and_takes_no_byte_of_the_server() {
        let ask = b"CONNECT mc.example:25565 HTTP/1.1\r\nHost: mc.example:25565\r\nProxy-Authorization: Basic Ym9iOnB3\r\n\r\n";
        let port = fake(vec![(ask.to_vec(), b"HTTP/1.1 200 Connection established\r\n\r\n".to_vec())]);
        assert_eq!(through(Kind::Http, port, "bob", "pw"), Ok("hi".into()));
        let ask = b"CONNECT mc.example:25565 HTTP/1.1\r\nHost: mc.example:25565\r\n\r\n";
        let port = fake(vec![(ask.to_vec(), b"HTTP/1.1 407 Proxy Authentication Required\r\n\r\n".to_vec())]);
        assert!(through(Kind::Http, port, "", "").unwrap_err().ends_with("refused"));
    }

    #[test]
    fn the_list_keeps_the_one_in_use_and_never_drops_to_direct() {
        let dir = std::env::temp_dir().join(format!("mors-proxy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(in_use(&dir), Ok(None), "no list, no proxy");
        let mut list = List::default();
        list.add("1.1.1.1:1").unwrap();
        list.add("http://2.2.2.2:2").unwrap();
        list.add("3.3.3.3:3").unwrap();
        list.current = list.find("3.3.3.3:3");
        list.remove(0);
        assert_eq!(list.current, Some(1));
        assert_eq!(List::parse(&list.text()), list);
        let mut store = crate::runtime::FsStore::new(&dir);
        list.save(&mut store).unwrap();
        assert_eq!(in_use(&dir).unwrap().unwrap().host, "3.3.3.3");
        store.write(FILE, "* nonsense\n").unwrap();
        assert!(in_use(&dir).is_err(), "a broken choice fails, it does not connect directly");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
