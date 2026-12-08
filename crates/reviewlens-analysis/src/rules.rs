//! Reglas deterministas de riesgo. Solo elevan y siempre dejan la razon.

use reviewlens_core::{Block, Fragment, LineKind, Risk, Snapshot};

const DEPENDENCY_FILES: &[&str] = &[
    "package.json",
    "pnpm-lock.yaml",
    "package-lock.json",
    "yarn.lock",
    "Cargo.toml",
    "Cargo.lock",
    "Gemfile",
    "Gemfile.lock",
    "go.mod",
    "go.sum",
    "requirements.txt",
    "pyproject.toml",
    "poetry.lock",
    "uv.lock",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "composer.json",
    "composer.lock",
];

const PERMISSION_WORDS: &[&str] = &[
    "auth",
    "permission",
    "ability",
    "abilities",
    "policy",
    "policies",
    "role",
    "acl",
    "capabilit",
    "sandbox",
    "security",
];
const MONEY_WORDS: &[&str] = &[
    "payment", "billing", "invoice", "payroll", "currency", "money", "pricing",
];
const DESTRUCTIVE_SQL: &[&str] = &[
    "drop table",
    "drop column",
    "truncate",
    "delete from",
    "drop_table",
    "remove_column",
    "drop_column",
    "rename_column",
    "change_column",
    "alter column",
];
const SECRET_MARKERS: &[&str] = &[
    "api_key",
    "apikey",
    "secret",
    "password",
    "passwd",
    "private_key",
];

struct Rule {
    risk: Risk,
    reason: &'static str,
}

fn path_has(path: &str, words: &[&str]) -> bool {
    let lower = path.to_lowercase();
    words.iter().any(|w| lower.contains(w))
}

fn is_sensitive_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    name.starts_with(".env")
        || name.ends_with(".pem")
        || name.ends_with(".key")
        || name.contains("credentials")
}

/// Eleva el riesgo del bloque segun rutas y lineas agregadas de sus fragmentos.
pub fn apply_rules(snapshot: &Snapshot, fragments: &[Fragment], block: &mut Block) {
    let mut hits: Vec<Rule> = Vec::new();
    for id in &block.fragment_ids {
        let Some(fragment) = fragments.iter().find(|f| &f.id == id) else {
            continue;
        };
        let Some(file) = snapshot.files.get(fragment.file_index as usize) else {
            continue;
        };
        let path = fragment.path.as_str();
        let added: Vec<String> = fragment
            .hunk_index
            .and_then(|hi| file.hunks.get(hi as usize))
            .map(|h| {
                h.lines
                    .iter()
                    .filter(|l| l.kind == LineKind::Add)
                    .map(|l| l.content.to_lowercase())
                    .collect()
            })
            .unwrap_or_default();

        let is_migration = path_has(path, &["migrat"]) || path.to_lowercase().ends_with(".sql");
        if is_migration
            && added
                .iter()
                .any(|l| DESTRUCTIVE_SQL.iter().any(|k| l.contains(k)))
        {
            hits.push(Rule {
                risk: Risk::High,
                reason: "Regla: migracion destructiva.",
            });
        }
        if path_has(path, PERMISSION_WORDS) {
            hits.push(Rule {
                risk: Risk::High,
                reason: "Regla: toca permisos, autenticacion o aislamiento.",
            });
        }
        if path_has(path, MONEY_WORDS) {
            hits.push(Rule {
                risk: Risk::High,
                reason: "Regla: toca dinero o pagos.",
            });
        }
        let secret_line = added.iter().any(|l| {
            l.contains("-----begin") && l.contains("private key")
                || SECRET_MARKERS.iter().any(|m| l.contains(m))
                    && (l.contains('=') || l.contains(':'))
        });
        if is_sensitive_file(path) || secret_line {
            hits.push(Rule {
                risk: Risk::High,
                reason: "Regla: posibles datos sensibles o secretos.",
            });
        }
        let name = path.rsplit('/').next().unwrap_or(path);
        if DEPENDENCY_FILES.contains(&name) {
            hits.push(Rule {
                risk: Risk::Medium,
                reason: "Regla: cambia dependencias.",
            });
        }
    }
    for hit in hits {
        if hit.risk > block.risk {
            block.risk = hit.risk;
        }
        if hit.risk >= Risk::Medium && !block.risk_reasons.iter().any(|r| r == hit.reason) {
            block.risk_reasons.push(hit.reason.into());
        }
    }
}
