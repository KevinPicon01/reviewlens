//! Analisis real de un PR sin interfaz, por el mismo camino que la app.
//!
//! Uso: cargo run -p reviewlens-app --example analyze_pr -- <url del PR> [--model haiku]
//! Usa una base temporal: no toca los datos de la app.

use reviewlens_agents::claude_code::ClaudeCode;
use reviewlens_app::{App, ClaudeRunner};
use reviewlens_github::{Gh, parse_pr_url};
use tokio_util::sync::CancellationToken;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let url = args.get(1).expect("falta la URL del PR");
    let model = args
        .iter()
        .position(|a| a == "--model")
        .and_then(|i| args.get(i + 1))
        .cloned();

    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store).with_work_dir(dir.path().join("work"));
    let pr = parse_pr_url(url).unwrap();
    let snapshot = Gh::locate().unwrap().import(&pr).await.unwrap();
    let snapshot = app.register_snapshot(snapshot).await.unwrap();
    println!(
        "{} archivos, head {}",
        snapshot.files.len(),
        &snapshot.meta.head_sha[..7]
    );

    let mut agent = ClaudeCode::locate().expect("claude");
    if let Some(model) = model {
        agent = agent.with_model(model);
    }
    let view = app.prepare_agent_view(&snapshot).await.unwrap();
    let cancel = CancellationToken::new();
    let started = std::time::Instant::now();
    let mut runner = ClaudeRunner::new(agent, view.path, cancel.clone());
    let analysis = app
        .analyze(
            &snapshot.id,
            &mut runner,
            view.warnings,
            &cancel,
            &mut |p| {
                println!("  progreso {p:?}");
            },
        )
        .await;
    let analysis = match analysis {
        Ok(a) => a,
        Err(e) => {
            eprintln!("FALLO: {:?} {}", e.code, e.message);
            std::process::exit(1);
        }
    };
    println!(
        "\n{:.0}s, cobertura {:?}",
        started.elapsed().as_secs_f32(),
        analysis.coverage
    );
    for w in &analysis.warnings {
        println!("aviso: {w}");
    }
    for b in &analysis.blocks {
        println!(
            "\n[{}] {} ({:?}, riesgo {:?}) fragmentos {:?}",
            b.id, b.title, b.category, b.risk, b.fragment_ids
        );
        println!("  intencion: {}", b.intent);
        println!("  alcance: {:?} ({})", b.scope, b.scope_reason);
        for r in &b.risk_reasons {
            println!("  razon: {r}");
        }
        for f in &b.findings {
            println!("  hallazgo: {f:?}");
        }
        for q in &b.questions {
            println!("  pregunta: {q}");
        }
    }
}
