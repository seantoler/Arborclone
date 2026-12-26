//! The stand-in's disk for moving the Arborclone folder: a name ending in
//! `.sclstub` is only in the cloud, and a folder can count as another disk.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{bail, Result};
use arborclone_core::moving::{Kind, MoveDisk};

use crate::STUB_EXT;

#[derive(Debug, Default)]
struct Told {
    /// Everything in these folders is on another disk than the rest.
    other_disks: Vec<PathBuf>,
    free: Option<u64>,
    writing: HashSet<PathBuf>,
    /// Open at all: the folder cannot be renamed.
    open: Option<PathBuf>,
    bin_refuses: bool,
    folds_case: bool,
    recycled: Vec<PathBuf>,
}

/// See the module. What a test tells it holds for every copy of it.
#[derive(Debug, Clone)]
pub struct StubDisk {
    recycle: PathBuf,
    told: Arc<Mutex<Told>>,
}

impl StubDisk {
    pub fn new(recycle: impl Into<PathBuf>) -> Self {
        Self {
            recycle: recycle.into(),
            told: Default::default(),
        }
    }
    pub fn another_disk(&self, dir: impl Into<PathBuf>) {
        self.told.lock().unwrap().other_disks.push(dir.into());
    }
    pub fn set_free(&self, bytes: u64) {
        self.told.lock().unwrap().free = Some(bytes);
    }
    /// A program writes `p`, or has closed it.
    pub fn set_writing(&self, p: &Path, on: bool) {
        let mut t = self.told.lock().unwrap();
        if on {
            t.writing.insert(p.to_path_buf());
        } else {
            t.writing.remove(p);
        }
    }
    pub fn set_open(&self, p: Option<&Path>) {
        self.told.lock().unwrap().open = p.map(Path::to_path_buf);
    }
    pub fn bin_refuses(&self, on: bool) {
        self.told.lock().unwrap().bin_refuses = on;
    }
    /// Names that differ only in case are one, as on Windows.
    pub fn folds_case(&self, on: bool) {
        self.told.lock().unwrap().folds_case = on;
    }
    /// What went to the Recycle Bin, by where it was.
    pub fn recycled(&self) -> Vec<PathBuf> {
        self.told.lock().unwrap().recycled.clone()
    }
}

impl MoveDisk for StubDisk {
    fn kind(&self, p: &Path, m: &std::fs::Metadata) -> Kind {
        if m.file_type().is_symlink() {
            Kind::Link
        } else if m.is_dir() {
            Kind::Dir
        } else if p.to_string_lossy().ends_with(STUB_EXT) {
            Kind::CloudOnly
        } else {
            Kind::File
        }
    }
    fn name_shown(&self, p: &Path) -> PathBuf {
        let s = p.to_string_lossy();
        PathBuf::from(s.strip_suffix(STUB_EXT).unwrap_or(&s))
    }
    fn names_fold_case(&self) -> bool {
        self.told.lock().unwrap().folds_case
    }
    fn same_disk(&self, a: &Path, b: &Path) -> Result<bool> {
        let t = self.told.lock().unwrap();
        let disk = |p: &Path| t.other_disks.iter().position(|d| p.starts_with(d));
        Ok(disk(a) == disk(b))
    }
    fn free_bytes(&self, _p: &Path) -> Result<Option<u64>> {
        Ok(self.told.lock().unwrap().free)
    }
    fn is_open_for_writing(&self, p: &Path) -> Result<bool> {
        Ok(self.told.lock().unwrap().writing.contains(p))
    }
    fn keeps_from_renaming(&self, root: &Path) -> Result<Vec<PathBuf>> {
        let open = self.told.lock().unwrap().open.clone();
        Ok(open.into_iter().filter(|p| p.starts_with(root)).collect())
    }
    fn recycle(&self, p: &Path) -> Result<()> {
        let mut t = self.told.lock().unwrap();
        if t.bin_refuses {
            bail!("the Recycle Bin is full");
        }
        std::fs::create_dir_all(&self.recycle)?;
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        std::fs::copy(p, self.recycle.join(format!("moved-{}-{name}", t.recycled.len())))?;
        std::fs::remove_file(p)?;
        t.recycled.push(p.to_path_buf());
        Ok(())
    }
    /// As Windows: what is only in the cloud goes with the system's mark.
    fn release_old(&self, old: &Path) -> Result<()> {
        for f in arborclone_core::moving::disk::walk(self, old, &|| Ok(()))? {
            if f.kind == Kind::CloudOnly {
                std::fs::remove_file(old.join(&f.path))?;
            }
        }
        Ok(())
    }
}
