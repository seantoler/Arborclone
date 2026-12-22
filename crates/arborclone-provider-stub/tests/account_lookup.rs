//! Which account a drive is signed in to (D-061), when the question fails
//! (D-074). Check 11 of the 12 Dec round: Drime was added back, the one
//! question asked at connect timed out ("error sending request"), and no
//! account was shown until the next start. A failed question is now asked
//! again from the background checks, with growing gaps; it never holds up
//! syncing and never shows an account that is not this sign-in's.

use std::sync::Arc;

use arborclone_core::db::Db;
use arborclone_core::*;
use arborclone_provider_stub::StubProvider;
use arborclone_rclone::{ErrorKind, MockRclone, RcloneApi};

struct W {
    _tmp: arborclone_testdir::TempDir,
    mock: MockRclone,
    _stub: Arc<StubProvider>,
    clock: Arc<TestClock>,
    eng: Arc<Engine>,
}

fn world() -> W {
    let tmp = arborclone_testdir::tempdir().unwrap();
    let mock = MockRclone::new();
    let stub = Arc::new(StubProvider::new(
        tmp.path().join("Arborclone"),
        tmp.path().join("recycle"),
    ));
    let clock = Arc::new(TestClock::new(1_000_000));
    let eng = Engine::new(
        Arc::new(Db::open(&tmp.path().join("state.db")).unwrap()),
        Arc::new(mock.clone()) as Arc<dyn RcloneApi>,
        stub.clone(),
        clock.clone(),
        EngineSettings::default(),
        tmp.path().join("state"),
    );
    W {
        _tmp: tmp,
        mock,
        _stub: stub,
        clock,
        eng,
    }
}

fn shown(w: &W, d: &Drive) -> Option<String> {
    w.eng.account_of(d).map(|a| a.name)
}

/// The background check of accounts, as the service runs it every few
/// seconds.
async fn background_check(w: &W) {
    w.eng.refresh_accounts_due().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_account_question_is_asked_again_later_and_never_holds_up_syncing() {
    let w = world();
    w.mock.add_remote("mine");
    w.mock.set_account("mine", "someone@example.com");
    w.mock.put("mine:", "notes.txt", b"hello");
    // The question at connect fails, as Drime's did in check 11.
    w.mock.fail_next("account", ErrorKind::Network, 1);
    let d = w.eng.connect_remote("mine", Some("Mine")).await.unwrap();
    assert_eq!(shown(&w, &d), None, "nothing is guessed");
    // Syncing goes on regardless.
    w.eng.sync_drive_now(d.id).await.unwrap();
    assert!(
        w.eng
            .db
            .item(d.id, &RelPath::new("notes.txt").unwrap())
            .unwrap()
            .is_some(),
        "the drive synced while its account was not known"
    );

    // Asked again on a later check, not only at the next start.
    w.clock.advance(20_000);
    background_check(&w).await;
    assert_eq!(shown(&w, &d).as_deref(), Some("someone@example.com"));
    // Once known, the background check asks nothing more.
    let asked = w.mock.count("account");
    w.clock.advance(3_600_000);
    background_check(&w).await;
    assert_eq!(w.mock.count("account"), asked);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_gaps_between_questions_grow_while_the_service_does_not_answer() {
    let w = world();
    w.mock.add_remote("mine");
    w.mock.set_account("mine", "someone@example.com");
    w.mock.fail_next("account", ErrorKind::Network, 100);
    let d = w.eng.connect_remote("mine", Some("Mine")).await.unwrap();
    // Every two seconds for ten minutes, as the service's loop runs.
    let mut asked_at = Vec::new();
    for s in (0..600).step_by(2) {
        let before = w.mock.count("account");
        background_check(&w).await;
        if w.mock.count("account") > before {
            asked_at.push(s);
        }
        w.clock.advance(2_000);
    }
    assert!(
        asked_at.len() >= 3 && asked_at.len() <= 8,
        "asked again with growing gaps, not every check: {asked_at:?}"
    );
    let gaps: Vec<i64> = asked_at.windows(2).map(|p| p[1] - p[0]).collect();
    assert!(gaps.windows(2).all(|g| g[1] >= g[0]), "the gaps grow: {asked_at:?}");
    assert_eq!(shown(&w, &d), None);
    // The service answers again: shown at the next question that is due.
    w.mock.clear_faults("account");
    w.clock.advance(30 * 60_000);
    background_check(&w).await;
    assert_eq!(shown(&w, &d).as_deref(), Some("someone@example.com"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_question_never_shows_another_sign_ins_account() {
    let w = world();
    w.mock.add_remote("mine");
    w.mock.add_remote("theirs");
    w.mock.set_account("mine", "someone@example.com");
    w.mock.set_account("theirs", "someone-else@example.com");
    let theirs = w.eng.connect_remote("theirs", Some("Theirs")).await.unwrap();
    assert_eq!(shown(&w, &theirs).as_deref(), Some("someone-else@example.com"));
    w.mock.fail_next("account", ErrorKind::Network, 100);
    let mine = w.eng.connect_remote("mine", Some("Mine")).await.unwrap();
    for _ in 0..20 {
        w.clock.advance(60_000);
        background_check(&w).await;
    }
    assert_eq!(shown(&w, &mine), None, "never another sign-in's account");
    assert_eq!(shown(&w, &theirs).as_deref(), Some("someone-else@example.com"));
}
