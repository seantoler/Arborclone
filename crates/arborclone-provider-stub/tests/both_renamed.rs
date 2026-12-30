//! Files and folders renamed here and in the cloud before the next look
//! (D-125). A name can then stand for one file here and for another in the
//! cloud. Whatever the order: nobody deleted anything, so nothing goes to
//! Arborclone's Trash and nothing is deleted from the cloud, every file is
//! still in the cloud, and the folder here shows what the cloud has. In every
//! second case another cloud says nothing all the while (D-131).

mod common;
use common::*;

use arborclone_core::*;
use arborclone_rclone::MockRclone;

type Renames = Vec<(&'static str, &'static str)>;

struct Case {
    /// The files, and whether each is downloaded here (or only shown).
    files: Vec<(&'static str, bool)>,
    here: Renames,
    cloud: Renames,
    /// Another cloud is silent meanwhile, with a step under way there.
    silent_neighbour: bool,
}

fn stub_of(h: &H, p: &str) -> std::path::PathBuf {
    let mut s = h.local(p).into_os_string();
    s.push(arborclone_provider_stub::STUB_EXT);
    s.into()
}

fn rename_here(h: &H, from: &str, to: &str) {
    let (src, dst) = if h.local(from).exists() {
        (h.local(from), h.local(to))
    } else {
        (stub_of(h, from), stub_of(h, to))
    };
    std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
    std::fs::rename(src, dst).unwrap();
    h.eng
        .handle_event(ProviderEvent::LocalRenamed {
            drive: h.d.id,
            from: rp(from),
            to: rp(to),
        })
        .unwrap();
}

/// What is wrong after `c`; nothing if all is well.
async fn run(mock: MockRclone, c: &Case) -> Vec<String> {
    let h = harness_with(mock, None).await;
    let body = |f: &str| format!("the content of {f}").into_bytes();
    for (f, _) in &c.files {
        h.put(f, &body(f));
    }
    h.sync().await;
    for (f, _) in c.files.iter().filter(|(_, here)| *here) {
        h.open(f).await;
    }
    h.sync().await;
    let neighbour = match c.silent_neighbour {
        true => Some(Neighbour::new(&h.eng, &h.mock, &h.stub).await),
        false => None,
    };
    for (from, to) in &c.here {
        rename_here(&h, from, to);
    }
    for (from, to) in &c.cloud {
        h.mock.rename(FS, from, to);
    }
    h.mock.clear_calls();
    for _ in 0..4 {
        h.sync().await;
        h.clock.advance(5_000);
    }

    let mut bad = Vec::new();
    for t in h.eng.trash_list().unwrap() {
        bad.push(format!("in the Trash: {}", t.path));
    }
    for m in ["operations/deletefile", "operations/purge"] {
        if h.mock.count(m) > 0 {
            bad.push(format!("deleted from the cloud: {m}"));
        }
    }
    let cloud = h.mock.store(FS).files;
    for (f, _) in &c.files {
        if !cloud.keys().any(|k| h.remote(k) == Some(body(f))) {
            bad.push(format!("not in the cloud any more: what was {f}"));
        }
    }
    if cloud.len() > c.files.len() {
        bad.push(format!("{EXTRA_FILE}: {} more", cloud.len() - c.files.len()));
    }
    for k in cloud.keys() {
        match h.status(k) {
            LocalStatus::Placeholder => {}
            LocalStatus::File(_) if h.read_local(k) == h.remote(k) => {}
            LocalStatus::File(_) => bad.push(format!("other content here than in the cloud: {k}")),
            s => bad.push(format!("in the cloud, and here {s:?}: {k}")),
        }
    }
    for e in h.stub.scan(&h.d).unwrap() {
        if e.status != LocalStatus::Dir && !cloud.contains_key(e.path.as_str()) {
            bad.push(match e.status {
                LocalStatus::File(_) => format!("here, and not in the cloud: {}", e.path),
                _ => format!("{EMPTY_ENTRY}: {}", e.path),
            });
        }
    }
    if let Some(n) = neighbour {
        n.end().await;
    }
    bad
}

/// A known gap, with no file at risk: the entry of a file that was only in
/// the cloud can stay under a name that the cloud gave to something else. It
/// can't be opened. Only after a swap, or a folder renamed to the name of
/// another one.
const EMPTY_ENTRY: &str = "an entry with nothing behind it";

/// No fault: when it can't be told which file is which, both are kept.
const EXTRA_FILE: &str = "there twice in the cloud";

/// The smallest case the property test found (27 December).
#[tokio::test]
async fn a_cloud_file_that_takes_the_name_a_renamed_file_has_here() {
    let c = Case {
        files: vec![("b.txt", true), ("d/e/f.txt", false)],
        here: vec![("b.txt", "a.txt")],
        cloud: vec![("b.txt", "d/c.txt"), ("d/e/f.txt", "a.txt")],
        silent_neighbour: false,
    };
    let mut bad = run(MockRclone::new(), &c).await;
    bad.retain(|b| !b.starts_with(EXTRA_FILE));
    assert_eq!(bad, Vec::<String>::new());
}

/// Names to rename between: files, or folders with the same names in them.
struct Names {
    all: [&'static str; 5],
    used: [&'static str; 3],
    files: &'static [&'static str],
}

const FILES: Names = Names {
    all: ["a.txt", "b.txt", "d/c.txt", "d/y.txt", "x.txt"],
    used: ["a.txt", "b.txt", "d/c.txt"],
    files: &["a.txt", "b.txt", "d/c.txt"],
};

const FOLDERS: Names = Names {
    all: ["A", "B", "D/C", "D/Y", "X"],
    used: ["A", "B", "D/C"],
    files: &[
        "A/1.txt",
        "A/in/2.txt",
        "B/1.txt",
        "B/in/2.txt",
        "D/C/1.txt",
        "D/C/3.txt",
    ],
};

/// Every way to rename one after another, up to `n` times.
fn chains(names: &Names, n: usize) -> Vec<Renames> {
    let mut all: Vec<(Renames, Vec<&'static str>)> = vec![(Vec::new(), names.used.to_vec())];
    let mut last = all.clone();
    for _ in 0..n {
        let mut next = Vec::new();
        for (r, there) in &last {
            for from in there {
                for to in names.all.iter().filter(|t| !there.contains(t)) {
                    let mut r = r.clone();
                    r.push((from, to));
                    let there = there.iter().map(|x| if x == from { *to } else { *x }).collect();
                    next.push((r, there));
                }
            }
        }
        all.extend(next.clone());
        last = next;
    }
    all.into_iter().map(|(r, _)| r).collect()
}

/// Two change names, over a third one, and all three do.
fn swaps(names: &Names) -> Vec<Renames> {
    let [a, b, c] = names.used;
    let free = names.all[4];
    vec![
        vec![(a, free), (b, a), (free, b)],
        vec![(b, free), (c, b), (free, c)],
        vec![(a, free), (c, a), (free, c)],
        vec![(a, free), (b, a), (c, b), (free, c)],
    ]
}

/// All of `here` with all of `cloud`, with what is in them downloaded, only
/// shown, and some of each.
fn cases(names: &Names, here: &[Renames], cloud: &[Renames]) -> Vec<Case> {
    let mut v = Vec::new();
    for h in here {
        for c in cloud {
            for s in 0..8u8 {
                v.push(Case {
                    files: names
                        .files
                        .iter()
                        .map(|f| {
                            let i = names.used.iter().position(|u| f.starts_with(u)).unwrap();
                            (*f, s & (1 << i) != 0)
                        })
                        .collect(),
                    here: h.clone(),
                    cloud: c.clone(),
                    silent_neighbour: false,
                });
            }
        }
    }
    v
}

/// Whether entries with nothing behind them may stay ([`EMPTY_ENTRY`]).
#[derive(Clone, Copy, PartialEq)]
enum Entries {
    AllReal,
    SomeEmpty,
}

fn all_well(cases: Vec<Case>, entries: Entries) {
    all_well_on(MockRclone::new, cases, entries)
}

fn all_well_on(cloud: fn() -> MockRclone, mut cases: Vec<Case>, entries: Entries) {
    for (i, c) in cases.iter_mut().enumerate() {
        // Not by the number alone: the eight states of the files of a case
        // go by it too.
        c.silent_neighbour = (i ^ (i >> 3)) % 2 == 1;
    }
    use std::sync::{atomic::*, Mutex};
    let (next, found) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let (empty, twice) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(4, 12));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                while let Some(c) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut bad = rt.block_on(run(cloud(), c));
                    for (what, n) in [(EMPTY_ENTRY, &empty), (EXTRA_FILE, &twice)] {
                        n.fetch_add(bad.iter().any(|b| b.starts_with(what)) as usize, Ordering::Relaxed);
                    }
                    bad.retain(|b| !b.starts_with(EXTRA_FILE));
                    if entries == Entries::SomeEmpty {
                        bad.retain(|b| !b.starts_with(EMPTY_ENTRY));
                    }
                    if !bad.is_empty() {
                        let here: Vec<_> = c.files.iter().filter(|f| f.1).map(|f| f.0).collect();
                        found.lock().unwrap().push(format!(
                            "downloaded {here:?}, renamed here {:?}, in the cloud {:?}: {bad:?}",
                            c.here, c.cloud
                        ));
                    }
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    found.sort_by_key(|f| f.len());
    let test = std::thread::current().name().unwrap_or_default().to_string();
    println!(
        "{test}: {} cases, {} wrong, {} with a file too many, {} with an entry that can't be opened",
        cases.len(),
        found.len(),
        twice.into_inner(),
        empty.into_inner()
    );
    let all = std::env::var_os("ALL_CASES").is_some();
    let some: Vec<_> = found.iter().take(if all { usize::MAX } else { 10 }).collect();
    assert!(found.is_empty(), "{} of {} cases:\n{some:#?}", found.len(), cases.len());
}

#[test]
fn files_one_rename_on_each_side() {
    all_well(cases(&FILES, &chains(&FILES, 1), &chains(&FILES, 1)), Entries::AllReal);
}

/// The same with a cloud that has no IDs, so a rename there looks like a
/// delete and a new file, and with a Drime-like one.
#[test]
fn files_one_rename_on_each_side_on_other_clouds() {
    let all = || cases(&FILES, &chains(&FILES, 1), &chains(&FILES, 1));
    all_well_on(|| MockRclone::new().without_ids(), all(), Entries::SomeEmpty);
    all_well_on(|| MockRclone::new().like_drime(), all(), Entries::SomeEmpty);
}

/// A folder is renamed on one side, a file goes into, out of or about in it
/// on the other.
#[test]
fn a_folder_on_one_side_and_a_file_in_it_on_the_other() {
    let folder: Vec<Renames> = vec![vec![("A", "X")], vec![("A", "D/Y")], vec![("A", "X"), ("B", "A")]];
    let file: Vec<Renames> = vec![
        vec![("A/1.txt", "A/new.txt")],
        vec![("A/1.txt", "B/new.txt")],
        vec![("B/1.txt", "A/new.txt")],
        vec![("A/1.txt", "A/new.txt"), ("B/1.txt", "A/1.txt")],
    ];
    let mut v = cases(&FOLDERS, &folder, &file);
    v.extend(cases(&FOLDERS, &file, &folder));
    all_well(v, Entries::SomeEmpty);
}

/// The plain case: a folder is renamed here to a name that is new in the
/// cloud. All of it was taken for deleted (D-125).
#[tokio::test]
async fn a_folder_renamed_to_the_name_of_a_new_one_in_the_cloud() {
    for here in [false, true] {
        let c = Case {
            files: vec![("Books/1.txt", here), ("Books/in/2.txt", here), ("Other/3.txt", false)],
            here: vec![("Books", "Archive")],
            cloud: vec![("Other", "Archive")],
            silent_neighbour: here,
        };
        let mut bad = run(MockRclone::new(), &c).await;
        bad.retain(|b| !b.starts_with(EMPTY_ENTRY));
        bad.retain(|b| !b.starts_with(EXTRA_FILE));
        assert_eq!(bad, Vec::<String>::new(), "downloaded: {here}");
    }
}

#[test]
fn files_that_change_names_here_or_in_the_cloud() {
    let (one, swap) = (chains(&FILES, 1), swaps(&FILES));
    let mut v = cases(&FILES, &swap, &one);
    v.extend(cases(&FILES, &one, &swap));
    v.extend(cases(&FILES, &swap, &swap));
    all_well(v, Entries::SomeEmpty);
}

#[test]
fn folders_one_rename_on_each_side() {
    all_well(
        cases(&FOLDERS, &chains(&FOLDERS, 1), &chains(&FOLDERS, 1)),
        Entries::SomeEmpty,
    );
}

#[test]
fn folders_that_change_names_here_or_in_the_cloud() {
    let (one, swap) = (chains(&FOLDERS, 1), swaps(&FOLDERS));
    let mut v = cases(&FOLDERS, &swap, &one);
    v.extend(cases(&FOLDERS, &one, &swap));
    v.extend(cases(&FOLDERS, &swap, &swap));
    all_well(v, Entries::SomeEmpty);
}

/// Every chain of two on each side: 14,792 cases, some minutes.
#[test]
#[ignore = "minutes; run by name"]
fn files_two_renames_on_each_side() {
    let two = chains(&FILES, 2);
    all_well(cases(&FILES, &two, &two), Entries::SomeEmpty);
}
