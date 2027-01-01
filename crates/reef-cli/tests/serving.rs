//! `reef edit`, `reef serve` and `reef invite`, as they are started: the
//! binary asked over its socket, and stopped as an orchestrator stops it.

#![cfg(test)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const PROJECT: &str = "[project]\nsource = \"en\"\nlocales = [\"nl\"]\n\n\
                       [[catalog]]\nformat = \"laravel-json\"\npath = \"lang/{locale}.json\"\n\n";

const URL: &str = "https://translate.example";

/// How long a command is waited for that is to end, or to say something.
const PATIENCE: Duration = Duration::from_secs(10);

/// A project in an empty directory of one test, with `more` in its
/// `reef.toml`.
fn project(test: &str, more: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(directory.join("lang")).unwrap();
    fs::write(directory.join("reef.toml"), format!("{PROJECT}{more}")).unwrap();
    fs::write(directory.join("lang/en.json"), "{\"Save\": \"Save\"}\n").unwrap();
    fs::write(directory.join("lang/nl.json"), "{}\n").unwrap();
    directory
}

/// A port nothing listens on.
fn free() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

/// `reef` in `directory` with `arguments`, and of the environment `with`
/// alone.
fn reef(directory: &Path, arguments: &[&str], with: &[(&str, &str)]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_reef"));
    command.args(arguments).current_dir(directory);
    for name in [
        "DATABASE_URL",
        "LISTEN",
        "PORT",
        "TRUSTED_PROXIES",
        "FORWARDED_HEADER",
    ] {
        command.env_remove(name);
    }
    command.envs(with.iter().copied());
    command
}

/// The exit code, and what was written to each stream, of a command that is
/// to end by itself: one that serves instead is stopped, and ends with none.
fn ran(
    directory: &Path,
    arguments: &[&str],
    with: &[(&str, &str)],
) -> (Option<i32>, String, String) {
    let mut command = reef(directory, arguments, with);
    let command = command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > PATIENCE {
            child.kill().unwrap();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let Output {
        status,
        stdout,
        stderr,
    } = child.wait_with_output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (status.code(), text(stdout), text(stderr))
}

/// A server that runs, and is stopped as it is dropped where the test did
/// not stop it.
struct Running {
    child: Child,
    port: u16,
}

impl Running {
    /// `command`, once it listens on `port`.
    fn start(mut command: Command, port: u16) -> Self {
        let child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut running = Self { child, port };
        for _ in 0..600 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return running;
            }
            assert_eq!(running.child.try_wait().unwrap(), None, "it stopped");
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("nothing listens on {port}");
    }

    /// The status, the headers and the body `request` is answered with: its
    /// method and path, each header on a line, and its body.
    fn asked(&self, line: &str, headers: &[&str], body: &str) -> (u16, String, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let length = body.len();
        let mut request = format!("{line} HTTP/1.1\r\nconnection: close\r\n");
        for header in headers {
            request.push_str(header);
            request.push_str("\r\n");
        }
        if length > 0 {
            request.push_str("content-type: application/json\r\n");
        }
        write!(stream, "{request}content-length: {length}\r\n\r\n{body}").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head.to_owned(), body.to_owned())
    }

    /// Stops it as an orchestrator does; its exit code, and what it said on
    /// its standard output.
    fn stop(mut self) -> (Option<i32>, String) {
        let id = self.child.id().to_string();
        let told = Command::new("kill").args(["-TERM", &id]).status().unwrap();
        assert!(told.success());
        let status = self.child.wait().unwrap();
        let mut said = String::new();
        let out = self.child.stdout.as_mut().unwrap();
        out.read_to_string(&mut said).unwrap();
        (status.code(), said)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn edit_serves_the_project_to_this_machine_until_it_is_stopped() {
    let engine = |id: &str, secret: &str| {
        format!(
            "[[engine]]\nid = \"{id}\"\nkind = \"llm\"\nprovider = \"anthropic\"\n\
             model = \"m\"\nsecret = \"{secret}\"\n"
        )
    };
    let engines = engine("claude", "NO_SUCH_KEY") + &engine("ready", "A_KEY");
    let directory = project("edit", &engines);
    let port = free();
    let key = [("A_KEY", "a-key-of-the-tests")];
    let command = reef(&directory, &["edit", "--port", &port.to_string()], &key);
    let running = Running::start(command, port);
    let here = format!("host: localhost:{port}");
    let (status, _, body) = running.asked("GET /api/queue?locale=nl", &[&here], "");
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"key\":\"Save\""), "{body}");

    // The editor, or the page of a binary built without one.
    let (status, head, page) = running.asked("GET /", &[&here], "");
    assert_eq!(status, 200, "{page}");
    assert!(head.contains("frame-ancestors 'none'"), "{head}");
    assert!(page.contains("<title>Reef</title>"), "{page}");

    let edit = r#"{"locale":"nl","path":"lang/nl.json","key":"Save","seen":"SEEN","texts":[{"when":"","text":"Opslaan"}]}"#;
    let message = "GET /api/message?locale=nl&path=lang/nl.json&key=Save";
    let (_, _, shown) = running.asked(message, &[&here], "");
    let seen = shown.split("\"version\":\"").nth(1);
    let seen = seen.map_or("-", |rest| rest.split('"').next().unwrap());
    let edit = edit.replace("SEEN", seen);
    let origin = format!("origin: http://localhost:{port}");
    let (status, _, body) = running.asked("PUT /api/message", &[&here, &origin], &edit);
    assert_eq!(status, 200, "{body}");
    let written = fs::read_to_string(directory.join("lang/nl.json")).unwrap();
    assert!(written.contains("\"Save\": \"Opslaan\""), "{written}");

    let (rebound, _, _) = running.asked("GET /api/project", &["host: attacker.example"], "");
    assert_eq!(rebound, 421);
    let (code, said) = running.stop();
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(code, Some(0));
    assert!(lines[0].contains("NO_SUCH_KEY"), "{said}");
    let serves = format!(
        "http://localhost:{port} serves this project to this machine alone; ctrl-c stops it."
    );
    assert_eq!(lines[1..], [serves]);
}

#[test]
fn edit_says_what_stops_it() {
    let directory = project("edit-stopped", "");
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let (code, _, err) = ran(&directory, &["edit", "--port", &port], &[]);
    assert_eq!(code, Some(1));
    assert!(
        err.starts_with(&format!("reef edit: port {port}: ")),
        "{err}"
    );
    let usage = "usage: reef edit [--config <file>] [--port <number>]\n";
    for (arguments, why) in [
        (["edit", "--port=0"], "`0` is no port"),
        (["edit", "--port"], "`--port` needs a value"),
        (["edit", "--open"], "`--open` is not an option of it"),
    ] {
        let expected = (Some(2), String::new(), format!("reef edit: {why}\n{usage}"));
        assert_eq!(ran(&directory, &arguments, &[]), expected);
    }
    let none = ran(&directory, &["edit", "--config", "none.toml"], &[]);
    assert_eq!(none.0, Some(1));
    assert!(
        none.2.starts_with("reef edit: none.toml cannot be read: "),
        "{}",
        none.2
    );
}

/// What `reef serve` is run with, beside its port.
fn environment(directory: &Path) -> Vec<(&'static str, String)> {
    let database = directory.join("reef.db");
    vec![
        ("DATABASE_URL", format!("sqlite:{}", database.display())),
        ("REEF_URL", URL.to_owned()),
        (
            "REEF_KEY",
            "a-key-of-the-tests-and-of-nothing-else".to_owned(),
        ),
    ]
}

fn borrowed<'v>(of: &'v [(&'static str, String)]) -> Vec<(&'v str, &'v str)> {
    of.iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect()
}

/// `reef serve` over `directory`, once it listens.
fn serving(directory: &Path, with: &[(&'static str, String)]) -> Running {
    let port = free();
    let mut with = with.to_vec();
    with.push(("LISTEN", format!("127.0.0.1:{port}")));
    Running::start(reef(directory, &["serve"], &borrowed(&with)), port)
}

/// The session's cookie `head` sets, as a browser sends it back.
fn cookie(head: &str) -> String {
    let set = head
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "));
    let pair = set.unwrap().split(';').next().unwrap();
    format!("cookie: {pair}")
}

#[test]
fn serve_lets_in_whom_the_command_line_invites_until_it_revokes_them() {
    let directory = project("serve", "");
    let with = environment(&directory);
    let env = borrowed(&with);
    let running = serving(&directory, &with);
    let origin = format!("origin: {URL}");
    let here = ["host: translate.example", origin.as_str()];
    assert_eq!(running.asked("GET /health", &here, "").2, "ok");
    assert_eq!(running.asked("GET /api/project", &here, "").0, 401);
    // Signing in is a page, so whoever is not signed in is shown it.
    assert_eq!(running.asked("GET /invite", &here, "").0, 200);
    assert_eq!(running.asked("GET /auth/none", &here, "").0, 404);

    let arguments = [
        "invite",
        "--name",
        "Eve",
        "--role=reviewer",
        "--locale",
        "nl=admin",
        "--days=2",
    ];
    let (code, said, err) = ran(&directory, &arguments, &env);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    let link = said.lines().next().unwrap();
    let token = link
        .strip_prefix("https://translate.example/invite#")
        .unwrap();
    let body = format!("{{\"token\":\"{token}\"}}");
    let (status, head, _) = running.asked("POST /auth/invite/open", &here, &body);
    assert_eq!(status, 204);
    let eve = cookie(&head);
    let signed = [here[0], here[1], eve.as_str()];
    let (status, head, _) = running.asked("GET /api/project", &signed, "");
    assert_eq!(status, 200);
    // What somebody signed in is answered is kept by nobody else.
    assert!(head.contains("cache-control: private, no-store"), "{head}");
    assert!(head.contains("content-security-policy: "), "{head}");

    let (_, listed, _) = ran(&directory, &["invite", "--list"], &env);
    let id = listed.split(' ').next().unwrap().to_owned();
    assert!(listed.contains("  stands until "), "{listed}");
    assert!(
        listed.ends_with("  reviewer nl=admin  Eve, by host\n"),
        "{listed}"
    );
    let revoked = ran(&directory, &["invite", "--revoke", &id], &env);
    assert_eq!(
        revoked,
        (
            Some(0),
            format!("Eve ({id}) is let in no more.\n"),
            String::new()
        )
    );
    assert_eq!(running.asked("GET /api/project", &signed, "").0, 401);
    let (_, listed, _) = ran(&directory, &["invite", "--list"], &env);
    assert!(listed.contains("  ended until "), "{listed}");
    let again = ran(&directory, &["invite", "--revoke", "invite-1"], &env);
    let none = "reef invite: REEF-AUTH-5: The project has no such invite.\n";
    assert_eq!(again, (Some(1), String::new(), none.to_owned()));
    assert_eq!(running.stop(), (Some(0), String::new()));
}

/// A mail server of one mail: what it was sent as the mail's data.
fn mailbox() -> (u16, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let taken = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut out = stream.try_clone().unwrap();
        let mut lines = BufReader::new(stream).lines();
        let mut mail = String::new();
        write!(out, "220 mail.example ready\r\n").unwrap();
        while let Some(Ok(line)) = lines.next() {
            let answer = match line.split(' ').next().unwrap() {
                "DATA" => {
                    write!(out, "354 go on\r\n").unwrap();
                    for line in lines.by_ref().map(Result::unwrap) {
                        if line == "." {
                            break;
                        }
                        mail.push_str(&line);
                        mail.push('\n');
                    }
                    "250 taken"
                }
                "QUIT" => "221 bye",
                _ => "250 mail.example",
            };
            write!(out, "{answer}\r\n").unwrap();
            if answer.starts_with("221") {
                break;
            }
        }
        mail
    });
    (port, taken)
}

#[test]
fn serve_mails_a_link_that_signs_in_whom_reef_toml_names() {
    let people = "[editor]\nauth = [\"magic-link\"]\n[editor.people.ada]\n\
                  email = \"ada@example.test\"\nroles = [\"admin\"]\n";
    let directory = project("serve-mail", people);
    let (port, mailed) = mailbox();
    let mut with = environment(&directory);
    with.extend([
        ("MAIL_THROUGH", "smtp".to_owned()),
        ("MAIL_FROM", "Reef <reef@example.test>".to_owned()),
        ("SMTP_HOST", "127.0.0.1".to_owned()),
        ("SMTP_PORT", port.to_string()),
        ("SMTP_SECURITY", "none".to_owned()),
    ]);
    let running = serving(&directory, &with);
    let origin = format!("origin: {URL}");
    let here = ["host: translate.example", origin.as_str()];
    let asked = running.asked("POST /auth/link", &here, r#"{"email":"ada@example.test"}"#);
    assert_eq!(asked.0, 202);
    // The link as its reader sees it, whatever the mail's encoding broke.
    let mail = mailed
        .join()
        .unwrap()
        .replace("=\n", "")
        .replace("=3D", "=");
    assert!(mail.contains("ada@example.test"), "{mail}");
    let link = mail
        .split("https://translate.example/sign-in?token=")
        .nth(1);
    let token = link.unwrap().split_whitespace().next().unwrap();
    let body = format!("{{\"token\":\"{token}\"}}");
    let (status, head, _) = running.asked("POST /auth/link/open", &here, &body);
    assert_eq!(status, 204);
    let ada = cookie(&head);
    let me = running.asked("GET /auth/me", &[here[0], here[1], &ada], "");
    assert_eq!(me.2, r#"{"id":"ada","roles":["admin"],"locales":{}}"#);
    assert_eq!(running.stop().0, Some(0));
}

/// How often each client that `X-Forwarded-For` names is answered a link by
/// `running` before it is told to wait, of the few it may ask for at once and
/// one more.
fn answered(running: &Running, clients: &[&str]) -> Vec<usize> {
    let origin = format!("origin: {URL}");
    let mut asked = 0;
    let mut links = |client: &str| {
        let from = format!("x-forwarded-for: {client}");
        let here = ["host: translate.example", origin.as_str(), from.as_str()];
        let took = (0..11).filter(|_| {
            // An address each, as each is held to a limit of its own too.
            asked += 1;
            let body = format!("{{\"email\":\"nobody-{asked}@example.test\"}}");
            running.asked("POST /auth/link", &here, &body).0 == 202
        });
        took.count()
    };
    clients.iter().map(|client| links(client)).collect()
}

#[test]
fn serve_takes_the_word_of_a_proxy_it_is_told_to_trust_for_who_asks_and_of_nobody_else() {
    let directory = project("serve-proxy", "[editor]\nauth = [\"magic-link\"]\n");
    let mut with = environment(&directory);
    with.extend([
        ("MAIL_THROUGH", "postmark".to_owned()),
        ("MAIL_FROM", "reef@example.test".to_owned()),
        ("POSTMARK_TOKEN", "a-key-of-the-tests".to_owned()),
    ]);
    let clients = ["192.0.2.1", "192.0.2.2"];
    let running = serving(&directory, &with);
    // All of it is one client's, whatever it says of itself.
    assert_eq!(answered(&running, &clients), [10, 0]);
    assert_eq!(running.stop().0, Some(0));

    fs::remove_file(directory.join("reef.db")).unwrap();
    with.extend([
        ("TRUSTED_PROXIES", "127.0.0.1".to_owned()),
        ("FORWARDED_HEADER", "X-Forwarded-For".to_owned()),
    ]);
    let running = serving(&directory, &with);
    assert_eq!(answered(&running, &clients), [10, 10]);
    assert_eq!(running.stop().0, Some(0));
}

#[test]
fn serve_and_invite_say_what_stops_them() {
    let directory = project("serve-stopped", "");
    let with = environment(&directory);
    let usage =
        "reef serve: `--port` is not an option of it\nusage: reef serve [--config <file>]\n";
    let stopped = ran(&directory, &["serve", "--port", "1"], &borrowed(&with));
    assert_eq!(stopped, (Some(2), String::new(), usage.to_owned()));
    let (code, _, err) = ran(&directory, &["serve"], &borrowed(&with[1..]));
    assert_eq!(code, Some(1));
    assert!(
        err.starts_with("reef serve: 1 setting cannot be used: DATABASE_URL is missing. "),
        "{err}"
    );
    let (code, _, err) = ran(&directory, &["invite", "--name", "Eve"], &borrowed(&with));
    assert_eq!(code, Some(1));
    assert_eq!(
        err,
        "reef invite: REEF-AUTH-4: An invite gives a role wherever it opens.\n"
    );
    let (code, _, err) = ran(&directory, &["invite", "--nick", "Eve"], &borrowed(&with));
    let wrong = "reef invite: `--nick` is not an option of it\nusage: reef invite ";
    assert!(code == Some(2) && err.starts_with(wrong), "{err}");
    let empty = ran(&directory, &["invite", "--list"], &borrowed(&with));
    assert_eq!(
        empty,
        (
            Some(0),
            "The project has no invites.\n".to_owned(),
            String::new()
        )
    );
}

#[test]
fn serve_says_what_it_does_without_and_names_no_address() {
    let more = "[editor]\nauth = [\"magic-link\"]\n[editor.people.ada]\n\
                email = \"ada@example.test\"\n\
                [[engine]]\nid = \"claude\"\nkind = \"llm\"\nprovider = \"anthropic\"\n\
                model = \"m\"\nsecret = \"NO_SUCH_KEY\"\n";
    let directory = project("serve-without", more);
    let mut with = environment(&directory);
    with.extend([
        ("MAIL_THROUGH", "smtp".to_owned()),
        ("MAIL_FROM", "reef@example.test".to_owned()),
        ("SMTP_HOST", "127.0.0.1".to_owned()),
        // Nothing listens there.
        ("SMTP_PORT", free().to_string()),
        ("SMTP_SECURITY", "none".to_owned()),
    ]);
    let mut running = serving(&directory, &with);
    let said = BufReader::new(running.child.stderr.take().unwrap()).lines();
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        said.map_while(Result::ok)
            .try_for_each(|line| tell.send(line))
    });
    let next = |what: &str| loop {
        let line = told.recv_timeout(PATIENCE).unwrap();
        if line.contains(what) {
            break line;
        }
    };
    let engine = next("NO_SUCH_KEY");
    assert!(engine.starts_with("reef serve: "), "{engine}");

    let origin = format!("origin: {URL}");
    let here = ["host: translate.example", origin.as_str()];
    let body = r#"{"email":"ada@example.test"}"#;
    // Whoever asked is told nothing of it.
    assert_eq!(running.asked("POST /auth/link", &here, body).0, 202);
    let unsent = next("was not sent");
    assert!(unsent.starts_with("reef serve: the mail `"), "{unsent}");
    assert!(!unsent.contains("ada"), "{unsent}");
    assert_eq!(running.stop().0, Some(0));
    // It is said once, and by its reason.
    let again: Vec<_> = told
        .iter()
        .filter(|line| line.contains("not sent"))
        .collect();
    assert_eq!(again, [""; 0]);
}

#[test]
fn serve_sends_a_browser_to_the_providers_reef_toml_offers() {
    let more = "[editor]\nauth = [\"github\", \"forgejo\"]\n[editor.github]\nclient_id = \"reef-1\"\n\
                [editor.forgejo]\nclient_id = \"reef-2\"\nurl = \"https://git.example\"\nconfirms_email = true\n";
    let directory = project("serve-providers", more);
    let mut with = environment(&directory);
    with.push(("REEF_GITHUB_SECRET", "s3cr3t-of-github".to_owned()));
    let (code, _, err) = ran(&directory, &["serve"], &borrowed(&with));
    assert_eq!(code, Some(1));
    assert!(err.contains("REEF_FORGEJO_SECRET is missing"), "{err}");

    with.push(("REEF_FORGEJO_SECRET", "s3cr3t-of-forgejo".to_owned()));
    let running = serving(&directory, &with);
    let here = ["host: translate.example"];
    let (status, _, ways) = running.asked("GET /auth/ways", &here, "");
    let providers = r#""providers":{"forgejo":"git.example","github":"GitHub"}"#;
    assert_eq!((status, ways.contains(providers)), (200, true), "{ways}");
    for (way, at) in [
        ("github", "https://github.com/login/oauth/authorize?"),
        ("forgejo", "https://git.example/login/oauth/authorize?"),
    ] {
        let (status, head, _) = running.asked(&format!("GET /auth/with/{way}"), &here, "");
        assert_eq!(status, 303);
        assert!(head.contains(&format!("location: {at}")), "{head}");
        assert!(head.contains("code_challenge_method=S256"), "{head}");
        assert!(!head.contains("s3cr3t"), "{head}");
    }
    let (_, head, _) = running.asked("GET /auth/with/github/back?code=c&state=s", &here, "");
    assert!(head.contains("location: /sign-in?refused=again"), "{head}");
    assert_eq!(running.stop(), (Some(0), String::new()));
}

#[test]
fn serve_stops_where_an_openid_provider_does_not_answer_and_invite_does_not_ask_it() {
    let issuer = format!("https://127.0.0.1:{}", free());
    let more = format!(
        "[editor]\nauth = [\"oidc\", \"invite\"]\n[editor.oidc]\nclient_id = \"reef-1\"\n\
         issuer = \"{issuer}\"\n"
    );
    let directory = project("serve-openid", &more);
    let mut with = environment(&directory);
    with.push(("REEF_OIDC_SECRET", "s3cr3t-of-oidc".to_owned()));
    let (code, _, err) = ran(&directory, &["serve"], &borrowed(&with));
    assert_eq!(code, Some(1));
    let said = format!("reef serve: nobody can sign in with `oidc`: `{issuer}` does not say how: ");
    assert!(err.starts_with(&said), "{err}");
    assert!(!err.contains("s3cr3t"), "{err}");
    let invite = ["invite", "--name", "Eve", "--role", "admin"];
    assert_eq!(ran(&directory, &invite, &borrowed(&with)).0, Some(0));
}

/// Eve, a translator who was invited to `running` of `directory`, signed in, and
/// the key she made for what `uses` says.
fn keyed(
    running: &Running,
    directory: &Path,
    with: &[(&'static str, String)],
    uses: &str,
) -> (String, String) {
    let origin = format!("origin: {URL}");
    let here = ["host: translate.example", origin.as_str()];
    let invite = ["invite", "--name", "Eve", "--role=translator"];
    let (code, said, err) = ran(directory, &invite, &borrowed(with));
    assert_eq!((code, err.as_str()), (Some(0), ""));
    let token = said.lines().next().unwrap().split('#').nth(1).unwrap();
    let body = format!("{{\"token\":\"{token}\"}}");
    let (_, head, _) = running.asked("POST /auth/invite/open", &here, &body);
    let eve = cookie(&head);
    let signed = [here[0], here[1], eve.as_str()];
    let wanted = format!("{{\"name\":\"Laptop\",\"uses\":[{uses}]}}");
    let (status, _, made) = running.asked("POST /api/keys", &signed, &wanted);
    assert_eq!(status, 201, "{made}");
    let secret = made.split("\"secret\":\"").nth(1).unwrap();
    let secret = secret.split('"').next().unwrap();
    (eve, format!("authorization: Bearer {secret}"))
}

/// What the tool `name` answers `arguments`, asked with the headers `with`.
fn called(running: &Running, name: &str, arguments: &str, with: &[&str]) -> (u16, String) {
    let named = format!("mcp-name: {name}");
    let mut headers = vec![
        "accept: application/json, text/event-stream",
        "mcp-protocol-version: 2026-07-28",
        "mcp-method: tools/call",
        named.as_str(),
    ];
    headers.extend(with);
    let call = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\
         \"name\":\"{name}\",\"arguments\":{arguments},\"_meta\":{{\
         \"io.modelcontextprotocol/protocolVersion\":\"2026-07-28\",\
         \"io.modelcontextprotocol/clientCapabilities\":{{}}}}}}}}"
    );
    let (status, _, body) = running.asked("POST /mcp", &headers, &call);
    (status, body)
}

const HERE: &str = "host: translate.example";

const CLOSE: &str = "{\"key\":\"Close\",\"text\":\"Close\"}";

#[test]
fn serve_opens_its_tools_to_whoever_carries_a_key_somebody_made() {
    let directory = project("serve-mcp", "[mcp]\nhttp = true\ntranslate = true\n");
    let with = environment(&directory);
    let running = serving(&directory, &with);
    let (eve, bearer) = keyed(&running, &directory, &with, "\"add\",\"translate\"");
    let add = |with: &[&str]| called(&running, "add", CLOSE, with);
    let english = || fs::read_to_string(directory.join("lang/en.json")).unwrap();
    let before = english();
    // Nobody is let in without a key, by a session, or by another name of it.
    assert_eq!(add(&[HERE]).0, 401);
    assert_eq!(add(&[HERE, eve.as_str()]).0, 401);
    assert_eq!(add(&["host: evil.example", bearer.as_str()]).0, 421);
    assert_eq!(english(), before);
    let (status, body) = add(&[HERE, bearer.as_str()]);
    assert_eq!(status, 200, "{body}");
    assert!(english().contains("\"Close\": \"Close\""), "{body}");
    // A key opens nothing of the editor.
    let (status, _, _) = running.asked("GET /api/project", &[HERE, bearer.as_str()], "");
    assert_eq!(status, 401);
    assert_eq!(running.stop(), (Some(0), String::new()));
}

#[test]
fn serve_opens_its_tools_without_an_engine_unless_translate_is_open() {
    let directory = project("serve-mcp-closed", "[mcp]\nhttp = true\n");
    let running = serving(&directory, &environment(&directory));
    assert_eq!(
        running
            .asked("POST /mcp", &["host: translate.example"], "{}")
            .0,
        401
    );
    assert_eq!(running.stop(), (Some(0), String::new()));
}

#[test]
fn serve_opens_its_tools_over_the_store_where_that_is_the_truth() {
    for (truth, fill, uses) in [("hybrid", "sync", "\"add\""), ("store", "import", "")] {
        let directory = project(&format!("serve-mcp-{truth}"), "[mcp]\nhttp = true\n");
        let toml = fs::read_to_string(directory.join("reef.toml")).unwrap();
        let kept = format!("truth = \"{truth}\"\nlayer = \"container\"\nlocales");
        fs::write(directory.join("reef.toml"), toml.replace("locales", &kept)).unwrap();
        let with = environment(&directory);
        let running = serving(&directory, &with);
        let (_, bearer) = keyed(&running, &directory, &with, uses);
        let headers = [HERE, bearer.as_str()];
        let search = |words: &str| {
            let words = format!("{{\"words\":\"{words}\"}}");
            called(&running, "search", &words, &headers).1
        };
        let empty = search("save");
        assert!(empty.contains(&format!("reef {fill}")), "{empty}");
        let filled = || {
            let (code, said, err) = ran(&directory, &[fill], &borrowed(&with));
            assert_eq!((code, err.as_str()), (Some(0), ""), "{said}");
        };
        filled();
        let found = search("save");
        assert!(found.contains("1 key was found."), "{found}");

        let english = || fs::read_to_string(directory.join("lang/en.json")).unwrap();
        let before = english();
        let (_, added) = called(&running, "add", CLOSE, &headers);
        let found = search("close");
        let adds = truth == "hybrid";
        assert_eq!(found.contains("1 key was found."), adds, "{added} {found}");
        assert_eq!(english(), before);
        filled();
        assert_eq!(english().contains("\"Close\": \"Close\""), adds);
        assert_eq!(running.stop(), (Some(0), String::new()));
    }
}

#[test]
fn serve_keeps_the_translations_in_the_store_where_that_is_the_truth() {
    let truth = PROJECT.replace(
        "locales",
        "truth = \"store\"\nlayer = \"container\"\nlocales",
    );
    let directory = project("serve-store", "");
    fs::write(directory.join("reef.toml"), truth).unwrap();
    let with = environment(&directory);
    let env = borrowed(&with);
    let running = serving(&directory, &with);
    let origin = format!("origin: {URL}");
    let here = ["host: translate.example", origin.as_str()];
    let invite = ["invite", "--name", "Eve", "--role=admin"];
    let (code, said, err) = ran(&directory, &invite, &env);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    let token = said.lines().next().unwrap().split('#').nth(1).unwrap();
    let body = format!("{{\"token\":\"{token}\"}}");
    let (_, head, _) = running.asked("POST /auth/invite/open", &here, &body);
    let eve = cookie(&head);
    let signed = [here[0], here[1], eve.as_str()];
    let queue = "GET /api/queue?locale=nl";
    let (status, _, body) = running.asked(queue, &signed, "");
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("Run `reef import`"), "{body}");

    let (code, said, err) = ran(&directory, &["import"], &env);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{said}");
    assert!(said.contains("1 message into the store"), "{said}");
    let (status, _, body) = running.asked(queue, &signed, "");
    assert_eq!(status, 200, "{body}");
    let seen = body.split("\"version\":\"").nth(1).unwrap();
    let seen = seen.split('"').next().unwrap();
    let edit = format!(
        r#"{{"locale":"nl","path":"lang/nl.json","key":"Save","seen":"{seen}","texts":[{{"when":"","text":"Opslaan"}}]}}"#
    );
    let (status, _, body) = running.asked("PUT /api/message", &signed, &edit);
    assert_eq!(status, 200, "{body}");
    let (_, _, body) = running.asked(queue, &signed, "");
    assert!(body.contains("Opslaan"), "{body}");
    let file = fs::read_to_string(directory.join("lang/nl.json")).unwrap();
    assert_eq!(file, "{}\n");
    assert_eq!(running.stop(), (Some(0), String::new()));
}
