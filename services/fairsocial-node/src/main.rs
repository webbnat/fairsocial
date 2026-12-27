// SPDX-License-Identifier: AGPL-3.0-or-later

use fairsocial_node::{router, AppState};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();
    let country = std::env::var("FAIRSOCIAL_COUNTRY").unwrap_or_else(|_| "au".into());
    let bind = std::env::var("FAIRSOCIAL_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let db_path = std::env::var("FAIRSOCIAL_DB_PATH").unwrap_or_else(|_| "fairsocial.db".into());
    let state = AppState::open(&country, &db_path)?;
    let app = router(state);
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("fairsocial-node listening on {bind} for country {country}");
    axum::serve(listener, app).await?;
    Ok(())
}
