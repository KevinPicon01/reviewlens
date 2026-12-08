//! Muestra lo que detecta el setup para cada agente del catalogo.
//! Uso: cargo run -p reviewlens-agents --example probe_agents

#[tokio::main(flavor = "current_thread")]
async fn main() {
    for info in reviewlens_agents::catalog::probe_all().await {
        println!(
            "{:<20} encontrado={} version={:?} sesion={:?} soportado={}\n  detalle: {:?}",
            info.name,
            info.tool.found,
            info.tool.version,
            info.logged_in,
            info.supported,
            info.tool.detail
        );
    }
}
