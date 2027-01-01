//! What `reef doctor` says of the truth, the layer and the store together.

use lunarlight_doctor::{Finding, Location, Report};
use reef_config::{Backend, Config, Layer, Truth};

/// The id of the doctor's findings about where the truth is kept.
pub const ID: &str = "store";

const TITLE: &str = "Where the truth is kept";

/// Adds to `report` whether the layer `config` runs as can keep its truth in
/// its store, `config` being read from the file named `file`: each thing it
/// cannot serve, and the first layer that serves it.
///
/// - Workers KV is refused everywhere: it cannot compare and set, so it
///   cannot hold a record two people write.
/// - A backend runs on its own layer: none on `actions`, D1 or a Durable
///   Object on `serverless`, SQLite or Postgres on `container`. The serverless
///   and container layers keep drafts, reviews and the conflict queue in a
///   store, so they need one whatever the truth.
/// - `store` and `hybrid` truth need a store, which `actions` has none of.
/// - `sync_minutes` is a Worker's alone, which brings its store and the files
///   together by itself. It is a warning anywhere else, as nothing reads it.
pub fn check(file: &str, config: &Config, report: &mut Report) {
    let (truth, layer) = (config.truth, config.layer);
    let backend = config.store.backend(layer);
    let mut failed = false;
    let mut fail = |what: String, means: &str, fix: String| {
        failed = true;
        let finding = Finding::fail(what, means, fix).at(Location::in_file(file));
        report.push(ID, TITLE, finding);
    };
    if backend == Backend::WorkersKv {
        fail(
            format!("{} cannot keep Reef's state", backend_name(backend)),
            "It cannot compare and set, so two people's moves would overwrite each other unseen.",
            "set `[store] backend` to `d1` or `durable-object`".to_owned(),
        );
    } else if home(backend) != layer {
        let what = match backend {
            Backend::Files => format!("the `{}` layer needs a store", name(layer)),
            _ => format!(
                "the `{}` layer cannot keep its state in {}",
                name(layer),
                backend_name(backend)
            ),
        };
        fail(
            what,
            "Drafts, reviews and the conflict queue are kept in the layer's own store.",
            format!(
                "set `[store] backend` to {}, or run Reef as `{}`",
                served(layer),
                name(home(backend))
            ),
        );
    }
    let named = truth_name(truth);
    if truth != Truth::Files && layer == Layer::Actions {
        let means = if truth == Truth::Store {
            "Nothing would hold the messages the files are exported from."
        } else {
            "Nothing would hold what the files are kept in step with."
        };
        fail(
            format!("`{named}` truth needs a store, which the `actions` layer has none of"),
            means,
            "run Reef as `serverless` or `container`, or set `truth` to `files`".to_owned(),
        );
    }
    if !failed {
        let finding = Finding::ok(format!(
            "`{named}` truth is kept in {} on `{}`",
            backend_name(backend),
            name(layer)
        ));
        report.push(ID, TITLE, finding.at(Location::in_file(file)));
    }
    let synced = config.is_kept() && layer == Layer::Serverless;
    if config.store.sync_minutes.is_some() && !synced {
        let finding = Finding::warn(
            "nothing reads `[store] sync_minutes`",
            "Only a Worker reads it, which brings its store and the files together by itself, and \
             what is edited into a pull request where `[publish] into` says so.",
            "remove it, and run `reef sync`, `reef import` and `reef publish` where the project is \
             checked out",
        );
        report.push(ID, TITLE, finding.at(Location::in_file(file)));
    }
}

/// The layer `backend` runs on.
const fn home(backend: Backend) -> Layer {
    match backend {
        Backend::Files => Layer::Actions,
        Backend::D1 | Backend::DurableObject | Backend::WorkersKv => Layer::Serverless,
        Backend::Sqlite | Backend::Postgres => Layer::Container,
    }
}

/// The backends `layer` runs, as `[store] backend` writes them.
const fn served(layer: Layer) -> &'static str {
    match layer {
        Layer::Actions => "`files`",
        Layer::Serverless => "`d1` or `durable-object`",
        Layer::Container => "`sqlite` or `postgres`",
    }
}

const fn name(layer: Layer) -> &'static str {
    match layer {
        Layer::Actions => "actions",
        Layer::Serverless => "serverless",
        Layer::Container => "container",
    }
}

const fn truth_name(truth: Truth) -> &'static str {
    match truth {
        Truth::Files => "files",
        Truth::Store => "store",
        Truth::Hybrid => "hybrid",
    }
}

const fn backend_name(backend: Backend) -> &'static str {
    match backend {
        Backend::Files => "the files alone",
        Backend::Sqlite => "SQLite",
        Backend::Postgres => "Postgres",
        Backend::D1 => "D1",
        Backend::DurableObject => "a Durable Object",
        Backend::WorkersKv => "Workers KV",
    }
}
