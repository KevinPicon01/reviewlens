//! Lista los hilos de revision de un PR (solo lectura).
//!
//! Uso: cargo run -p reviewlens-github --example threads -- owner repo numero

use reviewlens_core::{PrRef, group_threads};
use reviewlens_github::Gh;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let pr = PrRef {
        owner: a[0].clone(),
        repo: a[1].clone(),
        number: a[2].parse().unwrap(),
    };
    let gh = Gh::locate().unwrap();
    let threads = group_threads(gh.list_review_comments(&pr).await.unwrap());
    for t in threads {
        println!(
            "{}:{:?} {:?} outdated={} comentarios={}",
            t.path,
            t.line,
            t.side,
            t.outdated,
            t.comments.len()
        );
    }
}
