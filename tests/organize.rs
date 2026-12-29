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

#[test]
fn mixed_collection_and_video_collisions() {
    let t = Temp::new();
    t.put("Vídeos/cámara.MOV", "camera.mov");
    t.put("viajes/clip.MP4", "trip.mp4");
    t.put("viajes/playa.jpg", "original.jpg");
    t.put("segunda/clip.MP4", "trip.mp4");
    let mut p = t.scan();
    assert_eq!(p.rows().len(), 4);
    assert_eq!(p.rows().iter().filter(|r| r.is_video()).count(), 3);
    for r in p.rows() {
        assert_eq!(r.state, State::Ready, "{} {}", r.source.display(), r.note)
    }
    assert!(!t.0.join("2022").exists());
    p.apply(|_, _| true);
    for row in p.rows() {
        assert_eq!(row.state, State::Moved, "{:?} {}", row.source, row.note)
    }
    for (path, fixture) in [
        ("2022/01/cámara.MOV", "camera.mov"),
        ("2020/02/clip.MP4", "trip.mp4"),
        ("2020/02/clip (2).MP4", "trip.mp4"),
        ("2017/03/playa.jpg", "original.jpg"),
    ] {
        assert_eq!(
            fs::read(t.0.join(path)).unwrap(),
            fs::read(Path::new("tests/fixtures").join(fixture)).unwrap()
        );
    }
    let after = t.scan();
    for row in after.rows() {
        assert_eq!(row.state, State::InPlace, "{:?} {}", row.source, row.note)
    }
    assert_eq!(after.rows().len(), 4);
}

#[test]
fn video_manual_date_and_corrupt_file() {
    let t = Temp::new();
    let mut clip = fs::read("tests/fixtures/trip.mp4").unwrap();
    let pos = clip.windows(4).position(|k| k == b"mvhd").unwrap() + 8;
    clip[pos..pos + 4].fill(0);
    fs::write(t.0.join("a.mp4"), clip).unwrap();
    t.put("b.m4v", "trip.mp4");
    fs::write(
        t.0.join("c.mov"),
        b"\x00\x00\x00\x01moov\xff\xff\xff\xff\xff\xff\xff\xff",
    )
    .unwrap();
    let mut plan = t.scan();
    assert_eq!(plan.rows()[0].state, State::Undated);
    assert_eq!(plan.rows()[1].state, State::Ready);
    assert_eq!(plan.rows()[2].state, State::Error);
    plan.set_month(&[0, 1, 2], Month::new(2021, 12).unwrap());
    plan.set_month(&[1], Month::new(2020, 2).unwrap());
    plan.apply(|_, _| true);
    assert!(t.0.join("2021/12/a.mp4").exists());
    assert!(t.0.join("2020/02/b.m4v").exists());
    assert!(t.0.join("c.mov").exists());
}

#[test]
fn webm_and_avi_headers() {
    let t = Temp::new();
    // Segment / Info / DateUTC, one second before 2001.
    let mut video = vec![
        0x18, 0x53, 0x80, 0x67, 0xff, 0x15, 0x49, 0xa9, 0x66, 0x8b, 0x44, 0x61, 0x88,
    ];
    video.extend((-1_000_000_000i64).to_be_bytes());
    fs::write(t.0.join("a.webm"), video).unwrap();
    fs::write(
        t.0.join("b.avi"),
        b"RIFF\x22\0\0\0AVI LIST\x16\0\0\0INFOICRD\x0a\0\0\02013-04-29",
    )
    .unwrap();
    let p = t.scan();
    assert_eq!(
        p.rows()[0].target.as_deref(),
        Some(Path::new("2000/12/a.webm"))
    );
    assert_eq!(
        p.rows()[1].target.as_deref(),
        Some(Path::new("2013/04/b.avi"))
    );
}

#[test]
fn large_box_and_64_bit_timestamp() {
    // ISO BMFF with an extended-size mdat and version 1 movie header.
    let t = Temp::new();
    let mut clip = fs::read("tests/fixtures/trip.mp4").unwrap();
    let mvhd = clip.windows(4).position(|k| k == b"mvhd").unwrap();
    clip[mvhd + 4] = 1;
    // 2040-03-01 UTC, past the 32-bit QuickTime counter limit.
    let seconds = (49_734u64 * 86_400).to_be_bytes();
    clip[mvhd + 8..mvhd + 16].copy_from_slice(&seconds);
    let mut extended = b"\0\0\0\x01mdat".to_vec();
    extended.extend(24u64.to_be_bytes());
    extended.extend(b"moovfake");
    extended.extend(clip);
    fs::write(t.0.join("long.mp4"), extended).unwrap();
    let plan = t.scan();
    assert_eq!(
        plan.rows()[0].target.as_deref(),
        Some(Path::new("2040/03/long.mp4"))
    );
}
