//! Read only container headers. All offsets are bounded by the containing
//! element, and media payloads (including multi-GB mdat boxes) are skipped.
use crate::{Month, metadata};
use std::{
    fs::File,
    io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom},
    path::Path,
};

type Date = Option<(Month, &'static str)>;

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
pub fn supported(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "mov"
            | "qt"
            | "mp4"
            | "m4v"
            | "3gp"
            | "3g2"
            | "3gpp"
            | "mkv"
            | "webm"
            | "avi"
            | "mts"
            | "m2ts"
            | "mpg"
            | "mpeg"
            | "wmv"
            | "flv"
            | "mxf"
            | "vob"
    )
}

pub fn read(path: &Path) -> Result<Date, &'static str> {
    let file = File::open(path).map_err(|_| "No se pudo abrir el vídeo.")?;
    let size = file
        .metadata()
        .map_err(|_| "No se pudo leer el vídeo.")?
        .len();
    if size < 8 {
        return Err("Vídeo vacío o incompleto.");
    }
    let mut r = Reader {
        file: BufReader::new(file),
        remaining: 65_536,
    };
    let all = Span {
        start: 0,
        end: size,
    };
    let result = match extension(path).as_str() {
        "mov" | "qt" | "mp4" | "m4v" | "3gp" | "3g2" | "3gpp" => r.movie(all),
        "webm" | "mkv" => r.matroska(all),
        "avi" => r.avi(all),
        _ => Ok(None), // Leave less common formats available for manual assignment.
    };
    result.map_err(|_| "No se pudieron leer los metadatos del vídeo.")
}

#[derive(Clone, Copy)]
struct Span {
    start: u64,
    end: u64,
}
fn malformed() -> io::Error {
    io::Error::from(ErrorKind::InvalidData)
}
impl Span {
    fn len(self) -> u64 {
        self.end - self.start
    }
    fn skip(self, n: u64) -> io::Result<Self> {
        if self.len() < n {
            return Err(malformed());
        }
        Ok(Self {
            start: self.start + n,
            end: self.end,
        })
    }
    fn take(&mut self, n: u64) -> io::Result<Self> {
        let start = self.start;
        *self = self.skip(n)?;
        Ok(Self {
            start,
            end: self.start,
        })
    }
}
struct Reader {
    file: BufReader<File>,
    remaining: usize,
}
impl Reader {
    fn bytes<const N: usize>(&mut self, range: Span) -> io::Result<[u8; N]> {
        if range.len() < N as u64 {
            return Err(malformed());
        }
        self.remaining = self.remaining.checked_sub(1).ok_or_else(malformed)?;
        let pos = self.file.stream_position()?;
        self.file.seek_relative(range.start as i64 - pos as i64)?;
        let mut b = [0; N];
        self.file.read_exact(&mut b)?;
        Ok(b)
    }
    fn text(&mut self, range: Span) -> io::Result<Option<Month>> {
        if !(8..=128).contains(&range.len()) {
            return Ok(None);
        }
        self.file.seek(SeekFrom::Start(range.start))?;
        let mut data = [0u8; 128];
        let buf = &mut data[..range.len() as usize];
        self.file.read_exact(buf)?;
        let s = String::from_utf8_lossy(buf);
        let date = s.trim_matches('\0').trim();
        Ok(metadata::parse(date))
    }

    // ISO base media file format and QuickTime atoms.
    fn atom(&mut self, outer: &mut Span) -> io::Result<([u8; 4], Span)> {
        let header = self.bytes::<8>(*outer)?;
        let size = u32::from_be_bytes(header[..4].try_into().unwrap());
        let kind = header[4..].try_into().unwrap();
        let (size, header_size) = match size {
            0 => (outer.len(), 8),
            1 => (u64::from_be_bytes(self.bytes(outer.skip(8)?)?), 16),
            n => (u64::from(n), 8),
        };
        Ok((kind, outer.take(size)?.skip(header_size)?))
    }
    fn find(&mut self, mut parent: Span, key: &[u8; 4]) -> io::Result<Option<Span>> {
        while parent.len() >= 8 {
            let (kind, data) = self.atom(&mut parent)?;
            if &kind == key {
                return Ok(Some(data));
            }
        }
        Ok(None)
    }
    fn movie(&mut self, all: Span) -> io::Result<Date> {
        let mut movie = self.find(all, b"moov")?.ok_or_else(malformed)?;
        let mut video = false;
        let mut tagged = None;
        let mut header = None;
        while movie.len() >= 8 {
            let (kind, data) = self.atom(&mut movie)?;
            match &kind {
                b"trak" => {
                    if let Some(media) = self.find(data, b"mdia")? {
                        if let Some(handler) = self.find(media, b"hdlr")? {
                            video |= &self.bytes::<4>(handler.skip(8)?)? == b"vide";
                        }
                    }
                }
                b"meta" => tagged = self.tags(data)?.or(tagged),
                b"udta" => {
                    if let Some(meta) = self.find(data, b"meta")? {
                        tagged = tagged.or(self.tags(meta)?);
                    }
                    if let Some(date) = self.find(data, b"\xa9day")? {
                        tagged = tagged.or(self.text(date.skip(4)?)?);
                    }
                }
                b"mvhd" => {
                    let seconds = match self.bytes::<1>(data)?[0] {
                        0 => u64::from(u32::from_be_bytes(self.bytes(data.skip(4)?)?)),
                        1 => u64::from_be_bytes(self.bytes(data.skip(4)?)?),
                        _ => 0,
                    };
                    // Seconds since 1904. Ignore uninitialized and sentinel dates.
                    if seconds > 2_082_844_800 && seconds != u32::MAX as u64 {
                        header = utc_month((seconds - 2_082_844_800) / 86400);
                    }
                }
                _ => {}
            }
        }
        if !video {
            return Err(malformed());
        }
        Ok(tagged
            .map(|d| (d, "QuickTime"))
            .or_else(|| header.map(|d| (d, "Contenedor UTC"))))
    }

    fn tags(&mut self, mut meta: Span) -> io::Result<Option<Month>> {
        // ISO meta has a version/flags prefix. Apple's QuickTime meta omits it.
        if self.bytes::<4>(meta)? == [0; 4] {
            meta = meta.skip(4)?;
        }
        let Some(mut items) = self.find(meta, b"ilst")? else {
            return Ok(None);
        };
        let mut index = None;
        if let Some(keys) = self.find(meta, b"keys")? {
            let mut list = keys.skip(8)?;
            let mut i = 0u32;
            while list.len() >= 8 {
                i += 1;
                let (ns, key) = self.atom(&mut list)?;
                let name = b"com.apple.quicktime.creationdate";
                if &ns == b"mdta"
                    && key.len() == name.len() as u64
                    && &self.bytes::<32>(key)? == name
                {
                    index = Some(i.to_be_bytes());
                    break;
                }
            }
        }
        let mut fallback = None;
        while items.len() >= 8 {
            let (kind, value) = self.atom(&mut items)?;
            if Some(kind) != index && &kind != b"\xa9day" {
                continue;
            }
            if let Some(data) = self.find(value, b"data")? {
                if let Some(month) = self.text(data.skip(8)?)? {
                    if Some(kind) == index {
                        return Ok(Some(month));
                    }
                    fallback = Some(month)
                }
            }
        }
        Ok(fallback)
    }

    // Matroska/WebM EBML variable-length element IDs and sizes.
    fn vint(&mut self, span: &mut Span, id: bool) -> io::Result<u64> {
        let first = self.bytes::<1>(span.take(1)?)?[0];
        let extra = first.leading_zeros();
        if extra > 7 || (id && extra > 3) {
            return Err(malformed());
        }
        let mut value = if id { first } else { first & (0x7f >> extra) } as u64;
        for _ in 0..extra {
            value = (value << 8) | u64::from(self.bytes::<1>(span.take(1)?)?[0]);
        }
        if !id && value == (1u64 << (7 * (extra + 1))) - 1 {
            return Ok(span.len());
        }
        Ok(value)
    }
    fn ebml(&mut self, mut parent: Span, key: u64) -> io::Result<Option<Span>> {
        while parent.len() >= 2 {
            let id = self.vint(&mut parent, true)?;
            let size = self.vint(&mut parent, false)?;
            let data = parent.take(size)?;
            if id == key {
                return Ok(Some(data));
            }
        }
        Ok(None)
    }
    fn matroska(&mut self, all: Span) -> io::Result<Date> {
        let segment = self.ebml(all, 0x18538067)?.ok_or_else(malformed)?;
        let Some(info) = self.ebml(segment, 0x1549a966)? else {
            return Ok(None);
        };
        let Some(date) = self.ebml(info, 0x4461)? else {
            return Ok(None);
        };
        if date.len() != 8 {
            return Ok(None);
        }
        // DateUTC is signed nanoseconds relative to 2001-01-01.
        let ns = i64::from_be_bytes(self.bytes(date)?);
        if ns == 0 {
            return Ok(None);
        }
        let days = ns.div_euclid(86_400_000_000_000) + 11_323;
        Ok(u64::try_from(days)
            .ok()
            .and_then(utc_month)
            .map(|d| (d, "Matroska UTC")))
    }

    fn avi(&mut self, all: Span) -> io::Result<Date> {
        let header = self.bytes::<12>(all)?;
        if &header[..4] != b"RIFF" || &header[8..] != b"AVI " {
            return Err(malformed());
        }
        let mut parts = vec![all.skip(12)?];
        while let Some(mut part) = parts.pop() {
            while part.len() >= 8 {
                let b = self.bytes::<8>(part.take(8)?)?;
                let size = u64::from(u32::from_le_bytes(b[4..].try_into().unwrap()));
                let data = part.take(size)?;
                if size % 2 == 1 && part.len() > 0 {
                    part = part.skip(1)?
                }
                match &b[..4] {
                    b"LIST" if matches!(&self.bytes::<4>(data)?, b"INFO" | b"hdrl") => {
                        parts.push(data.skip(4)?)
                    }
                    b"ICRD" | b"IDIT" => {
                        if let Some(date) = self.text(data)? {
                            return Ok(Some((date, "AVI")));
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(None)
    }
}

fn utc_month(days: u64) -> Option<Month> {
    if days == 0 || days > 2_932_896 {
        return None;
    }
    let mut days = days as u32;
    for year in 1970..=9999 {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let length = if leap { 366 } else { 365 };
        if days >= length {
            days -= length;
            continue;
        }
        for (i, n) in [
            31,
            if leap { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ]
        .into_iter()
        .enumerate()
        {
            if days < n {
                return Month::new(year, i as u16 + 1);
            }
            days -= n;
        }
    }
    None
}
