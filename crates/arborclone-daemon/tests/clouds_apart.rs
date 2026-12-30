//! Clouds don't wait for each other (the round of 28 December, checks 10a
//! and 10b, D-131): the service took up the next steps only when all it had
//! begun were done, whichever cloud they were for. A Drime that said nothing
//! for two minutes held up a rename on Google Drive for as long, and an
//! upload of an hour would have done the same.
//!
//! The service's own loops run here against the stand-in clouds.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use arborclone_core::db::Db;
use arborclone_core::*;
use arborclone_daemon::loops;
use arborclone_provider_stub::StubProvider;
use arborclone_rclone::{MockRclone, RcloneApi};
use tokio::sync::Notify;

/// Longer than any step here takes, and far below what a silent cloud took.
const SOON: Duration = Duration::from_secs(4);

fn rp(s: &str) -> RelPath {
    RelPath::new(s).unwrap()
}

struct Two {
    _tmp: arborclone_testdir::TempDir,
    mock: MockRclone,
    stub: Arc<StubProvider>,
    eng: Arc<Engine>,
    wake: Arc<Notify>,
    /// The cloud that goes silent.
    quiet: Drive,
    /// The cloud that goes on answering.
    other: Drive,
    loops: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Two {
    fn drop(&mut self) {
        self.loops.iter().for_each(|l| l.abort());
    }
}

impl Two {
    async fn new() -> Two {
        let tmp = arborclone_testdir::tempdir().unwrap();
        let mock = MockRclone::new();
        for (r, files) in [("quiet", 6), ("other", 5)] {
            mock.add_remote(r);
            for i in 0..files {
                mock.put(
                    &format!("{r}:"),
                    &format!("docs/{i}.txt"),
                    format!("{r} {i}").as_bytes(),
                );
            }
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
                hot_poll_secs: Some(1),
                debounce_ms: 50,
                ..Default::default()
            },
            tmp.path().join("state"),
        );
        let quiet = eng.connect_remote("quiet", Some("Quiet")).await.unwrap();
        let other = eng.connect_remote("other", Some("Other")).await.unwrap();
        for d in [&quiet, &other] {
            eng.poll_drive(d.id).await.unwrap();
            for i in 0..3 {
                eng.handle_event(ProviderEvent::HydrationRequested {
                    drive: d.id,
                    path: rp(&format!("docs/{i}.txt")),
                })
                .unwrap();
            }
        }
        eng.run_until_idle(true, 50).await.unwrap();
        let wake = Arc::new(Notify::new());
        let loops = vec![tokio::spawn(loops::steps_loop(eng.clone(), wake.clone()))];
        Two {
            _tmp: tmp,
            mock,
            stub,
            eng,
            wake,
            quiet,
            other,
            loops,
        }
    }

    fn at(&self, d: &Drive, p: &str) -> PathBuf {
        self.stub.path_of(d, &rp(p))
    }

    fn tell(&self, e: ProviderEvent) {
        self.eng.handle_event(e).unwrap();
        self.wake.notify_one();
    }

    fn rename(&self, d: &Drive, from: &str, to: &str) {
        std::fs::rename(self.at(d, from), self.at(d, to)).unwrap();
        self.tell(ProviderEvent::LocalRenamed {
            drive: d.id,
            from: rp(from),
            to: rp(to),
        });
    }

    fn save(&self, d: &Drive, p: &str, text: &str) {
        std::fs::write(self.at(d, p), text).unwrap();
        self.tell(ProviderEvent::LocalModified {
            drive: d.id,
            path: rp(p),
        });
    }

    fn delete(&self, d: &Drive, p: &str) {
        std::fs::remove_file(self.at(d, p)).unwrap();
        self.tell(ProviderEvent::LocalDeleted {
            drive: d.id,
            path: rp(p),
        });
    }

    async fn soon(&self, what: &str, done: impl Fn() -> bool) {
        let t = Instant::now();
        while !done() {
            assert!(
                t.elapsed() < SOON,
                "{what}: not within {SOON:?}; {} call(s) wait for the silent cloud; steps: {:?}",
                self.mock.unanswered(),
                self.eng
                    .db
                    .ops(None)
                    .unwrap()
                    .iter()
                    .map(|o| format!("{} {} of drive {} {}", o.kind, o.path, o.drive_id, o.state))
                    .collect::<Vec<_>>()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// A rename, a new file, an edit, a delete and a restore on the cloud
    /// that answers, one after the other.
    async fn all_goes_on_at_the_other(&self) {
        let (o, m) = (&self.other, &self.mock);
        self.rename(o, "docs/0.txt", "docs/renamed.txt");
        self.soon("a rename", || {
            m.exists("other:", "docs/renamed.txt") && !m.exists("other:", "docs/0.txt")
        })
        .await;
        self.save(o, "docs/new.txt", "new");
        self.soon("a new file", || {
            m.get("other:", "docs/new.txt").as_deref() == Some(b"new")
        })
        .await;
        self.save(o, "docs/1.txt", "edited");
        self.soon("an edit", || {
            m.get("other:", "docs/1.txt").as_deref() == Some(b"edited")
        })
        .await;
        self.delete(o, "docs/2.txt");
        self.soon("a delete", || {
            self.eng
                .trash_list()
                .unwrap()
                .iter()
                .any(|t| t.path == rp("docs/2.txt"))
        })
        .await;
        let entries = self.eng.trash_list().unwrap();
        let id = entries.iter().find(|t| t.path == rp("docs/2.txt")).unwrap().id;
        self.eng.restore_trash(id, None).unwrap();
        self.wake.notify_one();
        self.soon("a restore", || {
            std::fs::read(self.at(o, "docs/2.txt")).is_ok_and(|b| b == b"other 2")
        })
        .await;
        assert_eq!(m.get("other:", "docs/2.txt").as_deref(), Some(&b"other 2"[..]));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_silent_cloud_holds_up_no_other() {
    let t = Two::new().await;
    t.mock.go_silent("quiet:", None);
    // More of its steps than run at a time.
    for i in 0..3 {
        t.rename(&t.quiet, &format!("docs/{i}.txt"), &format!("docs/{i} renamed.txt"));
    }
    for i in 0..5 {
        t.save(&t.quiet, &format!("docs/new {i}.txt"), "new");
    }
    t.soon("a step that waits for the silent cloud", || t.mock.unanswered() >= 4)
        .await;
    t.all_goes_on_at_the_other().await;
    assert!(t.mock.unanswered() >= 4, "the silent cloud was silent all along");
    // It answers again, and all of its own is done.
    t.mock.answer_again("quiet:");
    t.soon("the steps of the cloud that was silent", || {
        (0..3).all(|i| t.mock.exists("quiet:", &format!("docs/{i} renamed.txt")))
            && (0..5).all(|i| t.mock.exists("quiet:", &format!("docs/new {i}.txt")))
            && t.eng.db.ops(None).unwrap().is_empty()
    })
    .await;
    assert_eq!(t.mock.store("quiet:").files.len(), 6 + 5);
    assert!(t.eng.trash_list().unwrap().is_empty());
}

/// The cloud answers, but the upload takes long.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_long_upload_holds_up_no_other_cloud() {
    let t = Two::new().await;
    t.mock.set_upload_latency(60_000);
    t.save(&t.quiet, "docs/film.bin", "very large");
    t.soon("the upload", || t.mock.count("operations/copyfile") > 6).await;
    t.mock.set_upload_latency(0);
    t.all_goes_on_at_the_other().await;
    assert!(!t.mock.exists("quiet:", "docs/film.bin"), "still under way");
}

/// A cloud that is silent while it is looked at must not keep the open
/// folders of the others from being looked at.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn open_folders_are_looked_at_while_another_cloud_is_silent() {
    let mut t = Two::new().await;
    for d in [&t.quiet, &t.other] {
        t.eng
            .handle_event(ProviderEvent::FolderEnumerated {
                drive: d.id,
                path: rp("docs"),
            })
            .unwrap();
    }
    t.mock.go_silent("quiet:", None);
    let polling = loops::Polling::default();
    t.loops
        .push(tokio::spawn(loops::hot_loop(t.eng.clone(), t.wake.clone(), polling)));
    t.soon("the look at the silent cloud", || t.mock.unanswered() > 0).await;
    t.mock.put("other:", "docs/from the website.txt", b"new");
    t.soon("a new file in an open folder", || {
        t.eng
            .db
            .item(t.other.id, &rp("docs/from the website.txt"))
            .unwrap()
            .is_some()
    })
    .await;
}

/// "Refresh" for all drives, with one that says nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refresh_brings_in_what_the_others_have() {
    let t = Two::new().await;
    t.mock.go_silent("quiet:", None);
    t.mock.put("other:", "docs/from the website.txt", b"new");
    let (e, ids) = (t.eng.clone(), [t.quiet.id, t.other.id]);
    let refresh = tokio::spawn(async move { e.refresh(&ids, Duration::from_secs(5)).await });
    t.soon("the new file", || {
        t.eng
            .db
            .item(t.other.id, &rp("docs/from the website.txt"))
            .unwrap()
            .is_some()
    })
    .await;
    assert!(!refresh.is_finished());
    refresh.abort();
}

impl Two {
    /// `from`, which is only in the cloud, is moved from the folder of drive
    /// `a` to that of drive `b`.
    fn move_over(&self, a: &Drive, from: &str, b: &Drive, to: &str) {
        std::fs::rename(self.shown(a, from), self.shown(b, to)).unwrap();
        self.tell(ProviderEvent::LocalMovedOut {
            drive: a.id,
            path: rp(from),
        });
        self.tell(ProviderEvent::LocalMovedIn {
            drive: b.id,
            path: rp(to),
            from_drive: a.id,
            from: rp(from),
        });
    }

    /// Where a file that is only in the cloud is shown.
    fn shown(&self, d: &Drive, p: &str) -> PathBuf {
        let mut s = self.at(d, p).into_os_string();
        s.push(arborclone_provider_stub::STUB_EXT);
        s.into()
    }
}

/// A copy from a silent cloud to another one waits for the silent one. The
/// other steps of the cloud it goes to don't.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_from_a_silent_cloud_holds_up_nothing_else_where_it_goes() {
    let t = Two::new().await;
    t.mock.go_silent("quiet:", None);
    t.move_over(&t.quiet, "docs/4.txt", &t.other, "docs/moved.txt");
    t.soon("the copy", || t.mock.unanswered() > 0).await;
    t.all_goes_on_at_the_other().await;
    t.mock.answer_again("quiet:");
    t.soon("the copy", || {
        t.mock.get("other:", "docs/moved.txt").as_deref() == Some(b"quiet 4")
    })
    .await;
    assert!(t.mock.exists("quiet:", "docs/4.txt"));
}

/// Moved to a cloud that says nothing, then deleted where it was and the
/// Trash emptied: the original stays in its cloud until the copy is there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_trash_is_emptied_after_the_copy_that_was_asked_for_before() {
    let t = Two::new().await;
    // It is `other` that has the file, and `quiet` that it goes to.
    t.mock.go_silent("quiet:", None);
    t.move_over(&t.other, "docs/4.txt", &t.quiet, "docs/moved.txt");
    t.soon("the copy", || t.mock.unanswered() > 0).await;
    // Shown again where it was, and deleted there.
    t.soon("the original", || t.shown(&t.other, "docs/4.txt").exists())
        .await;
    std::fs::remove_file(t.shown(&t.other, "docs/4.txt")).unwrap();
    t.tell(ProviderEvent::LocalDeleted {
        drive: t.other.id,
        path: rp("docs/4.txt"),
    });
    t.soon("the Trash", || t.eng.trash_list().unwrap().len() == 1).await;
    t.eng.request_empty_trash().unwrap();
    t.wake.notify_one();
    t.all_goes_on_at_the_other().await;
    assert!(
        t.mock.exists("other:", "docs/4.txt"),
        "deleted from the cloud before it was copied"
    );
    t.mock.answer_again("quiet:");
    t.soon("the copy", || {
        t.mock.get("quiet:", "docs/moved.txt").as_deref() == Some(b"other 4")
    })
    .await;
    t.soon("emptying the Trash", || !t.mock.exists("other:", "docs/4.txt"))
        .await;
}

/// Renamed in a cloud that says nothing, then moved to another one: the copy
/// waits for the rename, which says what to copy.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_waits_for_the_rename_before_it() {
    let t = Two::new().await;
    t.mock.go_silent("quiet:", None);
    std::fs::rename(t.shown(&t.quiet, "docs/4.txt"), t.shown(&t.quiet, "docs/new name.txt")).unwrap();
    t.tell(ProviderEvent::LocalRenamed {
        drive: t.quiet.id,
        from: rp("docs/4.txt"),
        to: rp("docs/new name.txt"),
    });
    t.soon("the rename", || t.mock.unanswered() > 0).await;
    t.move_over(&t.quiet, "docs/new name.txt", &t.other, "docs/moved.txt");
    t.all_goes_on_at_the_other().await;
    t.mock.answer_again("quiet:");
    t.soon("the copy", || {
        t.mock.get("other:", "docs/moved.txt").as_deref() == Some(b"quiet 4")
    })
    .await;
    assert!(t.mock.exists("quiet:", "docs/new name.txt"));
    assert!(!t.mock.exists("quiet:", "docs/4.txt"));
}

/// Moved on to a third place before the first copy ran.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_waits_for_the_copy_before_it() {
    let t = Two::new().await;
    t.mock.go_silent("quiet:", None);
    t.move_over(&t.quiet, "docs/4.txt", &t.other, "docs/moved.txt");
    t.soon("the first copy", || t.mock.unanswered() > 0).await;
    t.mock.add_remote("third");
    t.mock.put("third:", "docs/x.txt", b"x");
    let third = t.eng.connect_remote("third", Some("Third")).await.unwrap();
    t.eng.poll_drive(third.id).await.unwrap();
    t.move_over(&t.other, "docs/moved.txt", &third, "docs/moved again.txt");
    t.all_goes_on_at_the_other().await;
    t.mock.answer_again("quiet:");
    t.soon("the second copy", || {
        t.mock.get("third:", "docs/moved again.txt").as_deref() == Some(b"quiet 4")
    })
    .await;
}
