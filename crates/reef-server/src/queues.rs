//! The queues the server sends its work to, as every host names them.

use std::error::Error;

use lunarlight_crypto::Digest;
use lunarlight_queue::{Envelope, Message, Queue, QueueName};
use reef_store::Space;

use crate::assist::Retranslate;
use crate::hook::Pushed;

/// The hex digits of a project's hash in the names of its queues.
const DIGITS: usize = 16;

/// The queue of the pushes' runs, which nothing sends to yet: no hook is
/// mounted until something consumes it.
const PUSHES: &str = "pushes";

/// The queue of the translations asked for again.
const RETRANSLATIONS: &str = "retranslations";

/// The queues of one project.
#[derive(Debug, Clone)]
pub struct Queues {
    /// The queue each push's run is sent to.
    pub pushes: Queue<Pushed>,
    /// The queue each translation again is sent to.
    pub retranslations: Queue<Retranslate>,
}

/// The queues of the project `space`, each named after it: a database may
/// serve several projects, and a job of one is done by no server of another.
///
/// # Errors
///
/// None a project meets: a name is digits of a hash.
pub fn queues(space: &Space) -> Result<Queues, Box<dyn Error>> {
    Ok(Queues {
        pushes: queue(PUSHES, Pushed::EVENT, space)?,
        retranslations: queue(RETRANSLATIONS, Retranslate::EVENT, space)?,
    })
}

/// The queue `name` of the project `space`, whose messages are events of the
/// type `event`.
fn queue<T: Message>(name: &str, event: &str, space: &Space) -> Result<Queue<T>, Box<dyn Error>> {
    let hash = Digest::of(space.project()).hex();
    let project: String = hash.chars().take(DIGITS).collect();
    let name = QueueName::new(&format!("{name}-{project}"))?;
    let envelope = Envelope::new(&format!("/reef/{project}"), event)?;
    Ok(Queue::new(name, envelope))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_s_queues_are_no_other_project_s() {
        let named = |project: &str| {
            let of = queues(&Space::new(project)).unwrap();
            let pushes = (of.pushes.name().as_str(), of.pushes.envelope());
            let again = (
                of.retranslations.name().as_str(),
                of.retranslations.envelope(),
            );
            let name = pushes.0.strip_prefix("pushes-").unwrap().to_owned();
            assert_eq!(name.len(), DIGITS);
            assert_eq!(again.0, format!("retranslations-{name}"));
            for envelope in [pushes.1, again.1] {
                assert_eq!(envelope.source(), format!("/reef/{name}"));
            }
            assert_eq!(pushes.1.event_type(), Pushed::EVENT);
            assert_eq!(again.1.event_type(), Retranslate::EVENT);
            name
        };
        assert_eq!(named("App one/é"), named("App one/é"));
        assert_ne!(named("a"), named("b"));
    }
}
