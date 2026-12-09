//! Sincroniza la bandeja real con todas las cuentas de gh (solo lectura).
//!
//! Uso: cargo run -p reviewlens-app --example inbox

use reviewlens_app::App;
use reviewlens_github::Gh;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store);
    let started = std::time::Instant::now();
    let inbox = app.sync_inbox_now(&Gh::locate().unwrap()).await.unwrap();
    println!(
        "{} PRs en {:.1}s",
        inbox.entries.len(),
        started.elapsed().as_secs_f32()
    );
    for w in &inbox.warnings {
        println!("aviso: {w}");
    }
    for e in inbox.entries.iter().take(8) {
        println!(
            "{}/{}#{} [{}] {:?} bot={} draft={} via {}",
            e.item.owner,
            e.item.repo,
            e.item.number,
            e.item.updated_at,
            e.reasons,
            e.item.author_is_bot,
            e.item.is_draft,
            e.account
        );
    }
}
