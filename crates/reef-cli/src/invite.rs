//! `reef invite`: whoever runs `reef serve` invites somebody, lists the
//! invites and revokes one, with the server's own environment and no session.
//! It is how the first person gets in where `reef.toml` names nobody.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use reef_auth::{Gate, Invite, Wanted};

use crate::serve;
use crate::server::{self, Stopped, refused};
use crate::translate::Environment;

/// How it is used.
pub(crate) const USAGE: &str = "reef invite [--config <file>] (--name <name> [--role <role>]… \
                                [--locale <tag>=<role>]… [--days <number>] | --list | --revoke <id>)";

/// What `reef invite` was asked.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Invite(Wanted),
    List,
    Revoke(String),
}

/// Does what `arguments` ask with the invites of the project at `root`.
pub(crate) fn invite(
    root: &Path,
    arguments: &[&str],
    environment: &Environment,
) -> Result<String, Stopped> {
    let (file, asked) = asked(arguments).map_err(|why| Stopped::Usage(why, USAGE))?;
    let config = server::configured(root, file)?;
    server::blocking(async {
        let (_, gate, _) = serve::opened(&config, environment).await?;
        done(&gate, asked).await
    })
}

/// The configuration `arguments` name, and what they ask.
fn asked<'a>(arguments: &[&'a str]) -> Result<(Option<&'a str>, Asked), String> {
    let known = [
        "--config", "--name", "--role", "--locale", "--days", "--revoke",
    ];
    let mut file = None;
    let (mut name, mut roles, mut days) = (None, Vec::new(), None);
    let mut locales: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut others = Vec::new();
    for (option, value) in server::options(arguments, &known, &["--list"])? {
        match option {
            "--config" => file = Some(value),
            "--name" => name = Some(value.to_owned()),
            "--role" => roles.push(value.to_owned()),
            "--locale" => {
                let (tag, role) = value
                    .split_once('=')
                    .ok_or_else(|| format!("`{value}` is no `<tag>=<role>`"))?;
                locales
                    .entry(tag.to_owned())
                    .or_default()
                    .push(role.to_owned());
            }
            "--days" => {
                let read = value.parse::<u16>();
                days = Some(read.map_err(|_| format!("`{value}` is no number of days"))?);
            }
            "--revoke" => others.push(Asked::Revoke(value.to_owned())),
            _ => others.push(Asked::List),
        }
    }
    let details = !roles.is_empty() || !locales.is_empty() || days.is_some();
    match (name, others.pop()) {
        (Some(name), None) => {
            let days = days.unwrap_or(Wanted::DAYS);
            let wanted = Wanted {
                name,
                roles,
                locales,
                days,
            };
            Ok((file, Asked::Invite(wanted)))
        }
        (None, Some(asked)) if others.is_empty() && !details => Ok((file, asked)),
        _ => Err("name one thing to do: `--name`, `--list` or `--revoke`".to_owned()),
    }
}

/// What came of `asked`.
async fn done(gate: &Gate, asked: Asked) -> Result<String, Stopped> {
    match asked {
        Asked::Invite(wanted) => {
            let (invite, link) = gate.host_invites(wanted).await.map_err(refused)?;
            Ok(format!(
                "{}\n\nIt signs {} in, as {}, until {}. Send it to them alone: whoever holds it \
                 is them. It is shown this once.",
                link.expose(),
                invite.name,
                invite.id,
                invite.until
            ))
        }
        Asked::List => {
            let listed = gate.host_lists().await.map_err(refused)?;
            if listed.is_empty() {
                return Ok("The project has no invites.".to_owned());
            }
            let mut said = String::new();
            for (invite, stands) in listed {
                line(&mut said, &invite, stands);
            }
            Ok(said)
        }
        Asked::Revoke(id) => {
            let invite = gate.host_revokes(&id).await.map_err(refused)?;
            Ok(format!(
                "{} ({}) is let in no more.",
                invite.name, invite.id
            ))
        }
    }
}

/// Writes `invite` to `said`, on a line of its own.
fn line(said: &mut String, invite: &Invite, stands: bool) {
    let everywhere = invite.roles.iter().map(ToString::to_string);
    let locales = invite.locales.iter();
    let each =
        locales.flat_map(|(tag, roles)| roles.iter().map(move |role| format!("{tag}={role}")));
    let roles: Vec<String> = everywhere.chain(each).collect();
    let state = if stands { "stands" } else { "ended" };
    // Writing to a text never fails.
    let _ = writeln!(
        said,
        "{}  {state} until {}  {}  {}, by {}",
        invite.id,
        invite.until,
        roles.join(" "),
        invite.name,
        invite.by
    );
}

#[cfg(test)]
mod tests;
