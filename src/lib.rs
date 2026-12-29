//! Local, two-phase photo and video organizer. Scanning never creates directories.
mod bridge;
mod metadata;
mod video;

use std::{
    collections::{HashMap, HashSet},
    ffi::CString,
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Month(u16, u16);
impl Month {
    pub fn new(year: u16, month: u16) -> Option<Self> {
        ((1..=9999).contains(&year) && (1..=12).contains(&month)).then_some(Self(year, month))
    }
    fn folder(self) -> PathBuf {
        PathBuf::from(format!("{:04}/{:02}", self.0, self.1))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    Ready = 0,
    InPlace = 1,
    Undated = 2,
    Error = 3,
    Moved = 4,
}

#[derive(Debug, PartialEq, Eq)]
struct Stamp(u64, u64, u64, i64, i64, i64, i64);
impl From<&fs::Metadata> for Stamp {
    fn from(m: &fs::Metadata) -> Self {
        Self(
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    }
}

pub struct Row {
    pub source: PathBuf,
    pub target: Option<PathBuf>,
    pub state: State,
    pub note: String,
    stamp: Option<Stamp>,
}
impl Row {
    pub fn is_video(&self) -> bool {
        video::supported(&self.source)
    }
    fn problem(path: PathBuf, reason: impl ToString) -> Self {
        Self {
            source: path,
            target: None,
            state: State::Error,
            note: reason.to_string(),
            stamp: None,
        }
    }
}
pub struct Plan {
    root: PathBuf,
    identity: (u64, u64),
    rows: Vec<Row>,
    reserved: HashSet<String>,
    next_suffix: HashMap<String, usize>,
}

fn is_image(path: &Path) -> bool {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "jpg"
            | "jpeg"
            | "jpe"
            | "jfif"
            | "heic"
            | "heif"
            | "hif"
            | "avif"
            | "png"
            | "tif"
            | "tiff"
            | "webp"
            | "bmp"
            | "gif"
            | "jxl"
            | "jp2"
            | "dng"
            | "cr2"
            | "cr3"
            | "crw"
            | "nef"
            | "nrw"
            | "arw"
            | "sr2"
            | "srf"
            | "raf"
            | "orf"
            | "rw2"
            | "rwl"
            | "pef"
            | "3fr"
            | "fff"
            | "iiq"
            | "mos"
            | "mrw"
            | "raw"
            | "x3f"
            | "erf"
            | "dcr"
            | "kdc"
            | "srw"
    )
}
fn package(p: &Path) -> bool {
    matches!(
        p.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
            .as_str(),
        "photoslibrary"
            | "photolibrary"
            | "aplibrary"
            | "migratedphotolibrary"
            | "app"
            | "bundle"
            | "framework"
            | "lrdata"
            | "sparsebundle"
            | "backupdb"
            | "pages"
            | "key"
            | "numbers"
            | "rtfd"
            | "imovielibrary"
            | "fcpbundle"
    )
}
fn invalid(reason: &str) -> io::Error {
    io::Error::other(reason)
}
fn check_dir(p: &Path, dev: u64) -> io::Result<()> {
    let m = fs::symlink_metadata(p)?;
    if !m.is_dir() || m.dev() != dev {
        return Err(invalid(
            "La ruta no es una carpeta segura del mismo volumen.",
        ));
    }
    Ok(())
}

impl Plan {
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn scan(root: &Path, mut progress: impl FnMut(usize, usize) -> bool) -> io::Result<Self> {
        let root = root.canonicalize()?;
        let meta = fs::metadata(&root)?;
        if !meta.is_dir() || root.ancestors().any(package) || root.parent().is_none() {
            return Err(invalid(
                "Elige una carpeta fuera de una fototeca o aplicación.",
            ));
        }
        let mut plan = Self {
            root,
            identity: (meta.dev(), meta.ino()),
            rows: vec![],
            reserved: HashSet::new(),
            next_suffix: HashMap::new(),
        };
        let mut pending = vec![PathBuf::new()];
        while let Some(dir) = pending.pop() {
            if !progress(plan.rows.len(), 0) {
                return Err(invalid("Análisis cancelado."));
            }
            let entries = match fs::read_dir(plan.root.join(&dir)) {
                Ok(entries) => entries,
                Err(e) if dir.as_os_str().is_empty() => return Err(e),
                Err(e) => {
                    plan.rows.push(Row::problem(dir, e));
                    continue;
                }
            };
            let mut names = vec![];
            for entry in entries {
                match entry {
                    Ok(e) if !e.file_name().as_bytes().starts_with(b".") => {
                        names.push(e.file_name())
                    }
                    Err(e) => plan.rows.push(Row::problem(dir.clone(), e)),
                    _ => {}
                }
            }
            names.sort();
            for name in names {
                if !progress(plan.rows.len(), 0) {
                    return Err(invalid("Análisis cancelado."));
                }
                let path = dir.join(name);
                let full = plan.root.join(&path);
                let m = match fs::symlink_metadata(&full) {
                    Ok(m) => m,
                    Err(e) => {
                        plan.rows.push(Row::problem(path, e));
                        continue;
                    }
                };
                if m.dev() != plan.identity.0 {
                    continue;
                }
                if m.is_dir() && !package(&path) {
                    pending.push(path);
                    continue;
                }
                if !m.is_file() {
                    continue;
                }
                let video = video::supported(&path);
                if !video && !is_image(&path) {
                    continue;
                }
                if path.to_str().is_none() {
                    plan.rows
                        .push(Row::problem(path, "Nombre no compatible con UTF-8."));
                    continue;
                }
                let index = plan.rows.len();
                let result = if video {
                    video::read(&full)
                } else {
                    metadata::read(&full)
                };
                match result {
                    Ok(date) => {
                        plan.rows.push(Row {
                            source: path,
                            target: None,
                            state: State::Undated,
                            note: "Falta la fecha de captura".into(),
                            stamp: Some(Stamp::from(&m)),
                        });
                        if let Some((month, label)) = date {
                            plan.assign(index, month, label)
                        }
                    }
                    Err(e) => plan.rows.push(Row::problem(path, e)),
                }
            }
        }
        plan.verify_root()?;
        Ok(plan)
    }

    fn verify_root(&self) -> io::Result<()> {
        let m = fs::symlink_metadata(&self.root)?;
        if !m.is_dir() || (m.dev(), m.ino()) != self.identity {
            return Err(invalid(
                "La carpeta o el volumen cambió. Vuelve a analizarlo.",
            ));
        }
        Ok(())
    }

    pub fn set_month(&mut self, indices: &[usize], month: Month) {
        for &i in indices {
            let Some(row) = self.rows.get(i) else {
                continue;
            };
            if row.state != State::Undated
                && !(row.is_video() && matches!(row.state, State::Ready | State::InPlace))
            {
                continue;
            }
            if row.state == State::Ready {
                if let Some(target) = &row.target {
                    if target.parent() == Some(month.folder().as_path()) {
                        continue;
                    }
                    self.reserved
                        .remove(&target.to_string_lossy().to_lowercase());
                    let original = target.with_file_name(row.source.file_name().unwrap());
                    self.next_suffix
                        .remove(&original.to_string_lossy().to_lowercase());
                }
            }
            self.rows[i].target = None;
            self.assign(i, month, "Manual")
        }
    }

    fn assign(&mut self, i: usize, month: Month, label: &str) {
        let dir = month.folder();
        let row = &mut self.rows[i];
        if row.source.parent() == Some(&dir) {
            row.state = State::InPlace;
            row.note = label.into();
            row.target = Some(row.source.clone());
            return;
        }
        let dest = self.root.join(&dir);
        for p in [dest.parent().unwrap(), dest.as_path()] {
            if let Err(e) = check_dir(p, self.identity.0) {
                if e.kind() == io::ErrorKind::NotFound {
                    break;
                }
                row.state = State::Error;
                row.note = format!("Destino {} · {e}", dir.display());
                return;
            }
        }
        let original = dir.join(row.source.file_name().unwrap());
        let key = original.to_string_lossy().to_lowercase();
        let n = self.next_suffix.entry(key).or_insert(1);
        loop {
            let path = if *n == 1 {
                original.clone()
            } else {
                dir.join(format!(
                    "{} ({}).{}",
                    original.file_stem().unwrap().to_string_lossy(),
                    n,
                    original.extension().unwrap().to_string_lossy()
                ))
            };
            *n += 1;
            let name = path.to_string_lossy().to_lowercase();
            if self.reserved.contains(&name) {
                continue;
            }
            match fs::symlink_metadata(self.root.join(&path)) {
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => {
                    row.state = State::Error;
                    row.note = e.to_string();
                    return;
                }
            }
            self.reserved.insert(name);
            row.note = if path == original {
                label.to_string()
            } else {
                format!("{label} · Renombrado")
            };
            row.target = Some(path);
            row.state = State::Ready;
            break;
        }
    }

    fn move_one(&self, row: &Row) -> io::Result<()> {
        self.verify_root()?;
        let from = self.root.join(&row.source);
        let to = self.root.join(row.target.as_ref().unwrap());
        let meta = fs::symlink_metadata(&from)?;
        if !meta.is_file() || row.stamp != Some(Stamp::from(&meta)) {
            return Err(invalid("El archivo cambió desde el análisis."));
        }
        let month = to.parent().unwrap();
        for p in [month.parent().unwrap(), month] {
            match fs::create_dir(p) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            check_dir(p, self.identity.0)?;
        }
        match rename_exclusive(&from, &to) {
            // exFAT does not implement RENAME_EXCL on macOS.
            Err(e) if matches!(e.raw_os_error(), Some(45 | 102)) => {
                verified_transfer(&from, &to, row.stamp.as_ref().unwrap())
            }
            result => result,
        }
    }

    pub fn apply(&mut self, progress: impl FnMut(usize, usize) -> bool) {
        self.apply_matching(|_| true, progress);
    }

    fn apply_matching(
        &mut self,
        include: impl Fn(&Row) -> bool,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) {
        let pending = |r: &Row| r.state == State::Ready && include(r);
        let total = self.rows.iter().filter(|r| pending(r)).count();
        let mut done = 0;
        for i in 0..self.rows.len() {
            if !pending(&self.rows[i]) {
                continue;
            }
            if !progress(done, total) {
                break;
            }
            match self.move_one(&self.rows[i]) {
                Ok(()) => self.rows[i].state = State::Moved,
                Err(e) => {
                    self.rows[i].state = State::Error;
                    self.rows[i].note = e.to_string()
                }
            }
            done += 1;
        }
        progress(done, total);
    }
}

// One same-volume operation. No check-then-overwrite fallback on unsupported disks.
fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::c_char;
    unsafe extern "C" {
        fn renamex_np(from: *const c_char, to: *const c_char, flags: u32) -> i32;
    }
    const RENAME_EXCL: u32 = 0x04;
    const RENAME_NOFOLLOW_ANY: u32 = 0x10;
    let a = CString::new(from.as_os_str().as_bytes())?;
    let b = CString::new(to.as_os_str().as_bytes())?;
    if unsafe { renamex_np(a.as_ptr(), b.as_ptr(), RENAME_EXCL | RENAME_NOFOLLOW_ANY) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

// Some volumes cannot rename exclusively. Always create a new destination,
// compare its contents, then check both file identities before removing input.
fn verified_transfer(from: &Path, to: &Path, expected: &Stamp) -> io::Result<()> {
    use std::{
        io::{Read, Seek},
        os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    };
    unsafe extern "C" {
        fn fcopyfile(src: i32, dst: i32, state: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    const COPYFILE_ALL: u32 = 15;
    const O_NOFOLLOW_ANY: i32 = 0x20000000;
    let open = |p: &Path| {
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW_ANY)
            .open(p)
    };
    let mut input = open(from)?;
    if Stamp::from(&input.metadata()?) != *expected {
        return Err(invalid("El original cambió."));
    }
    let mut output = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .custom_flags(O_NOFOLLOW_ANY)
        .open(to)?;
    let ours = |file: &fs::File| -> io::Result<bool> {
        let created = file.metadata()?;
        let m = open(to)?.metadata()?;
        Ok((created.dev(), created.ino()) == (m.dev(), m.ino()))
    };
    let mut perform = || -> io::Result<Stamp> {
        if unsafe {
            fcopyfile(
                input.as_raw_fd(),
                output.as_raw_fd(),
                std::ptr::null_mut(),
                COPYFILE_ALL,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        output.sync_all()?;
        let copied = Stamp::from(&output.metadata()?);
        input.rewind()?;
        output.rewind()?;
        let mut a = vec![0; 128 * 1024];
        let mut b = vec![0; a.len()];
        loop {
            let count = input.read(&mut a)?;
            if count == 0 {
                break;
            }
            output.read_exact(&mut b[..count])?;
            if a[..count] != b[..count] {
                return Err(invalid("La copia no coincide con el original."));
            }
        }
        if output.metadata()?.len() != expected.2 {
            return Err(invalid("Tamaño de copia incorrecto."));
        }
        Ok(copied)
    };
    let copied = match perform() {
        Ok(stamp) => stamp,
        Err(e) => {
            // Remove only the new incomplete file, never a pre-existing destination.
            if matches!(ours(&output), Ok(true)) {
                let _ = fs::remove_file(to);
            }
            return Err(e);
        }
    };
    if !ours(&output)?
        || Stamp::from(&open(from)?.metadata()?) != *expected
        || Stamp::from(&open(to)?.metadata()?) != copied
    {
        return Err(invalid(
            "El archivo cambió durante la copia. Revisa ambas ubicaciones.",
        ));
    }
    match fs::remove_file(from) {
        Err(err)
            if err.kind() == io::ErrorKind::NotFound && !from.as_os_str().as_bytes().is_ascii() =>
        {
            // exFAT can return decomposed accents in readdir but require the
            // composed spelling for unlink. Never remove a different entry.
            let Some(composed) = metadata::composed_path(from) else {
                return Err(err);
            };
            if composed == from
                || Stamp::from(&open(&composed)?.metadata()?) != *expected
                || !ours(&output)?
                || Stamp::from(&output.metadata()?) != copied
            {
                return Err(err);
            }
            fs::remove_file(composed)
        }
        result => result,
    }
}
