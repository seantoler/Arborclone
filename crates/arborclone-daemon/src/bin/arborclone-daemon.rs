//! The Arborclone background service. Usually started by the tray app or by
//! `arborclonectl daemon`.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    arborclone_daemon::init_logging();
    arborclone_daemon::run_from_env().await
}
