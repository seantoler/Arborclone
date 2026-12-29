//! Refresh answers when what it found is done, also when the service's own
//! loop is doing it (D-135). On a busy machine Refresh now and then answered
//! while a file just deleted here was still on its way to the Trash, and
//! emptying the Trash right after deleted nothing.
//!
//! The service's own loop runs here against a stand-in cloud.

use std::sync::Arc;
use std::time::{Duration, Instant};

use arborclone_core::db::Db;
use arborclone_core::*;
use arborclone_daemon::loops;
use arborclone_provider_stub::StubProvider;
use arborclone_rclone::{MockRclone, RcloneApi};
use tokio::sync::Notify;

fn rp(s: &str) -> RelPath {
    RelPath::new(s).unwrap()
}

struct One {
    _tmp: arborclone_testdir::TempDir,
    mock: MockRclone,
    stub: Arc<StubProvider>,
    eng: Arc<Engine>,
    wake: Arc<Notify>,
    d: Drive,
    steps: tokio::task::JoinHandle<()>,
}

impl Drop for One {
    fn drop(&mut self) {
        self.steps.abort();
    }
}

impl One {
    /// A drive with `files` downloaded files, and the service's loop.
    async fn new(files: usize) -> One {
        let tmp = arborclone_testdir::tempdir().unwrap();
        let mock = MockRclone::new();
        mock.add_remote("cloud");
        for i in 0..files {
            mock.put("cloud:", &format!("docs/{i}.txt"), format!("file {i}").as_bytes());
        }
        let stub = Arc::new(StubProvider::new(
            tmp.path().join("Arborclone"),
            tmp.path().join("recycle"),
        ));
        let eng = Engine::new(
            Arc::new(Db::open(&tmp.path().join("state.db")).unwrap()),
            Arc::new(mock.clone()) as Arc<dyn RcloneApi>,
            stub.clone(),
            Arc::new(SystemClock),
            EngineSettings {
                debounce_ms: 50,
                ..Default::default()
            },
            tmp.path().join("state"),
        );
        let d = eng.connect_remote("cloud", Some("Cloud")).await.unwrap();
        eng.poll_drive(d.id).await.unwrap();
        for i in 0..files {
            eng.handle_event(ProviderEvent::HydrationRequested {
                drive: d.id,
                path: rp(&format!("docs/{i}.txt")),
            })
            .unwrap();
        }
        eng.run_until_idle(true, 50).await.unwrap();
        let wake = Arc::new(Notify::new());
        let steps = tokio::spawn(loops::steps_loop(eng.clone(), wake.clone()));
        One {
            _tmp: tmp,
            mock,
            stub,
            eng,
            wake,
            d,
            steps,
        }
    }

    fn here(&self, p: &str) -> std::path::PathBuf {
        self.stub.path_of(&self.d, &rp(p))
    }

    /// Wait until the service's loop is at a step for `p`.
    async fn under_way(&self, p: &str) {
        let t = Instant::now();
        while !self
            .eng
            .db
            .ops(Some("running"))
            .unwrap()
            .iter()
            .any(|o| o.path == rp(p))
        {
            assert!(t.elapsed() < Duration::from_secs(10), "no step for {p}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

/// The folder watcher reports the delete again and again while Refresh runs,
/// which puts the step off, and the service's loop takes steps up as well:
/// whoever does it, the file is in the Trash when Refresh answers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_deleted_here_is_in_the_trash_when_refresh_answers() {
    const FILES: usize = 150;
    let t = One::new(FILES).await;
    t.mock.set_latency(3);
    let mut late = Vec::new();
    for i in 0..FILES {
        let p = format!("docs/{i}.txt");
        std::fs::remove_file(t.here(&p)).unwrap();
        let (eng, wake, d, q) = (t.eng.clone(), t.wake.clone(), t.d.id, rp(&p));
        let watcher = tokio::spawn(async move {
            for _ in 0..12 {
                eng.handle_event(ProviderEvent::LocalDeleted {
                    drive: d,
                    path: q.clone(),
                })
                .unwrap();
                wake.notify_one();
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        });
        t.eng.refresh(&[t.d.id], Duration::from_secs(10)).await.unwrap();
        if !t.eng.trash_list().unwrap().iter().any(|e| e.path == rp(&p)) {
            late.push(p);
        }
        watcher.await.unwrap();
    }
    assert!(
        late.is_empty(),
        "not in the Trash yet when Refresh answered, {} of {FILES}: {late:?}",
        late.len()
    );
}

/// A new version from the cloud that the service's loop is downloading.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_download_the_service_began_is_done_when_refresh_answers() {
    let t = One::new(1).await;
    t.mock.put("cloud:", "docs/0.txt", b"a newer version");
    t.eng.poll_drive(t.d.id).await.unwrap();
    t.mock.set_latency(300);
    t.wake.notify_one();
    t.under_way("docs/0.txt").await;
    t.eng.refresh(&[t.d.id], Duration::from_secs(10)).await.unwrap();
    assert_eq!(std::fs::read(t.here("docs/0.txt")).unwrap(), b"a newer version");
}

/// A transfer that takes long keeps nobody waiting for it: Refresh answers
/// within seconds and says that something is still under way.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_long_download_the_service_began_does_not_hold_the_answer_up() {
    let t = One::new(1).await;
    t.mock.put("cloud:", "docs/0.txt", b"a newer version");
    t.eng.poll_drive(t.d.id).await.unwrap();
    t.mock.set_latency(60_000);
    t.wake.notify_one();
    t.under_way("docs/0.txt").await;
    let began = Instant::now();
    let r = t.eng.refresh(&[t.d.id], Duration::from_secs(30)).await.unwrap();
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(r.waiting > 0, "{r:?}");
}
