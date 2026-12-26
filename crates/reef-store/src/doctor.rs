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
/// - `hybrid` truth waits for `lunarlight-merge`, on every layer.
/// - Workers KV is refused everywhere: it cannot compare and set, so it
///   cannot hold a record two people write.
/// - A backend runs on its own layer: none on `actions`, D1 or a Durable
///   Object on `serverless`, SQLite or Postgres on `container`. The serverless
///   and container layers keep drafts, reviews and the conflict queue in a
///   store, so they need one whatever the truth.
/// - `store` truth needs a store, which `actions` has none of.
/// - `files` truth on `serverless` waits for Reef's Worker to keep a branch's
///   files through `lunarlight-files-forge`: a Worker has no checkout.
pub fn check(file: &str, config: &Config, report: &mut Report) {
    let (truth, layer) = (config.truth, config.layer);
    let backend = config.store.backend(layer);
    let mut failed = false;
    let mut fail = |what: String, means: &str, fix: String| {
        failed = true;
        let finding = Finding::fail(what, means, fix).at(Location::in_file(file));
        report.push(ID, TITLE, finding);
    };
    if truth == Truth::Hybrid {
        fail(
            format!("`{}` truth waits for lunarlight-merge", truth_name(truth)),
            "No layer keeps the files and a store in step yet.",
            "set `truth` to `files` or `store` until the three-way merge lands".to_owned(),
        );
    }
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
    if truth == Truth::Store && layer == Layer::Actions {
        fail(
            "`store` truth needs a store, which the `actions` layer has none of".to_owned(),
            "Nothing would hold the messages the files are exported from.",
            "run Reef as `serverless` or `container`, or set `truth` to `files`".to_owned(),
        );
    }
    if truth == Truth::Files && layer == Layer::Serverless {
        fail(
            "`files` truth on Workers waits for Reef's Worker to keep a branch's files through \
             the forge"
                .to_owned(),
            "A Worker has no checkout, so the deployed editor cannot read the catalogs or commit \
             what is accepted.",
            "run Reef as `container`, or set `truth` to `store`".to_owned(),
        );
    }
    if !failed {
        let finding = Finding::ok(format!(
            "`{}` truth is kept in {} on `{}`",
            truth_name(truth),
            backend_name(backend),
            name(layer)
        ));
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
