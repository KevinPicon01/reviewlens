//! Diagnostico: cuentas de gh y acceso a un PR con cada una, sin cambiar la activa.
//!
//! Uso: cargo run -p reviewlens-github --example accounts -- [url del PR]

use reviewlens_github::{Gh, parse_pr_url};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let gh = Gh::locate().expect("gh");
    let pr = std::env::args()
        .nth(1)
        .map(|u| parse_pr_url(&u).expect("url"));
    for account in gh.accounts().await.expect("cuentas") {
        let label = if account.active { " (activa)" } else { "" };
        let access = match &pr {
            None => String::new(),
            Some(pr) => {
                let with = gh.clone().with_account(&account.login).expect("login");
                match with.pr_meta(pr).await {
                    Ok(meta) => format!(": ve el PR \"{}\"", meta.title),
                    Err(e) => format!(": {:?}", e.code),
                }
            }
        };
        println!("{}{label}{access}", account.login);
    }
}
