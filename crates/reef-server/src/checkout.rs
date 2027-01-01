//! The project's files as a whole: which there are, and what an edit made of
//! several of them written, all or none.
//!
//! The files port reads and writes one file a call. What is said of several
//! at once is each host's own: a directory of the disk is walked and written a
//! file at a time by its one process ([`commit`]), and a branch of a forge is
//! listed at one commit and written as one.

use reef_engines::project::{Instead, Uncommitted, Written};
use reef_workflow::By;

#[cfg(doc)]
use reef_engines::project::commit;

/// The paths of the project's files could not be listed. Why is the host's to
/// say where whoever runs it reads: whoever translates can do nothing about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unlisted;

lunarlight_port::port! {
    /// The files of a project, as one thing.
    pub trait Checkout: Sync {
        /// The path of every file of the project now, from its root.
        fn paths(&self) -> impl Future<Output = Result<Vec<String>, Unlisted>> + Send => paths_boxed;

        /// What those of `paths` hold that are as well read together as one by
        /// one, each whether or not it is there. What is left out is read by
        /// itself, as all of them are where that costs nothing.
        fn together(&self, paths: &[String]) -> impl Future<Output = Instead> + Send => together_boxed;

        /// Writes every one of `written`, or none, each only where it still is
        /// what was read. `by` is who made it so, which a
        /// checkout that keeps a history may name there.
        ///
        /// # Errors
        ///
        /// [`Uncommitted`]: a file changed since, or one could not be written.
        fn commit(&self, written: &[Written], by: &By) -> impl Future<Output = Result<(), Uncommitted>> + Send => commit_boxed;
    }
    /// [`Checkout`] as a trait object, for a host that hands one over: every
    /// `Checkout` is one.
    pub trait DynCheckout;
}

#[cfg(test)]
mod tests {
    use std::future::ready;
    use std::sync::{Arc, Mutex};

    use http::Method;

    use super::*;
    use crate::testing::{DUTCH, ENGLISH, Sent, UNDONE, ask, config, files, host, problem, server};

    /// A checkout whose files cannot be listed, as a branch of a forge that is
    /// down.
    struct Away;

    impl Checkout for Away {
        fn paths(&self) -> impl Future<Output = Result<Vec<String>, Unlisted>> + Send {
            ready(Err(Unlisted))
        }

        fn together(&self, _: &[String]) -> impl Future<Output = Instead> + Send {
            ready(Instead::new())
        }

        fn commit(
            &self,
            _: &[Written],
            _: &By,
        ) -> impl Future<Output = Result<(), Uncommitted>> + Send {
            ready(Ok(()))
        }
    }

    /// A checkout that has one Dutch catalog at hand, and is asked for more.
    struct Near(Mutex<Vec<String>>);

    impl Checkout for Near {
        fn paths(&self) -> impl Future<Output = Result<Vec<String>, Unlisted>> + Send {
            ready(Ok(vec![
                "lang/en.json".to_owned(),
                "lang/nl.json".to_owned(),
            ]))
        }

        fn together(&self, paths: &[String]) -> impl Future<Output = Instead> + Send {
            self.0.lock().unwrap().extend_from_slice(paths);
            let dutch = br#"{"Bye": "Doei"}"#.to_vec();
            ready(Instead::from([("lang/nl.json".to_owned(), Some(dutch))]))
        }

        fn commit(
            &self,
            _: &[Written],
            _: &By,
        ) -> impl Future<Output = Result<(), Uncommitted>> + Send {
            ready(Ok(()))
        }
    }

    #[test]
    fn a_project_is_read_from_what_its_checkout_has_at_hand() {
        let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
        let mut server = server(config(""), &files, &Arc::new(Sent::default()));
        let near = Arc::new(Near(Mutex::default()));
        server.checkout = Arc::clone(&near) as _;
        let host = host(crate::app(server, None).unwrap().before(crate::Local));
        let bye = "/api/message?locale=nl&path=lang/nl.json&key=Bye";
        let (_, shown) = ask(&host, Method::GET, bye, "", &[]);
        assert!(shown.contains("Doei"), "{shown}");
        // What it did not have was read by itself: the English.
        assert!(
            shown.contains(r#""source":[{"when":"","text":"Bye"}]"#),
            "{shown}"
        );
        let asked = near.0.lock().unwrap().clone();
        assert!(asked.contains(&"lang/en.json".to_owned()), "{asked:?}");
        let record = ".reef/state/nl/lang/nl.json.jsonl";
        assert!(asked.contains(&record.to_owned()), "{asked:?}");
        let written = lunarlight_testkit::answered(near.commit(&[], &By::Reef));
        assert_eq!(written.unwrap(), Ok(()));
    }

    #[test]
    fn a_project_that_cannot_be_listed_is_not_shown_as_an_empty_one() {
        let files = files(&[("lang/en.json", ENGLISH), ("lang/nl.json", DUTCH)]);
        let mut server = server(config(""), &files, &Arc::new(Sent::default()));
        server.checkout = Arc::new(Away);
        let app = crate::app(server, None).unwrap().before(crate::Local);
        let host = host(app);
        let unread = problem(
            500,
            4,
            "The project could not be read",
            "The project's files could not be listed.",
            UNDONE,
            "Ask again; where it stays so, whoever runs the server reads why in its log.",
        );
        let queue = "/api/queue?locale=nl";
        assert_eq!(ask(&host, Method::GET, queue, "", &[]), unread);
        let bye = r#"{"locale":"nl","path":"lang/nl.json","key":"Bye","seen":"-","texts":[{"when":"","text":"Doei"}]}"#;
        assert_eq!(ask(&host, Method::PUT, "/api/message", bye, &[]), unread);
        // What it would write is nothing.
        let written = lunarlight_testkit::answered(Away.commit(&[], &By::Reef));
        assert_eq!(written.unwrap(), Ok(()));
        let held = lunarlight_testkit::answered(Away.together(&[]));
        assert!(held.unwrap().is_empty());
    }
}
