//! Taking over from the previous name, Synclone (D-078). Run by the
//! installer (`Arborclone.exe --take-over`), and again at every start of
//! the app and of its service, before anything opens the data folder; once
//! done, each run finds nothing to do.
//!
//! In this order:
//! 1. Synclone stops: its service is asked to stop over its own pipe, then
//!    whatever of it is still running is ended. From here on the two never
//!    run at the same time: nothing of Synclone is left to start.
//! 2. Its startup entry becomes this product's (on or off as it was).
//! 3. Its data folder moves (`arborclone_core::previous`).
//! 4. Its install goes: the entry in Installed apps, shortcuts, program
//!    files. Never its uninstaller, which would release the sync folder.
//!
//! The sync folder stays where it is (`folder.txt` moves with the data),
//! and its registration with Windows keeps its id; the provider updates its
//! display name and icon in place when it starts.
//!
//! Only an installed copy (a distribution build) does this on its own: a
//! developer build or a test never touches a Synclone on the computer it
//! runs on. Tests call [`take_over_with`] on places of their own.

use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use arborclone_core::previous::DataTakeOver;

/// What a take-over did, for the log.
#[derive(Debug, Default)]
pub struct Report {
    pub lines: Vec<String>,
    pub data: Option<DataTakeOver>,
}

impl Report {
    pub fn log(&self) {
        for l in &self.lines {
            tracing::info!("taking over from {}: {l}", arborclone_core::PREVIOUS_APP_NAME);
        }
    }

    /// Anything happened at all (for a quiet log on ordinary starts).
    pub fn did_something(&self) -> bool {
        !self.lines.is_empty()
    }
}

/// The installed copy's take-over, at its real places. `None` in a
/// developer or test build, or with the data folder overridden.
pub async fn take_over_if_installed() -> Result<Option<Report>> {
    if !arborclone_core::DISTRIBUTION {
        return Ok(None);
    }
    let Some(parent) = dirs::data_local_dir() else {
        return Ok(None);
    };
    #[cfg(windows)]
    let places = Some(arborclone_provider_windows::previous_install::Places::real());
    #[cfg(not(windows))]
    let places: Option<()> = None;
    let command = std::env::current_exe()
        .ok()
        .map(|p| format!("{} --background", p.display()));
    take_over_with(
        &parent,
        &crate::rpc::pipe_name_for(&arborclone_core::PREVIOUS_APP_NAME.to_lowercase()),
        places.as_ref(),
        command.as_deref(),
    )
    .await
    .map(Some)
}

#[cfg(windows)]
type Places = arborclone_provider_windows::previous_install::Places;
#[cfg(not(windows))]
type Places = ();

/// The take-over with every place given: `data_parent` holds both data
/// folders; `previous_pipe` is where the previous service listens;
/// `places` (Windows) its install; `startup_command` this product's
/// startup command (`None`: the startup entry is left as it is).
pub async fn take_over_with(
    data_parent: &Path,
    previous_pipe: &str,
    places: Option<&Places>,
    startup_command: Option<&str>,
) -> Result<Report> {
    let mut r = Report::default();
    // 1. Stop it: politely first, so its service lets go of the sync folder
    //    and its database cleanly.
    if crate::rpc::call(previous_pipe, "shutdown", serde_json::json!({}), &mut |_| {})
        .await
        .is_ok()
    {
        r.lines.push("asked its service to stop".into());
        let until = std::time::Instant::now() + Duration::from_secs(15);
        while std::time::Instant::now() < until && pipe_answers(previous_pipe).await {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    #[cfg(windows)]
    if let Some(p) = places {
        use arborclone_provider_windows::previous_install as pi;
        for s in pi::stop_previous(p, Duration::from_secs(20)) {
            r.lines.push(format!(
                "stopped {} (process {}){}",
                s.exe.display(),
                s.pid,
                if s.gone { "" } else { "; it has not exited yet" }
            ));
        }
        // 2. The startup entry.
        if let Some(cmd) = startup_command {
            match pi::move_startup_entry(p, cmd) {
                Ok(moved) => {
                    for m in moved {
                        r.lines.push(format!(
                            "its startup entry ({}) is now this app's, {}",
                            m.root,
                            if m.enabled { "on" } else { "off, as it was" }
                        ));
                    }
                }
                Err(e) => r.lines.push(format!("moving its startup entry: {e:#}")),
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (places, startup_command);
    // 3. The data. An error here stops the start: running on without the
    //    data would look like a first run.
    let parent = data_parent.to_path_buf();
    let data = tokio::task::spawn_blocking(move || arborclone_core::previous::take_over_data(&parent)).await??;
    match &data {
        DataTakeOver::Moved(m) => {
            r.lines.push(format!(
                "moved its settings and sync history ({} files, {} bytes) from {} to {}",
                m.files,
                m.bytes,
                m.from.display(),
                m.to.display()
            ));
            match &m.kept_as {
                Some(k) => r.lines.push(format!("the original is kept as {}", k.display())),
                None => r.lines.push(format!(
                    "the original stays at {} for now (still in use); it is set aside at the next start",
                    m.from.display()
                )),
            }
        }
        DataTakeOver::FinishedEarlierMove { kept_as } => r
            .lines
            .push(format!("the original data is kept as {}", kept_as.display())),
        DataTakeOver::NothingThere | DataTakeOver::AlreadyHere => {}
    }
    r.data = Some(data);
    // 4. Its install.
    #[cfg(windows)]
    if let Some(p) = places {
        use arborclone_provider_windows::previous_install as pi;
        if p.previous_installed() {
            let removed = pi::remove_previous_install(p);
            r.lines.extend(removed.done);
            r.lines
                .extend(removed.problems.into_iter().map(|e| format!("not removed: {e}")));
        }
    }
    // The note in the log: the moved data folder's own logs.
    if r.did_something() {
        let logs = data_parent.join(arborclone_core::APP_NAME).join("logs");
        let text: String = r
            .lines
            .iter()
            .map(|l| format!("{} {l}\n", chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ")))
            .collect();
        let _ = std::fs::create_dir_all(&logs).and_then(|_| {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(logs.join("take-over.log"))?
                .write_all(text.as_bytes())
        });
    }
    Ok(r)
}

async fn pipe_answers(pipe: &str) -> bool {
    #[cfg(windows)]
    {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(pipe) {
            Ok(_) => true,
            // ERROR_PIPE_BUSY: it is there, serving someone else.
            Err(e) => e.raw_os_error() == Some(231),
        }
    }
    #[cfg(not(windows))]
    {
        std::path::Path::new(pipe).exists()
    }
}
