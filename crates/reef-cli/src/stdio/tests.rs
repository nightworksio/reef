use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use lunarlight_mcp::{Content, Info, Limits, Tool, ToolResult};
use tokio::io::{AsyncBufReadExt as _, BufReader, DuplexStream, ReadBuf, duplex};
use tokio::sync::Notify;

use super::*;

const HELLO: &str = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;

/// How long something is waited for that is to come.
const PATIENCE: Duration = Duration::from_secs(8);

/// What the tools of these tests are asked, and what they wait for.
#[derive(Default)]
struct Bench {
    /// Let go of by `free`.
    held: Notify,
    /// How many of `hold` are under way.
    holding: AtomicUsize,
    /// How many calls came in.
    calls: AtomicUsize,
    /// Whether `stuck` is let go of, and what says so.
    free: Mutex<bool>,
    freed: Condvar,
}

/// Counts what is held, also where it is dropped half way.
struct Holding(Arc<Bench>);

impl Drop for Holding {
    fn drop(&mut self) {
        self.0.holding.fetch_sub(1, Ordering::SeqCst);
    }
}

fn said(text: &str) -> Outcome {
    Outcome::Tool(ToolResult::new(vec![Content::text(text)]))
}

async fn answer(bench: Arc<Bench>, ask: Ask) -> Outcome {
    let Ask::Tool { name, .. } = ask else {
        panic!("only tools are offered");
    };
    bench.calls.fetch_add(1, Ordering::SeqCst);
    match name.as_str() {
        "hold" => {
            bench.holding.fetch_add(1, Ordering::SeqCst);
            let _holding = Holding(Arc::clone(&bench));
            bench.held.notified().await;
            said("held")
        }
        "free" => {
            bench.held.notify_waiters();
            said("freed")
        }
        // It never waits, so nothing stops it while it works.
        "work" => {
            let begun = std::time::Instant::now();
            while begun.elapsed() < Duration::from_millis(300) {
                std::hint::spin_loop();
            }
            said("worked")
        }
        // Nor does anything stop this one, until the test lets it go. What
        // else its thread was to do goes on.
        "stuck" => tokio::task::block_in_place(|| {
            let free = bench.free.lock().unwrap();
            let freed = bench
                .freed
                .wait_timeout_while(free, PATIENCE, |free| !*free);
            drop(freed.unwrap());
            said("let go")
        }),
        "panic" => panic!("as the test asks"),
        "wrong" => Outcome::NotFound,
        _ => said(&"x".repeat(100_000)),
    }
}

fn server() -> Server {
    let limits = Limits::new().pending(4).bytes(1_000);
    let server = Server::new(Info::new("test", "1"), limits);
    ["hold", "free", "work", "stuck", "panic", "wrong", "large"]
        .into_iter()
        .try_fold(server, |server, name| {
            server.tool(Tool::new(name, r#"{"type":"object"}"#))
        })
        .unwrap()
}

fn call(id: u32, tool: &str) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{tool}"}}}}"#)
}

fn cancel(id: u32) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","method":"notifications/cancelled","params":{{"requestId":{id}}}}}"#
    )
}

/// The client of a server that runs beside the test.
struct Client {
    input: Option<DuplexStream>,
    output: BufReader<DuplexStream>,
    stop: Arc<Notify>,
    bench: Arc<Bench>,
    notes: Arc<Mutex<Vec<Note>>>,
    served: tokio::task::JoinHandle<Result<Ended, ServeError>>,
}

impl Client {
    /// A client that said hello, of a server that gives `grace` and whose
    /// output holds `room` bytes until they are read.
    async fn new(grace: Duration, room: usize) -> Self {
        let (input, theirs) = duplex(64 * 1024);
        let (ours, output) = duplex(room);
        let (stop, bench) = (Arc::new(Notify::new()), Arc::new(Bench::default()));
        let notes = Arc::new(Mutex::new(Vec::new()));
        let (told, kept, asked) = (Arc::clone(&stop), Arc::clone(&notes), Arc::clone(&bench));
        let serve = Serve::new(server())
            .grace(grace)
            .noting(move |note| kept.lock().unwrap().push(*note));
        let served = tokio::spawn(async move {
            let stop = async move { told.notified().await };
            let answering = move |ask, _| answer(Arc::clone(&asked), ask);
            serve.over(theirs, ours, stop, answering).await
        });
        let mut client = Self {
            input: Some(input),
            output: BufReader::new(output),
            stop,
            bench,
            notes,
            served,
        };
        client.send(HELLO).await;
        assert!(client.reply().await.contains("serverInfo"));
        client
    }

    async fn send(&mut self, line: &str) {
        let input = self.input.as_mut().unwrap();
        input
            .write_all(format!("{line}\n").as_bytes())
            .await
            .unwrap();
    }

    /// The next reply, whole: an empty one where the output ended.
    async fn reply(&mut self) -> String {
        let mut line = String::new();
        let read = self.output.read_line(&mut line);
        tokio::time::timeout(PATIENCE, read).await.unwrap().unwrap();
        line
    }

    /// Waits until `bench` says so.
    async fn until(&self, holds: impl Fn(&Bench) -> bool) {
        let waited = async {
            while !holds(&self.bench) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(PATIENCE, waited).await.unwrap();
    }

    async fn holding(&self, count: usize) {
        self.until(|bench| bench.holding.load(Ordering::SeqCst) == count)
            .await;
    }

    fn notes(&self) -> Vec<Note> {
        self.notes.lock().unwrap().clone()
    }

    /// How serving ended, once the input did.
    async fn end(mut self) -> Ended {
        drop(self.input.take());
        self.ended().await.unwrap()
    }

    async fn ended(&mut self) -> Result<Ended, ServeError> {
        let served = tokio::time::timeout(PATIENCE, &mut self.served).await;
        served.unwrap().unwrap()
    }
}

/// How many calls came in to `bench`.
fn calls(bench: &Bench) -> usize {
    bench.calls.load(Ordering::SeqCst)
}

/// Runs `test` as `reef mcp` runs: the tools on threads of their own.
fn run(test: impl Future<Output = ()>) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build();
    runtime.unwrap().block_on(test);
}

const ROOM: usize = 1 << 20;

#[test]
fn requests_are_worked_on_at_once_and_answered_as_they_end() {
    run(async {
        let mut client = Client::new(PATIENCE, ROOM).await;
        client.send(&call(1, "hold")).await;
        client.send(&call(2, "hold")).await;
        client.holding(2).await;
        client
            .send(r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#)
            .await;
        assert_eq!(
            client.reply().await,
            "{\"jsonrpc\":\"2.0\",\"result\":{},\"id\":3}\n"
        );
        client.send(&call(4, "free")).await;
        let mut replies = Vec::new();
        for _ in 0..3 {
            replies.push(client.reply().await);
        }
        for id in [1, 2, 4] {
            let named = format!("\"id\":{id}}}\n");
            assert_eq!(replies.iter().filter(|r| r.ends_with(&named)).count(), 1);
        }
        assert_eq!(client.notes(), []);
        assert_eq!(client.end().await, Ended::Input);
    });
}

#[test]
fn a_cancelled_request_is_stopped_and_answered_no_more() {
    run(async {
        let mut client = Client::new(PATIENCE, ROOM).await;
        client.send(&call(1, "hold")).await;
        client.send(&call(2, "hold")).await;
        client.holding(2).await;
        client.send(&cancel(1)).await;
        client.holding(1).await;
        client.send(&call(3, "free")).await;
        let replies = client.reply().await + &client.reply().await;
        assert!(
            replies.contains("\"id\":2}") && replies.contains("\"id\":3}"),
            "{replies}"
        );
        // One that does not wait is heard to be cancelled while it works, and
        // what it gives comes to nothing.
        client.send(&call(4, "work")).await;
        client
            .until(|bench| bench.calls.load(Ordering::SeqCst) == 4)
            .await;
        client.send(&cancel(4)).await;
        client
            .send(r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#)
            .await;
        assert!(client.reply().await.contains("\"id\":5}"));
        drop(client.input.take());
        assert_eq!(client.reply().await, "");
        assert_eq!(client.notes(), []);
        assert_eq!(client.ended().await.unwrap(), Ended::Input);
    });
}

#[test]
fn a_tool_that_panics_fails_its_own_request_and_no_other() {
    run(async {
        let mut client = Client::new(PATIENCE, ROOM).await;
        client.send(&call(1, "hold")).await;
        client.holding(1).await;
        client.send(&call(2, "panic")).await;
        let failed = client.reply().await;
        assert!(
            failed.contains("\"code\":-32603") && failed.contains("\"id\":2}"),
            "{failed}"
        );
        assert!(!failed.contains("as the test asks"), "{failed}");
        client.send(&call(3, "free")).await;
        let replies = client.reply().await + &client.reply().await;
        assert!(
            replies.contains("held") && replies.contains("freed"),
            "{replies}"
        );
        assert_eq!(client.notes(), [Note::Panicked]);
        assert_eq!(client.end().await, Ended::Input);
    });
}

#[test]
fn what_a_tool_gives_that_is_no_answer_fails_its_request() {
    run(async {
        let mut client = Client::new(PATIENCE, ROOM).await;
        client.send(&call(1, "wrong")).await;
        let failed = client.reply().await;
        assert!(failed.contains("\"code\":-32603"), "{failed}");
        assert_eq!(client.notes(), [Note::Unanswered("mismatched")]);
    });
}

#[test]
fn a_line_that_is_no_message_is_answered_and_the_next_is_taken() {
    run(async {
        let mut client = Client::new(PATIENCE, ROOM).await;
        let long = "x".repeat(1_001);
        for (line, code) in [("{", -32700), (long.as_str(), -32600)] {
            client.send(line).await;
            let reply = client.reply().await;
            let expected = format!("\"code\":{code}");
            assert!(
                reply.contains(&expected) && reply.ends_with("\"id\":null}\n"),
                "{reply}"
            );
        }
        // The last line may lack its end.
        let input = client.input.as_mut().unwrap();
        input.write_all(call(1, "free").as_bytes()).await.unwrap();
        drop(client.input.take());
        assert!(client.reply().await.contains("freed"));
        assert_eq!(client.ended().await.unwrap(), Ended::Input);
    });
}

#[test]
fn a_client_that_does_not_read_is_asked_for_no_more_until_it_does() {
    run(async {
        let mut client = Client::new(PATIENCE, 1024).await;
        // Three answers of a hundred thousand bytes are more than may wait.
        for id in 1..=3 {
            client.send(&call(id, "large")).await;
            client.until(|bench| calls(bench) == id as usize).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        for id in 4..=6 {
            client.send(&call(id, "large")).await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(calls(&client.bench), 3);
        // Each is taken as the client reads, and the last are answered as they
        // end.
        let mut replies = Vec::new();
        for _ in 1..=6 {
            let reply = client.reply().await;
            replies.push(reply.rsplit(':').next().unwrap().to_owned());
        }
        replies.sort();
        assert_eq!(replies, ["1}\n", "2}\n", "3}\n", "4}\n", "5}\n", "6}\n"]);
        assert_eq!(calls(&client.bench), 6);
        assert_eq!(client.end().await, Ended::Input);
    });
}

#[test]
fn no_more_tools_that_are_still_to_stop_are_left_behind_than_twice_what_may_be_held() {
    run(async {
        let mut client = Client::new(PATIENCE, ROOM).await;
        // Eight are cancelled once they began, and none of them ends.
        for id in 1..=8 {
            client.send(&call(id, "stuck")).await;
            client.until(|bench| calls(bench) == id as usize).await;
            client.send(&cancel(id)).await;
        }
        for id in 9..=20 {
            client.send(&call(id, "stuck")).await;
        }
        client
            .send(r#"{"jsonrpc":"2.0","id":99,"method":"ping"}"#)
            .await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        let most = calls(&client.bench);
        *client.bench.free.lock().unwrap() = true;
        client.bench.freed.notify_all();
        assert_eq!(most, 8);
        // Those that waited are taken now, and answered.
        while !client.reply().await.contains("\"id\":99}") {}
    });
}

#[test]
fn what_is_under_way_as_the_input_ends_is_answered_within_the_grace() {
    run(async {
        let mut client = Client::new(PATIENCE, ROOM).await;
        client.send(&call(1, "work")).await;
        drop(client.input.take());
        assert!(client.reply().await.contains("worked"));
        assert_eq!(client.ended().await.unwrap(), Ended::Input);
        assert_eq!(client.notes(), []);

        let mut client = Client::new(Duration::from_millis(50), ROOM).await;
        client.send(&call(1, "hold")).await;
        client.holding(1).await;
        drop(client.input.take());
        assert_eq!(client.ended().await.unwrap(), Ended::Input);
        client.holding(0).await;
        assert_eq!(client.notes(), [Note::Cut(1)]);
        assert_eq!(client.reply().await, "");
    });
}

#[test]
fn told_to_stop_it_stops_what_is_under_way() {
    run(async {
        let mut client = Client::new(PATIENCE, ROOM).await;
        client.send(&call(1, "hold")).await;
        client.holding(1).await;
        client.stop.notify_one();
        assert_eq!(client.ended().await.unwrap(), Ended::Stopped);
        client.holding(0).await;
        assert_eq!(client.reply().await, "");
    });
}

#[test]
fn a_client_that_closes_the_output_ends_it() {
    run(async {
        let mut client = Client::new(PATIENCE, ROOM).await;
        client.output = BufReader::new(duplex(1).0);
        client.send(&call(1, "free")).await;
        assert_eq!(client.ended().await.unwrap(), Ended::Closed);
    });
}

/// An input and an output that fail as they are told.
struct Failing {
    read: Option<io::ErrorKind>,
    write: Result<usize, io::ErrorKind>,
    flush: Option<io::ErrorKind>,
}

impl AsyncRead for Failing {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
        into: &mut ReadBuf<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        if let Some(kind) = self.read {
            return std::task::Poll::Ready(Err(kind.into()));
        }
        into.put_slice(b"{\n");
        std::task::Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Failing {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
        from: &[u8],
    ) -> std::task::Poll<io::Result<usize>> {
        let write = self.write.map(|most| most.min(from.len()));
        std::task::Poll::Ready(write.map_err(Into::into))
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::task::Poll::Ready(self.flush.map_or(Ok(()), |kind| Err(kind.into())))
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
}

#[test]
fn an_input_or_an_output_that_fails_is_said() {
    use io::ErrorKind::{BrokenPipe, ConnectionReset, Other};
    run(async {
        let failing = |read, write, flush| Failing { read, write, flush };
        for (read, write, flush, expected) in [
            (Some(Other), Ok(9), None, Err("input")),
            (Some(ConnectionReset), Ok(9), None, Ok(Ended::Closed)),
            (None, Err(Other), None, Err("output")),
            (None, Err(BrokenPipe), None, Ok(Ended::Closed)),
            (None, Err(ConnectionReset), None, Ok(Ended::Closed)),
            (None, Ok(0), None, Ok(Ended::Closed)),
            (None, Ok(999), Some(Other), Err("output")),
            (None, Ok(999), Some(BrokenPipe), Ok(Ended::Closed)),
        ] {
            let served = Serve::new(server()).over(
                failing(read, Ok(1), None),
                failing(None, write, flush),
                std::future::pending(),
                |_, _| std::future::ready(Outcome::Failed),
            );
            let served = tokio::time::timeout(PATIENCE, served).await.unwrap();
            match (served, expected) {
                (Ok(ended), Ok(expected)) => assert_eq!(ended, expected),
                (Err(error), Err(kind)) => {
                    assert_eq!(error.kind(), kind);
                    let said = format!("the {kind} failed: other error");
                    assert_eq!(error.to_string(), said);
                    assert!(std::error::Error::source(&error).is_some());
                }
                (served, expected) => panic!("{served:?} and not {expected:?}"),
            }
        }
    });
}

#[test]
fn more_is_read_only_where_all_is_taken_and_there_is_room() {
    let serve = Serve::new(server()).grace(Duration::from_secs(1));
    assert_eq!(serve.grace, Duration::from_secs(1));
    let answer = |_, _| async { said("") };
    let mut client = super::Client::new(serve, answer);
    let room = |client: &super::Client<_>| (client.has_room(), client.wants_more());
    assert_eq!(room(&client), (true, true));
    client.waiting = vec![0; WAITING - 1];
    assert_eq!(room(&client), (true, true));
    client.waiting.push(0);
    assert_eq!(room(&client), (false, false));
    client.arrived.push_back(Ok(String::new()));
    assert_eq!(room(&client), (false, false));
    client.waiting.clear();
    assert_eq!(room(&client), (true, false));
}

#[test]
fn a_note_says_what_happened_and_nothing_of_a_request() {
    let said: Vec<String> = [Note::Panicked, Note::Unanswered("off_schema"), Note::Cut(2)]
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        said,
        [
            "a tool panicked; its request was answered as failed",
            "what a tool gave cannot be written (off_schema); its request was answered as failed",
            "2 requests were cut off as the input ended",
        ]
    );
    // By default a note is written to the standard error, and stops nothing.
    let serve = Serve::new(server());
    (serve.noting)(&Note::Panicked);
    assert_eq!(serve.grace, Duration::from_secs(5));
}
