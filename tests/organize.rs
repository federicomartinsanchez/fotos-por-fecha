use fotos_por_fecha::{Month, Plan, State};
use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "fpf-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn put(&self, path: &str, file: &str) {
        let dest = self.0.join(path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(Path::new("tests/fixtures").join(file), dest).unwrap();
    }
    fn scan(&self) -> Plan {
        Plan::scan(&self.0, |_, _| true).unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn nested_real_images() {
    let t = Temp::new();
    t.put("Cámara/viaje/a.JPG", "original.jpg");
    t.put("sub/foto.heic", "original.heic");
    t.put("viejas/fin.jpg", "iptc.jpg");
    t.put("ignorar.txt", "original.jpg");
    t.put(".oculta/prueba.jpg", "original.jpg");
    t.put("Fotos.photoslibrary/prueba.jpg", "original.jpg");
    symlink(&t.0, t.0.join("ciclo")).unwrap();
    let mut p = t.scan();
    assert_eq!(p.rows().len(), 3);
    assert!(!t.0.join("2017").exists());
    p.apply(|_, _| true);
    for r in p.rows() {
        assert_eq!(r.state, State::Moved, "{:?}: {}", r.source, r.note)
    }
    for dest in [
        "2017/03/a.JPG",
        "2017/03/foto.heic",
        "1999/12/fin.jpg",
        "ignorar.txt",
        ".oculta/prueba.jpg",
        "Fotos.photoslibrary/prueba.jpg",
    ] {
        assert!(t.0.join(dest).exists(), "{dest}")
    }
    assert!(t.scan().rows().iter().all(|r| r.state == State::InPlace))
}
#[test]
fn manual_date_only_for_undated() {
    let t = Temp::new();
    t.put("a.jpg", "undated.jpg");
    fs::write(t.0.join("b.jpg"), b"broken").unwrap();
    let mut p = t.scan();
    assert_eq!(p.rows()[0].state, State::Undated);
    assert_eq!(p.rows()[1].state, State::Error);
    p.set_month(&[0, 1], Month::new(2001, 1).unwrap());
    p.apply(|_, _| true);
    assert!(t.0.join("2001/01/a.jpg").exists());
    assert!(t.0.join("b.jpg").exists())
}
#[test]
fn collisions_and_new_files() {
    let t = Temp::new();
    for dir in ["2017/03", "a", "b"] {
        t.put(&format!("{dir}/x.jpg"), "original.jpg")
    }
    let mut p = t.scan();
    fs::write(t.0.join("2017/03/x (2).jpg"), b"preserve").unwrap();
    p.apply(|_, _| true);
    assert_eq!(
        fs::read(t.0.join("2017/03/x (2).jpg")).unwrap(),
        b"preserve"
    );
    assert!(t.0.join("2017/03/x (3).jpg").exists());
    assert_eq!(
        p.rows()
            .iter()
            .filter(|r| r.state == State::Error && t.0.join(&r.source).is_file())
            .count(),
        1
    )
}
#[test]
fn source_changed() {
    let t = Temp::new();
    t.put("x.jpg", "original.jpg");
    let mut p = t.scan();
    fs::write(t.0.join("x.jpg"), b"replacement").unwrap();
    p.apply(|_, _| true);
    assert_eq!(p.rows()[0].state, State::Error);
    assert!(t.0.join("x.jpg").exists());
}
#[test]
fn unsafe_target() {
    let t = Temp::new();
    let external = Temp::new();
    t.put("x.jpg", "original.jpg");
    let mut p = t.scan();
    symlink(&external.0, t.0.join("2017")).unwrap();
    p.apply(|_, _| true);
    assert_eq!(p.rows()[0].state, State::Error);
    assert!(t.0.join("x.jpg").exists());
    assert!(!external.0.join("03").exists());
    assert_eq!(t.scan().rows()[0].state, State::Error)
}
#[test]
fn interrupted_and_resumed() {
    let t = Temp::new();
    t.put("a.jpg", "original.jpg");
    t.put("b.jpg", "original.jpg");
    assert!(Plan::scan(&t.0, |_, _| false).is_err());
    let mut p = t.scan();
    p.apply(|n, _| n < 1);
    assert_eq!(p.rows()[0].state, State::Moved);
    assert_eq!(p.rows()[1].state, State::Ready);
    p.apply(|_, _| true);
    assert!(p.rows().iter().all(|r| r.state == State::Moved))
}
