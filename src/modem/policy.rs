//! Where the modem may dial (Maddy, 2026-10-19, mailbox #L1/#L2, approved
//! in session): anywhere reachable, by default. The protection is that the
//! modem is off unless the machine turns it on, and that every call is
//! logged with the address it reached; once on, guest code (an agent's
//! included) can reach this computer, the LAN and the tailnet. This is the
//! seam for a list the user may add: deny entries, none by default.
//!
//! A deny entry is checked on the resolved address, and the transport
//! connects to that same address, so a name can't be re-pointed past it
//! (DNS rebinding). v4-mapped IPv6 is judged as its v4 address.

use std::net::{IpAddr, SocketAddr};

/// A network, and a port or any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub net: IpAddr,
    pub prefix: u8,
    pub port: Option<u16>,
}

impl Rule {
    /// `ip`, `ip:port`, `ip/prefix`, `ip/prefix:port`; IPv6 in brackets
    /// when a port follows (`[::1]:23`, `[fd00::]/8:23`).
    pub fn parse(s: &str) -> Result<Rule, String> {
        let s = s.trim();
        let bad = || format!("modem deny entry {s:?}: want ip[/prefix][:port]");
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
        Ok(Rule { net, prefix, port })
    }

    fn covers(&self, a: SocketAddr) -> bool {
        if self.port.is_some_and(|p| p != a.port()) { return false; }
        match (self.net, canonical(a.ip())) {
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

/// The policy: everything, less the deny entries (none by default).
#[derive(Clone, Debug, Default)]
pub struct Policy {
    pub deny: Vec<Rule>,
}

impl Policy {
    /// Comma- or space-separated deny entries.
    pub fn parse(list: &str) -> Result<Policy, String> {
        let deny = list.split([',', ' ']).filter(|s| !s.trim().is_empty()).map(Rule::parse).collect::<Result<_, _>>()?;
        Ok(Policy { deny })
    }

    /// May the modem connect to `a`? The error says why not, for ATI.
    pub fn check(&self, a: SocketAddr) -> Result<(), String> {
        match self.deny.iter().any(|r| r.covers(a)) {
            false => Ok(()),
            true => Err(format!("{} is on the modem's deny list: not allowed", SocketAddr::new(canonical(a.ip()), a.port()))),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sa(s: &str) -> SocketAddr { s.parse().unwrap() }

    /// #L1/#L2 (Maddy): allow all by default, this computer, the LAN and
    /// the tailnet included.
    #[test]
    fn everything_is_allowed_by_default() {
        let p = Policy::default();
        for a in ["127.0.0.1:7", "10.1.2.3:23", "192.168.1.10:23", "100.64.0.1:5432", "[::1]:23", "[fd12::1]:23", "93.184.215.14:443"] {
            assert_eq!(p.check(sa(a)), Ok(()), "{a}");
        }
    }

    #[test]
    fn deny_entries_refuse() {
        let p = Policy::parse("127.0.0.1:7, 100.64.0.0/10 [::1]:23").unwrap();
        assert!(p.check(sa("127.0.0.1:7")).unwrap_err().contains("deny list"));
        assert_eq!(p.check(sa("127.0.0.1:8")), Ok(()), "port-scoped");
        assert!(p.check(sa("100.100.1.1:8000")).is_err(), "any port in the net");
        assert_eq!(p.check(sa("100.128.0.1:8000")), Ok(()));
        assert!(p.check(sa("[::1]:23")).is_err());
        assert!(p.check(sa("[::ffff:127.0.0.1]:7")).is_err(), "mapped matches the v4 entry");
    }

    #[test]
    fn rule_parse_errors() {
        for bad in ["", "host:23", "127.0.0.1:0", "127.0.0.1:x", "10.0.0.0/33", "[::1", "::1/129"] {
            assert!(Rule::parse(bad).is_err(), "{bad:?}");
        }
        assert_eq!(Rule::parse("::1").unwrap().prefix, 128);
        assert_eq!(Rule::parse("[fd00::]/8:23").unwrap(), Rule { net: "fd00::".parse().unwrap(), prefix: 8, port: Some(23) });
    }
}
