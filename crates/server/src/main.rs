//! Dedicated server: runs one world instance.
//!
//! Usage: factory-server [--port 7878] [--name "World name"] [--data ./server-data] [--no-lan]

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;

use factory_server::net::{ServerConfig, serve};
use factory_shared::protocol::DEFAULT_PORT;

const USAGE: &str = "factory-server [--port PORT] [--name NAME] [--data DIR] [--no-lan]";

enum Command {
    Run(ServerConfig, u16),
    Help,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut port = std::env::var("FACTORY_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT);
    let mut name = std::env::var("FACTORY_WORLD_NAME").unwrap_or_else(|_| "Monde principal".into());
    let mut data = PathBuf::from(std::env::var("FACTORY_DATA").unwrap_or_else(|_| "server-data".into()));
    let mut discoverable = true;

    while let Some(a) = args.next() {
        match a.as_str() {
            "--port" => {
                port = args.next().and_then(|p| p.parse().ok()).ok_or("--port expects a port number")?;
            }
            "--name" => name = args.next().ok_or("--name expects a world name")?,
            "--data" => data = args.next().map(PathBuf::from).ok_or("--data expects a directory")?,
            "--no-lan" => discoverable = false,
            "-h" | "--help" => return Ok(Command::Help),
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    let config = ServerConfig {
        bind: SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
        world_name: name,
        save_path: Some(data.join("world.bin")),
        discoverable,
    };
    Ok(Command::Run(config, port))
}

fn run(config: ServerConfig, port: u16) -> std::io::Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(config.bind).await?;
        if let Some(ip) = factory_server::discovery::local_ipv4() {
            log::info!("LAN address: {ip}:{port}");
        }
        let (tx, rx) = tokio::sync::watch::channel(false);
        tokio::spawn(async move {
            let _ = tokio::signal::ctrl_c().await;
            let _ = tx.send(true);
        });
        serve(listener, config, rx).await;
        Ok(())
    })
}

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    match parse_args(std::env::args().skip(1)) {
        Ok(Command::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Command::Run(config, port)) => match run(config, port) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                log::error!("server failed: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter().map(|s| s.to_string()).collect::<Vec<_>>().into_iter()
    }

    #[test]
    fn parses_flags() {
        let Ok(Command::Run(c, port)) = parse_args(args(&["--port", "9000", "--name", "W", "--data", "d", "--no-lan"]))
        else {
            panic!("expected Run");
        };
        assert_eq!(port, 9000);
        assert_eq!(c.world_name, "W");
        assert_eq!(c.save_path, Some(PathBuf::from("d").join("world.bin")));
        assert!(!c.discoverable);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse_args(args(&["--port", "x"])).is_err());
        assert!(parse_args(args(&["--name"])).is_err());
        assert!(parse_args(args(&["--wat"])).is_err());
        assert!(matches!(parse_args(args(&["-h"])), Ok(Command::Help)));
    }
}
