//! Where the modem may dial (mailbox #2, modem-reviewer): the network
//! beyond this machine, and nothing private unless the user allowed it.
//!
//! Checked on the resolved address, and the transport connects to that
//! same address, so a name can't be re-pointed at a private one after the
//! check (DNS rebinding). Denied by default: loopback, RFC 1918, link-local,
//! shared address space (100.64/10, the tailnets), unspecified, multicast,
//! broadcast; IPv6 loopback, unique-local, link-local; v4-mapped as v4.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// One allowed private destination: a network, and a port or any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allow {
    pub net: IpAddr,
    pub prefix: u8,
    pub port: Option<u16>,
}

impl Allow {
    /// `ip`, `ip:port`, `ip/prefix`, `ip/prefix:port`; IPv6 in brackets
    /// when a port follows (`[::1]:23`, `[fd00::]/8:23`).
    pub fn parse(s: &str) -> Result<Allow, String> {
        let s = s.trim();
        let bad = || format!("modem allow entry {s:?}: want ip[/prefix][:port]");
        let (addr, port) = if let Some(rest) = s.strip_prefix('[') {
            let (inside, after) = rest.split_once(']').ok_or_else(bad)?;
            let (pfx, port) = match after.split_once(':') {
                Some((p, port)) => (p, Some(port)),
                None => (after, None),
            };
            (format!("{inside}{pfx}"), port)
        } else if s.matches(':').count() == 1 {
            let (a, p) = s.split_once(':').unwrap();
            (a.to_string(), Some(p))
        } else {
            (s.to_string(), None)
        };
        let port = match port {
            Some(p) => Some(p.parse::<u16>().ok().filter(|&p| p != 0).ok_or_else(bad)?),
            None => None,
        };
        let (ip, prefix) = match addr.split_once('/') {
            Some((ip, n)) => (ip.to_string(), Some(n.parse::<u8>().map_err(|_| bad())?)),
            None => (addr.clone(), None),
        };
        let net: IpAddr = ip.parse().map_err(|_| bad())?;
        let max = if net.is_ipv4() { 32 } else { 128 };
        let prefix = prefix.unwrap_or(max);
        if prefix > max { return Err(bad()); }
        Ok(Allow { net, prefix, port })
    }

    fn covers(&self, a: SocketAddr) -> bool {
        if self.port.is_some_and(|p| p != a.port()) { return false; }
        let ip = canonical(a.ip());
        match (self.net, ip) {
            (IpAddr::V4(n), IpAddr::V4(i)) => {
                let mask = if self.prefix == 0 { 0 } else { u32::MAX << (32 - self.prefix) };
                u32::from(n) & mask == u32::from(i) & mask
            }
            (IpAddr::V6(n), IpAddr::V6(i)) => {
                let mask = if self.prefix == 0 { 0 } else { u128::MAX << (128 - self.prefix) };
                u128::from(n) & mask == u128::from(i) & mask
            }
            _ => false,
        }
    }
}

/// The policy: public addresses, plus the allowed private ones.
#[derive(Clone, Debug, Default)]
pub struct Policy {
    pub allow: Vec<Allow>,
}

impl Policy {
    /// Comma- or space-separated `Allow` entries.
    pub fn parse(list: &str) -> Result<Policy, String> {
        let allow = list.split([',', ' ']).filter(|s| !s.trim().is_empty()).map(Allow::parse).collect::<Result<_, _>>()?;
        Ok(Policy { allow })
    }

    /// May the modem connect to `a`? The error says why not, for ATI.
    pub fn check(&self, a: SocketAddr) -> Result<(), String> {
        let ip = canonical(a.ip());
        match private_kind(ip) {
            None => Ok(()),
            Some(_) if self.allow.iter().any(|al| al.covers(a)) => Ok(()),
            Some(kind) => Err(format!("{} is {kind}: not allowed (the modem's allow list)", SocketAddr::new(ip, a.port()))),
        }
    }
}

/// v4-mapped IPv6 (::ffff:a.b.c.d) is the v4 address.
fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(v6),
        },
        v4 => v4,
    }
}

/// What kind of non-public address `ip` is, if it is one.
pub fn private_kind(ip: IpAddr) -> Option<&'static str> {
    match canonical(ip) {
        IpAddr::V4(v4) => v4_kind(v4),
        IpAddr::V6(v6) => v6_kind(v6),
    }
}

fn v4_kind(a: Ipv4Addr) -> Option<&'static str> {
    let o = a.octets();
    if a.is_loopback() { Some("loopback") }
    else if a.is_private() { Some("private (RFC 1918)") }
    else if a.is_link_local() { Some("link-local") }
    else if o[0] == 100 && o[1] & 0xC0 == 64 { Some("shared address space (100.64/10)") }
    else if a.is_unspecified() || o[0] == 0 { Some("unspecified") }
    else if a.is_multicast() { Some("multicast") }
    else if a.is_broadcast() || o[0] >= 240 { Some("reserved") }
    else { None }
}

fn v6_kind(a: Ipv6Addr) -> Option<&'static str> {
    let s = a.segments();
    if a.is_loopback() { Some("loopback") }
    else if a.is_unspecified() { Some("unspecified") }
    else if s[0] & 0xFE00 == 0xFC00 { Some("unique-local") }
    else if s[0] & 0xFFC0 == 0xFE80 { Some("link-local") }
    else if a.is_multicast() { Some("multicast") }
    else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sa(s: &str) -> SocketAddr { s.parse().unwrap() }

    #[test]
    fn public_is_allowed_private_is_not() {
        let p = Policy::default();
        for ok in ["93.184.215.14:443", "1.1.1.1:53", "[2606:4700::1111]:443", "100.63.255.255:23", "100.128.0.1:23", "172.32.0.1:80"] {
            assert_eq!(p.check(sa(ok)), Ok(()), "{ok}");
        }
        for (no, kind) in [
            ("127.0.0.1:7", "loopback"),
            ("10.1.2.3:23", "private"),
            ("172.16.0.1:23", "private"),
            ("192.168.1.10:23", "private"),
            ("169.254.1.1:80", "link-local"),
            ("100.64.0.1:5432", "shared"),
            ("100.127.255.254:8000", "shared"),
            ("0.0.0.0:80", "unspecified"),
            ("224.0.0.1:80", "multicast"),
            ("255.255.255.255:80", "reserved"),
            ("[::1]:23", "loopback"),
            ("[::]:23", "unspecified"),
            ("[fd12::1]:23", "unique-local"),
            ("[fe80::1]:23", "link-local"),
            ("[::ffff:127.0.0.1]:23", "loopback"),
            ("[::ffff:192.168.0.1]:23", "private"),
        ] {
            let e = p.check(sa(no)).unwrap_err();
            assert!(e.contains(kind), "{no}: {e}");
        }
    }

    #[test]
    fn allow_entries() {
        let p = Policy::parse("127.0.0.1:7, 192.168.1.0/24 [::1]:23").unwrap();
        assert_eq!(p.check(sa("127.0.0.1:7")), Ok(()));
        assert!(p.check(sa("127.0.0.1:8")).is_err(), "port-scoped");
        assert_eq!(p.check(sa("192.168.1.200:6400")), Ok(()), "any port in the net");
        assert!(p.check(sa("192.168.2.1:6400")).is_err());
        assert_eq!(p.check(sa("[::1]:23")), Ok(()));
        assert_eq!(p.check(sa("[::ffff:127.0.0.1]:7")), Ok(()), "mapped matches v4 entry");
        assert!(p.check(sa("10.0.0.1:23")).is_err());
    }

    #[test]
    fn allow_parse_errors() {
        for bad in ["", "host:23", "127.0.0.1:0", "127.0.0.1:x", "10.0.0.0/33", "[::1", "::1/129"] {
            assert!(Allow::parse(bad).is_err(), "{bad:?}");
        }
        assert_eq!(Allow::parse("::1").unwrap().prefix, 128);
        assert_eq!(Allow::parse("[fd00::]/8:23").unwrap(), Allow { net: "fd00::".parse().unwrap(), prefix: 8, port: Some(23) });
    }
}
