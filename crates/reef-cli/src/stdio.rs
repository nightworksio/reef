//! An MCP server served over an input and an output: a client's lines read,
//! each tool called on a task of its own, and what it answers written.
//!
//! There is nothing of Reef's in it. Lunarlight's `lunarlight-mcp-tokio` has
//! this under these names, and takes this file's place as it lands
//! (LUNARLIGHT-ADDITIONS, 2026-12-27).
//!
//! - Reading goes on while tools run, so a cancellation arrives, and several
//!   requests are worked on at once within the server's limits. The tools run
//!   on the runtime's other threads: it is to have some.
//! - A tool that panics fails its own request and no other.
//! - What waits to be written is bounded. While a client does not read, no
//!   further message of its is taken.
//! - At the end of the input what is under way is given a grace to end, and
//!   its answers are written. Told to stop, it ends at once: a tool stops
//!   where it next waits, so what it does between two waits is done whole.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io;
use std::pin::pin;
use std::time::Duration;

use lunarlight_mcp::stdio::{Lines, line, refused};
use lunarlight_mcp::{Ask, Error, Outcome, Reason, Server, Session, Step, Ticket};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::task::{AbortHandle, Id, JoinError, JoinSet};
use tokio::time::Instant;

/// How long what is under way at the end of the input is waited for, unless
/// somebody says.
const GRACE: Duration = Duration::from_secs(5);

/// How many bytes may wait to be written before no further message is taken.
/// What is under way then still answers, so as many answers may come beside
/// them as requests may be held.
const WAITING: usize = 256 * 1024;

/// How many bytes are read at once.
const CHUNK: usize = 8 * 1024;

/// Who calls a tool.
#[derive(Debug, Clone)]
pub(crate) struct Caller(());

/// How serving ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ended {
    /// The input ended, and what was under way with it.
    Input,
    /// It was told to stop.
    Stopped,
    /// The client closed its end.
    Closed,
}

/// Something whoever runs the server may want to know. None of it says what
/// a client sent or a tool answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Note {
    /// A tool panicked, and its request was answered as failed.
    Panicked,
    /// What a tool gave could not be written, for this reason, and its request
    /// was answered as failed.
    Unanswered(&'static str),
    /// So many requests were under way when the grace ended, and were cut off.
    Cut(usize),
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Panicked => f.write_str("a tool panicked; its request was answered as failed"),
            Self::Unanswered(why) => write!(
                f,
                "what a tool gave cannot be written ({why}); its request was answered as failed"
            ),
            Self::Cut(count) => write!(f, "{count} requests were cut off as the input ended"),
        }
    }
}

/// Why serving failed.
#[derive(Debug)]
pub(crate) struct ServeError {
    kind: &'static str,
    source: io::Error,
}

impl ServeError {
    fn of(kind: &'static str) -> impl FnOnce(io::Error) -> Self {
        move |source| Self { kind, source }
    }

    /// What failed: `signal`, `input` or `output`.
    pub(crate) const fn kind(&self) -> &'static str {
        self.kind
    }
}

impl fmt::Display for ServeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the {} failed: {}", self.kind(), self.source)
    }
}

impl std::error::Error for ServeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// What notes go to.
type Noting = Box<dyn Fn(&Note) + Send + Sync>;

/// A server, and how it is served.
pub(crate) struct Serve {
    server: Server,
    grace: Duration,
    noting: Noting,
}

impl Serve {
    /// `server`, served with a grace of five seconds, its notes written to the
    /// standard error.
    pub(crate) fn new(server: Server) -> Self {
        Self {
            server,
            grace: GRACE,
            noting: Box::new(|note| {
                use std::io::Write as _;
                // Nobody is left to tell where this cannot be written.
                let _ = writeln!(io::stderr(), "{note}");
            }),
        }
    }

    /// The same, giving what is under way at the end of the input `grace`.
    pub(crate) fn grace(self, grace: Duration) -> Self {
        Self { grace, ..self }
    }

    /// The same, handing its notes to `noting`.
    pub(crate) fn noting(self, noting: impl Fn(&Note) + Send + Sync + 'static) -> Self {
        Self {
            noting: Box::new(noting),
            ..self
        }
    }

    /// Serves over the process's standard input and output, each question
    /// answered by `answer`, until the input ends or a signal says stop.
    ///
    /// The runtime reads the standard input on a thread that nothing wakes, so
    /// whoever made the runtime shuts it down without waiting for it.
    ///
    /// # Errors
    ///
    /// As [`Serve::over`], and where the signals cannot be listened for.
    pub(crate) async fn stdio<A, F>(self, answer: A) -> Result<Ended, ServeError>
    where
        A: Fn(Ask, Caller) -> F,
        F: Future<Output = Outcome> + Send + 'static,
    {
        let stop = signalled().map_err(ServeError::of("signal"))?;
        let (input, output) = (tokio::io::stdin(), tokio::io::stdout());
        self.over(input, output, stop, answer).await
    }

    /// Serves one client, whose messages are the lines of `input`, writing to
    /// `output`, each question answered by `answer`, until `input` ends or
    /// `stop` is done.
    ///
    /// # Errors
    ///
    /// `input` that cannot be read, or `output` that cannot be written and was
    /// not closed.
    pub(crate) async fn over<I, O, S, A, F>(
        self,
        mut input: I,
        mut output: O,
        stop: S,
        answer: A,
    ) -> Result<Ended, ServeError>
    where
        I: AsyncRead + Unpin,
        O: AsyncWrite + Unpin,
        S: Future<Output = ()>,
        A: Fn(Ask, Caller) -> F,
        F: Future<Output = Outcome> + Send + 'static,
    {
        let grace = self.grace;
        let mut client = Client::new(self, answer);
        let mut stop = pin!(stop);
        let mut chunk = vec![0; CHUNK];
        // When what is under way is cut off, once the input ended.
        let mut deadline: Option<Instant> = None;
        // Whether what was written is still to be flushed.
        let mut unflushed = false;
        let ended = loop {
            client.take_in();
            if deadline.is_some() && client.is_done() && !unflushed {
                break Ok(Ended::Input);
            }
            tokio::select! {
                biased;
                () = &mut stop => break Ok(Ended::Stopped),
                put = put(&mut output, &client.waiting),
                    if unflushed || !client.waiting.is_empty() =>
                {
                    match put {
                        Ok(None) => unflushed = false,
                        Ok(Some(count)) if count > 0 => {
                            client.waiting.drain(..count);
                            unflushed = true;
                        }
                        failed => break unwritten(failed),
                    }
                }
                Some(done) = client.running.join_next_with_id() => client.done(done),
                read = input.read(&mut chunk), if deadline.is_none() && client.wants_more() => {
                    let Ok(count) = read else { break unread(read) };
                    if count == 0 {
                        client.arrived.extend(client.lines.finish());
                        deadline = Some(Instant::now() + grace);
                    } else {
                        let read = chunk.get(..count).unwrap_or_default();
                        client.arrived.extend(client.lines.feed(read));
                    }
                }
                () = until(deadline) => {
                    client.note(&Note::Cut(client.session.pending()));
                    break Ok(Ended::Input);
                }
            }
        };
        // Each stops where it next waits, and is waited for until it did.
        let _ = tokio::time::timeout(grace, client.running.shutdown()).await;
        ended
    }
}

/// Done at `deadline`, and never without one.
async fn until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

/// Writes of `waiting` what `output` takes, and how many bytes that was; or,
/// where nothing waits, flushes what was written.
async fn put(output: &mut (impl AsyncWrite + Unpin), waiting: &[u8]) -> io::Result<Option<usize>> {
    if waiting.is_empty() {
        return output.flush().await.map(|()| None);
    }
    output.write(waiting).await.map(Some)
}

/// How serving ends where the input does not read, as `failed` says: a client
/// that went away is an end, and no error.
fn unread(failed: io::Result<usize>) -> Result<Ended, ServeError> {
    match failed {
        Err(error) if !closed(&error) => Err(ServeError::of("input")(error)),
        _ => Ok(Ended::Closed),
    }
}

/// How serving ends where the output took nothing more, as `failed` says.
fn unwritten(failed: io::Result<Option<usize>>) -> Result<Ended, ServeError> {
    match failed {
        Err(error) if !closed(&error) => Err(ServeError::of("output")(error)),
        _ => Ok(Ended::Closed),
    }
}

/// Whether `error` says that the client closed its end.
fn closed(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset
    )
}

/// The one client, and what is under way for it.
struct Client<A> {
    serve: Serve,
    answer: A,
    session: Session,
    lines: Lines,
    /// The messages read and not taken yet: those of one chunk.
    arrived: VecDeque<Result<String, Error>>,
    /// What is still to be written.
    waiting: Vec<u8>,
    running: JoinSet<Outcome>,
    /// Which question each task answers, and how it is stopped.
    asked: HashMap<Id, (Ticket, AbortHandle)>,
}

impl<A, F> Client<A>
where
    A: Fn(Ask, Caller) -> F,
    F: Future<Output = Outcome> + Send + 'static,
{
    fn new(serve: Serve, answer: A) -> Self {
        Self {
            lines: Lines::new(serve.server.limits()),
            serve,
            answer,
            session: Session::new(),
            arrived: VecDeque::new(),
            waiting: Vec::new(),
            running: JoinSet::new(),
            asked: HashMap::new(),
        }
    }

    fn note(&self, note: &Note) {
        (self.serve.noting)(note);
    }

    /// Whether another message is taken: the client reads what it is written,
    /// and not too many tools it cancelled are still to stop.
    fn has_room(&self) -> bool {
        let most = self.serve.server.limits().most_pending();
        self.waiting.len() < WAITING && self.running.len() < most.saturating_mul(2)
    }

    /// Whether more is to be read: every message that arrived is taken, and
    /// there is room for another.
    fn wants_more(&self) -> bool {
        self.arrived.is_empty() && self.has_room()
    }

    /// Whether nothing is left to do for it.
    fn is_done(&self) -> bool {
        self.arrived.is_empty() && self.running.is_empty() && self.waiting.is_empty()
    }

    /// Takes the messages that arrived, while there is room.
    fn take_in(&mut self) {
        while self.has_room()
            && let Some(arrived) = self.arrived.pop_front()
        {
            match arrived {
                Ok(message) => self.take(&message),
                Err(error) => self.write(&refused(&error)),
            }
        }
    }

    /// Takes one message: writes what it is answered with at once, starts what
    /// it asks, and stops what it cancels.
    fn take(&mut self, message: &str) {
        for step in self.session.receive(&self.serve.server, message) {
            match step {
                Step::Reply(reply) => self.write(&reply),
                Step::Ask(asked) => {
                    let answering = (self.answer)(asked.ask().clone(), Caller(()));
                    let task = self.running.spawn(answering);
                    self.asked.insert(task.id(), (asked.ticket(), task));
                }
                other => {
                    let asked = self.asked.values();
                    let cancelled = asked.filter(|(asked, _)| other == Step::Cancelled(*asked));
                    cancelled.for_each(|(_, task)| task.abort());
                }
            }
        }
    }

    /// Writes the answer of a tool that ended. One that was cancelled has none.
    fn done(&mut self, done: Result<(Id, Outcome), JoinError>) {
        let (id, outcome) = match done {
            Ok((id, outcome)) => (id, outcome),
            Err(error) => {
                if error.is_panic() {
                    self.note(&Note::Panicked);
                }
                (error.id(), Outcome::Failed)
            }
        };
        let asked = self.asked.remove(&id).into_iter();
        asked.for_each(|(ticket, _)| self.answered(ticket, &outcome));
    }

    /// Writes `outcome`, the answer to the question of `ticket`.
    fn answered(&mut self, ticket: Ticket, outcome: &Outcome) {
        let server = &self.serve.server;
        let answered = match self.session.answer(server, ticket, outcome) {
            Err(error) if error.reason() != Reason::Unasked => {
                self.note(&Note::Unanswered(error.kind()));
                self.session.answer(server, ticket, &Outcome::Failed)
            }
            answered => answered,
        };
        if let Ok(Some(reply)) = answered {
            self.write(&reply);
        }
    }

    /// Adds `message` to what is to be written. A session writes none with a
    /// line end in it.
    fn write(&mut self, message: &str) {
        let line = line(message).unwrap_or_default();
        self.waiting.extend_from_slice(line.as_bytes());
    }
}

/// Done once the process is told to stop: by an interrupt, or as an
/// orchestrator stops one. It is listened for from now on.
#[cfg(unix)]
fn signalled() -> io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
    })
}

/// Done once the process is told to stop by ctrl-c, the one signal every
/// platform has.
#[cfg(not(unix))]
fn signalled() -> io::Result<impl Future<Output = ()>> {
    Ok(async {
        tokio::signal::ctrl_c().await.ok();
    })
}

#[cfg(test)]
mod tests;
