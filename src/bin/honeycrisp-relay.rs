//! honeycrisp-relay: the WebSocket-to-TCP pipe the web build's modem
//! dials through (see honeycrisp::relay for the protocol and the rules).

use std::net::TcpListener;
use std::sync::Arc;

use honeycrisp::relay::{self, Config};

const USAGE: &str = "usage: honeycrisp-relay [--bind ADDR] [--cert PEM --key PEM] [--allow LIST]
                        [--deny LIST] [--origin URL]... [--max-conns N]
                        [--token-file PATH] [--print-token]

A WebSocket-to-TCP pipe for Honeycrisp on the web: the page's modem dials
through it. Every connection presents the token (made at first run).

  --bind ADDR       where to listen (default 127.0.0.1:6502). Anything but
                    localhost needs --cert, --key and --allow
  --cert, --key     PEM certificate chain and key: serve wss://
  --allow LIST      host:port destinations, comma-separated: the only ones
                    allowed (required off localhost)
  --deny LIST       addresses never to dial, ip[/prefix][:port], comma-separated
                    (none by default: anything reachable is, this computer and
                    the LAN included)
  --origin URL      a web page origin allowed besides local pages and the
                    published Honeycrisp page (repeatable)
  --max-conns N     connections at once (default 8)
  --token-file PATH where the token lives (default: beside the launcher's
                    settings)
  --print-token     print the token (for the web page's settings) and exit";

struct Args {
    cfg: Config,
    cert: Option<String>,
    key: Option<String>,
    token_file: std::path::PathBuf,
    print_token: bool,
}

fn parse(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args { cfg: Config::local(""), cert: None, key: None, token_file: relay::token_path(), print_token: false };
    while let Some(arg) = it.next() {
        let mut val = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--bind" => a.cfg.bind = val()?.parse().map_err(|e| format!("--bind: {e}"))?,
            "--cert" => a.cert = Some(val()?),
            "--key" => a.key = Some(val()?),
            "--allow" => a.cfg.dests = Some(relay::parse_dests(&val()?).map_err(|e| format!("--allow: {e}"))?),
            "--deny" => a.cfg.policy = honeycrisp::modem::policy::Policy::parse(&val()?).map_err(|e| format!("--deny: {e}"))?,
            "--origin" => a.cfg.origins.push(val()?),
            "--max-conns" => a.cfg.max_conns = val()?.parse().map_err(|e| format!("--max-conns: {e}"))?,
            "--token-file" => a.token_file = val()?.into(),
            "--print-token" => a.print_token = true,
            "-h" | "--help" => return Err(USAGE.into()),
            _ => return Err(format!("unknown argument {arg}\n{USAGE}")),
        }
    }
    Ok(a)
}

fn run() -> Result<(), String> {
    let mut a = parse(std::env::args().skip(1))?;
    a.cfg.token = relay::load_or_create_token(&a.token_file)?;
    if a.print_token {
        println!("{}", a.cfg.token);
        return Ok(());
    }
    match (&a.cert, &a.key) {
        (Some(c), Some(k)) => {
            let cert = std::fs::read(c).map_err(|e| format!("--cert {c}: {e}"))?;
            let key = std::fs::read(k).map_err(|e| format!("--key {k}: {e}"))?;
            a.cfg.tls = Some(relay::tls_config(&cert, &key)?);
        }
        (None, None) => {}
        _ => return Err("--cert and --key go together".into()),
    }
    a.cfg.validate()?;
    let l = TcpListener::bind(a.cfg.bind).map_err(|e| format!("{}: {e}", a.cfg.bind))?;
    let scheme = if a.cfg.tls.is_some() { "wss" } else { "ws" };
    eprintln!("relay: listening on {scheme}://{} (token in {})", a.cfg.bind, a.token_file.display());
    relay::serve(l, Arc::new(a.cfg));
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Result<Args, String> {
        parse(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn defaults_are_localhost_with_no_destinations_listed() {
        let a = p(&[]).unwrap();
        assert_eq!(a.cfg.bind.to_string(), "127.0.0.1:6502");
        assert!(a.cfg.dests.is_none() && a.cfg.tls.is_none());
        assert!(a.cfg.policy.deny.is_empty(), "nothing denied by default");
    }

    #[test]
    fn flags_parse() {
        let a = p(&["--bind", "0.0.0.0:7000", "--allow", "bbs.example:23", "--deny", "192.168.1.0/24", "--origin", "https://me.example", "--max-conns", "2"]).unwrap();
        assert_eq!(a.cfg.bind.port(), 7000);
        assert_eq!(a.cfg.dests.as_deref(), Some(&[("bbs.example".to_string(), 23)][..]));
        assert_eq!(a.cfg.policy.deny.len(), 1);
        assert!(a.cfg.origins.contains(&"https://me.example".to_string()));
        assert_eq!(a.cfg.max_conns, 2);
        assert!(p(&["--allow", "bbs.example"]).is_err());
        assert!(p(&["--bogus"]).is_err());
    }
}
