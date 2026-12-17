//! Adaptador de GitHub mediante `gh` CLI.
//!
//! La autenticacion la gestiona `gh`: este crate nunca lee ni guarda tokens. Todos los
//! procesos se ejecutan sin shell, con argumentos validados, timeout y salida acotada.

pub mod gh;
pub mod images;
pub mod pr_url;

pub use gh::{Gh, validate_login};
pub use pr_url::parse_pr_url;
pub use reviewlens_process::{exec, tools};
