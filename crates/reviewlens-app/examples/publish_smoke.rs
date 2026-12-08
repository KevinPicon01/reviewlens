//! Smoke real de publicacion (spec v5: solo en un repositorio de prueba autorizado).
//!
//! Uso: GH_TOKEN=... cargo run -p reviewlens-app --example publish_smoke -- <url> <ruta> <linea>
//! Publica una review COMMENT con un comentario anclado y uno general, por el mismo camino
//! que la app (vista previa, hash confirmado, verificacion del head). Luego verifica que el
//! mismo contenido no se publique dos veces.

use reviewlens_app::{App, GitHub};
use reviewlens_core::{DraftInput, ReviewEvent, Side};
use reviewlens_github::{Gh, parse_pr_url};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (url, path, line) = (&args[1], &args[2], args[3].parse::<u32>().unwrap());

    let dir = tempfile::tempdir().unwrap();
    let store = reviewlens_storage::Store::open(&dir.path().join("db.sqlite"))
        .await
        .unwrap();
    let app = App::new(store);
    let gh = Gh::locate().unwrap();
    println!("Identidad: {}", gh.account().await.unwrap());
    let pr = parse_pr_url(url).unwrap();
    let snapshot = app
        .register_snapshot(gh.import(&pr).await.unwrap())
        .await
        .unwrap();

    app.create_draft(
        &snapshot.id,
        DraftInput {
            path: Some(path.clone()),
            side: Side::Right,
            line: Some(line),
            start_line: None,
            body: "Smoke de ReviewLens: comentario anclado publicado desde la propia app. \
                   Pendiente: elegir la cuenta de gh por repositorio."
                .into(),
        },
    )
    .await
    .unwrap();
    app.create_draft(
        &snapshot.id,
        DraftInput {
            path: None,
            side: Side::Right,
            line: None,
            start_line: None,
            body: "Comentario general del smoke.".into(),
        },
    )
    .await
    .unwrap();

    let body = "Revision de prueba publicada por ReviewLens sobre su propio PR (smoke E4).";
    let preview = app
        .preview_review(&gh, &snapshot.id, ReviewEvent::Comment, body)
        .await
        .unwrap();
    println!(
        "Vista previa: {} comentario(s), hash {}, avisos {:?}",
        preview.comments.len(),
        &preview.payload_hash[..12],
        preview.warnings
    );

    let publication = app
        .publish_review(
            &gh,
            &snapshot.id,
            ReviewEvent::Comment,
            body,
            &preview.payload_hash,
        )
        .await;
    match publication {
        Ok(p) => println!(
            "Publicada: {:?} id {:?} {}",
            p.status,
            p.remote_id,
            p.html_url.unwrap_or_default()
        ),
        Err(e) => {
            eprintln!("FALLO: {:?} {}", e.code, e.message);
            std::process::exit(1);
        }
    }

    let again = app
        .publish_review(
            &gh,
            &snapshot.id,
            ReviewEvent::Comment,
            body,
            &preview.payload_hash,
        )
        .await;
    println!(
        "Segundo intento: {}",
        match again {
            Ok(_) => "PUBLICO DE NUEVO (mal)".to_string(),
            Err(e) => format!("rechazado: {}", e.message),
        }
    );
}
