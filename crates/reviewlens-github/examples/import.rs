//! Importa un PR real con la sesion de gh del usuario y muestra un resumen.
//! Uso: cargo run -p reviewlens-github --example import -- <url-del-pr>

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let url = std::env::args().nth(1).expect("uso: import <url-del-pr>");
    let pr = match reviewlens_github::parse_pr_url(&url) {
        Ok(pr) => pr,
        Err(e) => return eprintln!("{}", e.message),
    };
    let gh = reviewlens_github::Gh::locate().expect("gh no encontrado");
    match gh.import(&pr).await {
        Ok(s) => {
            println!(
                "{} por {} ({} -> {})",
                s.meta.title,
                s.meta.author,
                &s.meta.base_sha[..7],
                &s.meta.head_sha[..7]
            );
            println!(
                "GitHub: {} archivos, +{} -{}",
                s.meta.changed_files, s.meta.additions, s.meta.deletions
            );
            let (a, d): (u32, u32) = s
                .files
                .iter()
                .fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
            println!(
                "Parser: {} archivos, +{a} -{d}, hash {}",
                s.files.len(),
                &s.diff_hash[..12]
            );
            for f in &s.files {
                println!(
                    "  {:?} {} (+{} -{}){}",
                    f.status,
                    f.display_path(),
                    f.additions,
                    f.deletions,
                    if f.binary { " binario" } else { "" }
                );
            }
        }
        Err(e) => eprintln!("{:?}: {}", e.code, e.message),
    }
}
