//! The ledger on a real Postgres server, which CI hands in as
//! `REEF_TEST_POSTGRES`; elsewhere this runs only where it is set:
//!
//! ```text
//! docker run --rm -d -p 5432:5432 -e POSTGRES_PASSWORD=reef postgres:17-alpine
//! export REEF_TEST_POSTGRES='postgres://postgres:reef@127.0.0.1/postgres?sslmode=disable'
//! cargo nextest run -p reef-store --features postgres
//! ```

// The server is named in the environment, as CI names its service.
#![expect(
    clippy::disallowed_methods,
    reason = "a test is handed its server through the environment"
)]

use lunarlight_secret::Secret;
use lunarlight_store::{Kv as _, SqlKv};
use lunarlight_store_postgres::{Options, Postgres};
use reef_store::{Space, StoreLedger};

use crate::suite::suite;

const URL: &str = "REEF_TEST_POSTGRES";

#[tokio::test]
async fn the_store_passes_it_over_postgres() {
    let url = std::env::var(URL).ok().filter(|url| !url.is_empty());
    assert!(
        url.is_some() || std::env::var_os("CI").is_none(),
        "{URL} is not set, and CI runs this against its Postgres service"
    );
    let Some(url) = url else {
        return;
    };
    let address = Secret::named(URL, url);
    let sql = Postgres::connect(&address, &Options::default())
        .await
        .expect("the server");
    // The store of these tests alone, emptied of what a run before left.
    let kv = SqlKv::new(sql, "reef-store-tests");
    kv.lay_out().await.expect("its table");
    for key in kv.keys(&[]).await.expect("its keys") {
        if let Some(held) = kv.get(&key).await.expect("a value") {
            kv.delete_if(&key, held.versionstamp)
                .await
                .expect("removed");
        }
    }
    suite(&StoreLedger::new(kv, Space::new("app"))).await;
}
