//! `reef edit`: the editor of the project in this directory, for whoever
//! uses this machine, with no sign-in.

use std::io::Write as _;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;

use lunarlight_moth_tokio::{Backend, Config as Process, Host};
use lunarlight_shown::Shown;
use reef_store::Space;

use crate::pages;
use crate::server::{self, Stopped, refused};
use crate::translate::Environment;

/// How it is used.
pub(crate) const USAGE: &str = "reef edit [--config <file>] [--port <number>]";

/// The port it listens on unless `--port` says.
const PORT: u16 = 7341;

/// Serves the project at `root` to this machine alone, until it is told to
/// stop.
pub(crate) fn edit(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
) -> Result<String, Stopped> {
    let usage = |why| Stopped::Usage(why, USAGE);
    let (mut file, mut port) = (None, PORT);
    let options = server::options(arguments, &["--config", "--port"], &[]);
    for (name, value) in options.map_err(usage)? {
        if name == "--config" {
            file = Some(value);
        } else {
            let read = value.parse().ok().filter(|port| *port != 0);
            port = read.ok_or_else(|| usage(format!("`{value}` is no port")))?;
        }
    }
    let config = server::configured(root, file)?;
    server::blocking(async {
        // Its queue is all the store it has: what people say and do is kept
        // where there is a store, as `reef serve` has one.
        let mut process = Process::new(Backend::Memory);
        process.listen = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let host = Host::open(process).await.map_err(refused)?;
        let space = Space::new("local");
        let csrf = reef_server::loopback(port).map_err(refused)?;
        let made = server::over((root, &space), config, environment, &host, csrf, None);
        let (server, unbuilt) = made.await?;
        let app = reef_server::app(server, None).map_err(refused)?;
        let app = reef_server::pages::on(app, pages::FILES).map_err(refused)?;
        let mut out = std::io::stdout();
        for why in unbuilt {
            let _ = writeln!(out, "{}", Shown(&why));
        }
        let _ = writeln!(
            out,
            "http://localhost:{port} serves this project to this machine alone; ctrl-c stops it."
        );
        let ended = host.serve(reef_server::local(app, port)).await;
        ended.map_err(|error| refused(format!("port {port}: {error}")))?;
        Ok(String::new())
    })
}
