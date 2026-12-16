//! Lista los hilos de revision de un PR (solo lectura).
//!
//! Uso: cargo run -p reviewlens-github --example threads -- owner repo numero [cuenta]

use reviewlens_core::{PrRef, apply_thread_states, group_threads};
use reviewlens_github::Gh;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let pr = PrRef {
        owner: a[0].clone(),
        repo: a[1].clone(),
        number: a[2].parse().unwrap(),
    };
    let mut gh = Gh::locate().unwrap();
    if let Some(login) = a.get(3) {
        gh = gh.with_account(login).unwrap();
    }
    let states = gh.thread_states(&pr).await.unwrap();
    let threads = apply_thread_states(
        group_threads(gh.list_review_comments(&pr).await.unwrap()),
        &states,
    );
    for t in threads {
        println!(
            "{}:{:?} {:?} outdated={} comentarios={} resuelto={} puede_resolver={} puede_reabrir={} nodo={}",
            t.path,
            t.line,
            t.side,
            t.outdated,
            t.comments.len(),
            t.resolved,
            t.can_resolve,
            t.can_unresolve,
            t.node_id.is_some()
        );
    }
}
