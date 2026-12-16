// Lokana OCR lokal (v0.1.4).
//
// Windows: Windows.Media.Ocr (WinRT, on-device, tanpa cloud dan tanpa
// dependency OCR eksternal). Gambar PNG/JPEG/BMP di-decode lewat
// Windows.Graphics.Imaging.BitmapDecoder dari InMemoryRandomAccessStream.
// Confidence: API Windows.Media.Ocr TIDAK mengekspos skor confidence,
// jadi field confidence selalu None — jujur, tidak dikarang.
// Non-Windows: fallback error jelas (tidak ada engine OCR lokal lain
// yang dibundel); extract_receipt_fields tetap jalan di semua OS
// karena murni parsing teks.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Batas ukuran byte gambar yang diterima (anti gambar raksasa).
pub const MAX_OCR_BYTES: usize = 20 * 1024 * 1024;
/// Batas dimensi per sisi sebelum cek MaxImageDimension engine.
pub const MAX_OCR_DIMENSION: u32 = 10_000;
/// Di bawah ini OCR praktis tidak menghasilkan apa-apa.
pub const MIN_OCR_DIMENSION: u32 = 10;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OcrWord {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Selalu None di Windows.Media.Ocr (API tidak mengeksposnya).
    pub confidence: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OcrLine {
    pub text: String,
    pub words: Vec<OcrWord>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OcrResult {
    pub text: String,
    pub lines: Vec<OcrLine>,
    /// Nama engine, mis. "windows-media-ocr".
    pub engine: String,
    /// Bahasa recognizer yang benar-benar dipakai (BCP-47), bila tahu.
    pub language: Option<String>,
    /// Selalu None di Windows.Media.Ocr (API tidak mengeksposnya).
    pub confidence: Option<f64>,
}

fn sniff_format(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpeg")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

fn validate_bytes(bytes: &[u8]) -> Result<&'static str, String> {
    if bytes.is_empty() {
        return Err("Gambar kosong (0 byte).".into());
    }
    if bytes.len() > MAX_OCR_BYTES {
        return Err(format!(
            "Gambar terlalu besar untuk OCR lokal: {} byte (maks {} byte / 20 MB). Kecilkan/kompres dulu.",
            bytes.len(),
            MAX_OCR_BYTES
        ));
    }
    sniff_format(bytes).ok_or_else(|| {
        "Format gambar tidak didukung OCR lokal. Gunakan PNG, JPEG, atau BMP.".to_string()
    })
}

/// OCR satu gambar dari byte mentah (PNG/JPEG/BMP).
/// `lang`: tag BCP-47 opsional, mis. "id-ID" / "en-US". Bila bahasa
/// yang diminta tidak terpasang di Windows, engine jatuh ke bahasa
/// profil user dan `language` di hasil melaporkan bahasa yang
/// benar-benar dipakai. Tanpa `lang`, langsung bahasa profil user.
pub fn ocr_image_bytes(bytes: &[u8], lang: Option<&str>) -> Result<OcrResult, String> {
    validate_bytes(bytes)?;
    #[cfg(windows)]
    {
        windows_impl::ocr_image_bytes(bytes, lang)
    }
    #[cfg(not(windows))]
    {
        let _ = lang;
        Err(
            "OCR lokal hanya tersedia di Windows (Windows.Media.Ocr). \
             Di OS ini tidak ada engine OCR lokal yang dibundel Lokana."
                .into(),
        )
    }
}

/// Status ketersediaan OCR untuk UI: {available, engine, languages,
/// max_image_dimension, max_bytes, formats, note}.
pub fn ocr_status() -> Value {
    #[cfg(windows)]
    {
        windows_impl::ocr_status()
    }
    #[cfg(not(windows))]
    {
        json!({
            "available": false,
            "engine": Value::Null,
            "languages": [],
            "max_image_dimension": Value::Null,
            "max_bytes": MAX_OCR_BYTES,
            "formats": ["png", "jpeg", "bmp"],
            "note": "OCR lokal hanya tersedia di Windows (Windows.Media.Ocr)."
        })
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    /// Jalankan closure WinRT di thread khusus ber-apartment COM MTA,
    /// pola yang sama dengan Hello verifier di lib.rs: thread command
    /// Tauri tidak dijamin punya apartment, dan `.join()` memblokir
    /// thread ini (bukan UI) sampai operasi selesai.
    /// Catatan: windows-future 0.3 memakai `.join()` inherent,
    /// bukan `.get()` (trait Async tidak bisa dinamai dari luar crate).
    fn run_on_com_thread<T: Send + 'static>(
        f: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        std::thread::spawn(move || {
            use windows::Win32::System::Com::{
                CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED,
            };
            let inited = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let out = f();
            if inited {
                unsafe { CoUninitialize() };
            }
            out
        })
        .join()
        .map_err(|_| "Thread OCR Windows panik; coba lagi.".to_string())?
    }

    fn create_engine(lang: Option<&str>) -> Result<OcrEngine, String> {
        if let Some(tag) = lang.map(str::trim).filter(|s| !s.is_empty()) {
            let language = Language::CreateLanguage(&HSTRING::from(tag))
                .map_err(|e| format!("Tag bahasa OCR tidak valid '{tag}': {e}"))?;
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) {
                return Ok(engine);
            }
            // Bahasa diminta tidak terpasang: jatuh ke profil user.
            // Hasil tetap jujur lewat field `language` recognizer.
        }
        OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| {
            format!(
                "Windows.Media.Ocr tidak tersedia: tidak ada bahasa OCR yang terpasang \
                 di profil user. Pasang language pack (Settings > Time & language) dulu. ({e})"
            )
        })
    }

    pub fn ocr_image_bytes(bytes: &[u8], lang: Option<&str>) -> Result<OcrResult, String> {
        let owned = bytes.to_vec();
        let lang_owned = lang.map(|s| s.to_string());
        run_on_com_thread(move || {
            ocr_inner(&owned, lang_owned.as_deref())
        })
    }

    fn ocr_inner(bytes: &[u8], lang: Option<&str>) -> Result<OcrResult, String> {
        let engine = create_engine(lang)?;

        // Byte -> InMemoryRandomAccessStream via DataWriter.
        let stream = InMemoryRandomAccessStream::new()
            .map_err(|e| format!("Gagal membuat stream gambar: {e}"))?;
        {
            let output = stream
                .GetOutputStreamAt(0)
                .map_err(|e| format!("Gagal membuka output stream gambar: {e}"))?;
            let writer = DataWriter::CreateDataWriter(&output)
                .map_err(|e| format!("Gagal membuat DataWriter: {e}"))?;
            writer
                .WriteBytes(bytes)
                .map_err(|e| format!("Gagal menulis byte gambar: {e}"))?;
            writer
                .StoreAsync()
                .map_err(|e| format!("Gagal menyimpan byte gambar: {e}"))?
                .join()
                .map_err(|e| format!("Gagal menyimpan byte gambar: {e}"))?;
            // Lepas stream dari writer supaya tidak ikut tertutup.
            let _ = writer.DetachStream();
        }
        stream
            .Seek(0)
            .map_err(|e| format!("Gagal memutar stream gambar ke awal: {e}"))?;

        let decoder = BitmapDecoder::CreateAsync(&stream)
            .map_err(|e| format!("Gagal memulai decode gambar: {e}"))?
            .join()
            .map_err(|e| format!("Gambar tidak bisa di-decode (PNG/JPEG/BMP rusak?): {e}"))?;

        let width = decoder.PixelWidth().unwrap_or(0);
        let height = decoder.PixelHeight().unwrap_or(0);
        if width < MIN_OCR_DIMENSION || height < MIN_OCR_DIMENSION {
            return Err(format!(
                "Gambar terlalu kecil untuk OCR: {width}x{height} px (min {MIN_OCR_DIMENSION}px per sisi)."
            ));
        }
        let engine_max = OcrEngine::MaxImageDimension().unwrap_or(MAX_OCR_DIMENSION);
        let limit = engine_max.min(MAX_OCR_DIMENSION);
        if width > limit || height > limit {
            return Err(format!(
                "Gambar terlalu besar untuk OCR Windows: {width}x{height} px, maks {limit}px per sisi \
                 (MaxImageDimension engine {engine_max}). Kecilkan gambar dulu."
            ));
        }

        let bitmap = decoder
            .GetSoftwareBitmapAsync()
            .map_err(|e| format!("Gagal mengambil bitmap: {e}"))?
            .join()
            .map_err(|e| format!("Gagal mengambil bitmap: {e}"))?;
        // OcrEngine hanya menerima Bgra8 / Gray8.
        let format = bitmap.BitmapPixelFormat().unwrap_or(BitmapPixelFormat::Unknown);
        let bitmap = if format == BitmapPixelFormat::Bgra8 || format == BitmapPixelFormat::Gray8 {
            bitmap
        } else {
            SoftwareBitmap::ConvertWithAlpha(
                &bitmap,
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
            )
            .map_err(|e| format!("Gagal mengonversi bitmap ke Bgra8: {e}"))?
        };

        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(|e| format!("Gagal memulai OCR: {e}"))?
            .join()
            .map_err(|e| format!("OCR Windows gagal: {e}"))?;

        let language = engine
            .RecognizerLanguage()
            .ok()
            .and_then(|l| l.LanguageTag().ok())
            .map(|t| t.to_string_lossy())
            .filter(|s| !s.is_empty());

        let mut lines = Vec::new();
        if let Ok(win_lines) = result.Lines() {
            for line in win_lines {
                let line_text = line.Text().map(|t| t.to_string_lossy()).unwrap_or_default();
                let mut words = Vec::new();
                if let Ok(win_words) = line.Words() {
                    for word in win_words {
                        let rect = word.BoundingRect().unwrap_or_default();
                        words.push(OcrWord {
                            text: word.Text().map(|t| t.to_string_lossy()).unwrap_or_default(),
                            x: rect.X as f64,
                            y: rect.Y as f64,
                            w: rect.Width as f64,
                            h: rect.Height as f64,
                            confidence: None,
                        });
                    }
                }
                lines.push(OcrLine { text: line_text, words });
            }
        }
        let text = result
            .Text()
            .map(|t| t.to_string_lossy())
            .unwrap_or_else(|_| {
                lines
                    .iter()
                    .map(|l| l.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            });

        Ok(OcrResult {
            text,
            lines,
            engine: "windows-media-ocr".into(),
            language,
            confidence: None,
        })
    }

    pub fn ocr_status() -> Value {
        let probe = run_on_com_thread(|| {
            let languages: Vec<String> = OcrEngine::AvailableRecognizerLanguages()
                .map(|list| {
                    list.into_iter()
                        .filter_map(|l| l.LanguageTag().ok())
                        .map(|t| t.to_string_lossy())
                        .collect()
                })
                .unwrap_or_default();
            let max_dim = OcrEngine::MaxImageDimension().ok();
            let available = OcrEngine::TryCreateFromUserProfileLanguages().is_ok();
            Ok((available, languages, max_dim))
        });
        match probe {
            Ok((available, languages, max_dim)) => json!({
                "available": available,
                "engine": "windows-media-ocr",
                "languages": languages,
                "max_image_dimension": max_dim,
                "max_bytes": MAX_OCR_BYTES,
                "formats": ["png", "jpeg", "bmp"],
                "note": if available {
                    "OCR on-device Windows.Media.Ocr; confidence tidak diekspos API (selalu null)."
                } else {
                    "Tidak ada bahasa OCR terpasang; pasang language pack Windows dulu."
                }
            }),
            Err(e) => json!({
                "available": false,
                "engine": "windows-media-ocr",
                "languages": [],
                "max_image_dimension": Value::Null,
                "max_bytes": MAX_OCR_BYTES,
                "formats": ["png", "jpeg", "bmp"],
                "note": e
            }),
        }
    }
}

// ---------------- Ekstraksi field invoice/struk ----------------
//
// Parser manual tanpa dependency regex. Hasil selalu object dengan
// key tetap; field yang tidak ketemu = null (tidak dikarang).
// {merchant, invoice_number, date (ISO YYYY-MM-DD), total (number),
//  total_text, total_source: "keyword"|"largest_amount"|null,
//  currency: "IDR"|null}

const MONTHS: [(&str, u32); 24] = [
    ("jan", 1), ("feb", 2), ("mar", 3), ("apr", 4), ("mei", 5), ("may", 5),
    ("jun", 6), ("jul", 7), ("agu", 8), ("aug", 8), ("sep", 9), ("okt", 10),
    ("oct", 10), ("nov", 11), ("des", 12), ("dec", 12),
    ("januari", 1), ("februari", 2), ("maret", 3), ("april", 4), ("juni", 6),
    ("juli", 7), ("agustus", 8), ("september", 9),
];
// Catatan: nama bulan panjang lain (oktober/november/desember) cocok
// lewat awalan 3 huruf di tabel di atas saat pencocokan prefix.

fn month_from_word(word: &str) -> Option<u32> {
    let w = word.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase();
    if w.len() < 3 {
        return None;
    }
    // Cocok persis dulu, lalu awalan (mis. "oktober" -> "okt").
    for (name, m) in MONTHS {
        if w == name {
            return Some(m);
        }
    }
    for (name, m) in MONTHS {
        if name.len() == 3 && w.starts_with(name) {
            return Some(m);
        }
    }
    None
}

fn valid_date(y: u32, m: u32, d: u32) -> Option<String> {
    if (2000..=2099).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
        Some(format!("{y:04}-{m:02}-{d:02}"))
    } else {
        None
    }
}

/// Cari tanggal pertama yang valid: YYYY-MM-DD, DD/MM/YYYY,
/// DD-MM-YYYY, DD.MM.YYYY, atau "DD Mon YYYY" (Indonesia/Inggris).
fn find_date(text: &str) -> Option<String> {
    let bytes: Vec<char> = text.chars().collect();
    let n = bytes.len();
    let digit = |i: usize| bytes.get(i).map(|c| c.is_ascii_digit()).unwrap_or(false);
    let num = |from: usize, len: usize| -> Option<u32> {
        let s: String = bytes.get(from..from + len)?.iter().collect();
        s.parse().ok()
    };
    let mut i = 0;
    while i < n {
        if digit(i) && (i == 0 || !digit(i - 1)) {
            // YYYY-MM-DD / YYYY/MM/DD
            if digit(i + 3) {
                if let (Some(y), Some(sep)) = (num(i, 4), bytes.get(i + 4)) {
                    if matches!(sep, '-' | '/') && digit(i + 5) {
                        let mlen = if digit(i + 6) { 2 } else { 1 };
                        if let Some(m) = num(i + 5, mlen) {
                            let j = i + 5 + mlen;
                            if matches!(bytes.get(j), Some('-') | Some('/')) && digit(j + 1) {
                                let dlen = if digit(j + 2) { 2 } else { 1 };
                                if let Some(d) = num(j + 1, dlen) {
                                    if let Some(iso) = valid_date(y, m, d) {
                                        return Some(iso);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // DD/MM/YYYY, DD-MM-YYYY, DD.MM.YYYY (tahun 2 digit juga)
            let dlen = if digit(i + 1) { 2 } else { 1 };
            if let Some(d) = num(i, dlen) {
                let j = i + dlen;
                if matches!(bytes.get(j), Some('/') | Some('-') | Some('.')) && digit(j + 1) {
                    let mlen = if digit(j + 2) { 2 } else { 1 };
                    if let Some(m) = num(j + 1, mlen) {
                        let k = j + 1 + mlen;
                        if matches!(bytes.get(k), Some('/') | Some('-') | Some('.')) && digit(k + 1) {
                            let ylen = if digit(k + 1) && digit(k + 2) && digit(k + 3) && digit(k + 4) && !digit(k + 5) {
                                4
                            } else if digit(k + 1) && digit(k + 2) && !digit(k + 3) {
                                2
                            } else {
                                0
                            };
                            if ylen > 0 {
                                if let Some(mut y) = num(k + 1, ylen) {
                                    if ylen == 2 {
                                        y += 2000;
                                    }
                                    if let Some(iso) = valid_date(y, m, d) {
                                        return Some(iso);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    // "DD Mon YYYY" / "DD-Mon-YYYY"
    for line in text.lines() {
        let tokens: Vec<&str> = line
            .split(|c: char| c.is_whitespace() || c == '-' || c == '/')
            .filter(|t| !t.is_empty())
            .collect();
        for w in tokens.windows(3) {
            if let (Ok(d), Some(m), Ok(y)) = (
                w[0].trim_matches(|c: char| !c.is_ascii_digit()).parse::<u32>(),
                month_from_word(w[1]),
                w[2].trim_matches(|c: char| !c.is_ascii_digit()).parse::<u32>(),
            ) {
                let y = if y < 100 { y + 2000 } else { y };
                if let Some(iso) = valid_date(y, m, d) {
                    return Some(iso);
                }
            }
        }
    }
    None
}

/// Parse token uang Indonesia/Inggris: "1.500.000", "1.500.000,00",
/// "1,500,000.00", "75.000", "1500000", "99,50". None bila bukan uang.
fn parse_money_token(raw: &str) -> Option<f64> {
    let t: String = raw
        .trim()
        .trim_start_matches("Rp")
        .trim_start_matches("rp")
        .trim_start_matches("IDR")
        .trim()
        .trim_end_matches(",-")
        .trim_end_matches('.')
        .to_string();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    if !t.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let last_dot = t.rfind('.');
    let last_comma = t.rfind(',');
    let normalized = match (last_dot, last_comma) {
        (Some(d), Some(c)) if d > c => t.replace(',', ""),           // 1,500,000.00
        (Some(d), Some(c)) if c > d => t.replace('.', "").replace(',', "."), // 1.500.000,00
        (Some(d), None) => {
            // "75.000" / "1.500.000" = ribuan; "99.50" = desimal.
            let after = &t[d + 1..];
            if after.len() == 3 && t[..d].chars().all(|c| c.is_ascii_digit() || c == '.') {
                t.replace('.', "")
            } else {
                t.clone()
            }
        }
        (None, Some(c)) => {
            let after = &t[c + 1..];
            if after.len() == 3 {
                t.replace(',', "")
            } else {
                t.replace(',', ".")
            }
        }
        _ => t.clone(),
    };
    normalized.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

/// Semua token uang di satu baris: (nilai, teks token asli).
fn money_tokens(line: &str) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for token in line.split(|c: char| c.is_whitespace() || c == ':' || c == '=') {
        let clean = token.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '"' | '\''));
        // Token bisa nempel "Rp75.000" atau "75.000,-".
        let candidate = clean
            .strip_prefix("Rp")
            .or_else(|| clean.strip_prefix("rp"))
            .or_else(|| clean.strip_prefix("IDR"))
            .unwrap_or(clean);
        if candidate.chars().any(|c| c.is_ascii_digit()) {
            if let Some(v) = parse_money_token(candidate) {
                // Hindari nomor kecil polos (qty, tanggal) dianggap uang
                // kecuali ada pemisah ribuan/desimal atau awalan Rp.
                let looks_money = clean.starts_with("Rp")
                    || clean.starts_with("IDR")
                    || candidate.contains('.')
                    || candidate.contains(',')
                    || v >= 1000.0;
                if looks_money {
                    out.push((v, clean.to_string()));
                }
            }
        }
    }
    out
}

fn find_invoice_number(lines: &[&str]) -> Option<String> {
    const KEYWORDS: [&str; 10] = [
        "invoice", "faktur", "no. invoice", "nomor invoice", "no invoice",
        "receipt no", "no. struk", "nomor struk", "inv.", "inv ",
    ];
    for line in lines {
        let lower = line.to_lowercase();
        for kw in KEYWORDS {
            if let Some(pos) = lower.find(kw) {
                let rest = &line[pos + kw.len()..];
                let rest = rest.trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, ':' | '#' | '.' | '-' | '=')
                });
                if let Some(token) = rest.split_whitespace().next() {
                    let token = token.trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '('));
                    if token.len() >= 3 && token.chars().any(|c| c.is_ascii_digit()) {
                        return Some(token.to_string());
                    }
                }
            }
        }
        // Pola mandiri INV-2026-001 / INV/2026/001.
        for token in line.split_whitespace() {
            let up = token.to_uppercase();
            if (up.starts_with("INV-") || up.starts_with("INV/"))
                && token.chars().any(|c| c.is_ascii_digit())
            {
                return Some(
                    token
                        .trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '('))
                        .to_string(),
                );
            }
        }
    }
    None
}

/// Ekstrak field terstruktur dari teks OCR invoice/struk.
/// Murni parsing teks (jalan di semua OS), tidak mengarang field.
pub fn extract_receipt_fields(text: &str) -> Value {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();

    let merchant = lines
        .iter()
        .find(|l| {
            l.chars().any(|c| c.is_alphabetic())
                && parse_money_token(l).is_none()
                && find_date(l).is_none()
        })
        .map(|l| l.chars().take(80).collect::<String>());

    let invoice_number = find_invoice_number(&lines);
    let date = find_date(text);

    // Total: kata kunci terkuat menang; di kelas yang sama, kemunculan
    // terakhir (total biasanya di bawah). Subtotal hanya cadangan.
    // (kelas, urutan baris, nilai, teks)
    let mut best: Option<(u8, usize, f64, String)> = None;
    let mut largest: Option<(f64, String)> = None;
    for (idx, line) in lines.iter().enumerate() {
        let lower = line.to_lowercase();
        for (value, token) in money_tokens(line) {
            if largest.as_ref().map(|(v, _)| value > *v).unwrap_or(true) {
                largest = Some((value, token.clone()));
            }
            let class = if lower.contains("grand total") || lower.contains("total bayar")
                || lower.contains("jumlah bayar") || lower.contains("amount due")
            {
                4
            } else if lower.contains("total") && !lower.contains("subtotal") && !lower.contains("sub total") {
                3
            } else if lower.contains("jumlah") || lower.contains("bayar") {
                2
            } else if lower.contains("subtotal") || lower.contains("sub total") {
                1
            } else {
                0
            };
            if class > 0 {
                let replace = match &best {
                    None => true,
                    Some((c, i, _, _)) => class > *c || (class == *c && idx >= *i),
                };
                if replace {
                    best = Some((class, idx, value, token));
                }
            }
        }
    }
    let (total, total_text, total_source) = match best {
        Some((_, _, v, t)) => (Some(v), Some(t), Some("keyword")),
        None => match largest {
            Some((v, t)) => (Some(v), Some(t), Some("largest_amount")),
            None => (None, None, None),
        },
    };
    let currency = if text.contains("Rp") || text.to_uppercase().contains("IDR") {
        Some("IDR")
    } else {
        None
    };

    json!({
        "merchant": merchant,
        "invoice_number": invoice_number,
        "date": date,
        "total": total,
        "total_text": total_text,
        "total_source": total_source,
        "currency": currency,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipt_fields_indonesian() {
        let text = "TOKO MAKMUR JAYA\nJl. Merdeka No. 10\nInvoice: INV-2026-00123\nTanggal: 16/12/2026\nKopi 2 x 25.000 = 50.000\nRoti 1 x 30.000 = 30.000\nSubtotal Rp80.000\nPajak Rp8.800\nTOTAL BAYAR Rp88.800\nTerima kasih";
        let f = extract_receipt_fields(text);
        assert_eq!(f["merchant"], "TOKO MAKMUR JAYA");
        assert_eq!(f["invoice_number"], "INV-2026-00123");
        assert_eq!(f["date"], "2026-12-16");
        assert_eq!(f["total"], 88800.0);
        assert_eq!(f["total_source"], "keyword");
        assert_eq!(f["currency"], "IDR");
    }

    #[test]
    fn receipt_fields_variants() {
        // Tanggal nama bulan + total format Inggris + grand total menang atas subtotal.
        let text = "Klinik Sehat\nNo. Invoice: 2026/12/0042\n5 Januari 2027\nSub Total 1,500,000.00\nGrand Total 1,650,000.00";
        let f = extract_receipt_fields(text);
        assert_eq!(f["merchant"], "Klinik Sehat");
        assert_eq!(f["invoice_number"], "2026/12/0042");
        assert_eq!(f["date"], "2027-01-05");
        assert_eq!(f["total"], 1650000.0);
        // ISO date + desimal koma Indonesia.
        let f2 = extract_receipt_fields("Warung Bu Tini\n2026-12-01\nTotal: Rp1.250.500,00");
        assert_eq!(f2["date"], "2026-12-01");
        assert_eq!(f2["total"], 1250500.0);
        // Tanpa kata kunci total: jumlah terbesar jadi cadangan, ditandai jujur.
        let f3 = extract_receipt_fields("Bengkel Motor\nServis Rp150.000\nOli Rp75.000");
        assert_eq!(f3["total"], 150000.0);
        assert_eq!(f3["total_source"], "largest_amount");
        assert_eq!(f3["invoice_number"], Value::Null);
        assert_eq!(f3["date"], Value::Null);
    }

    #[test]
    fn money_token_parsing() {
        assert_eq!(parse_money_token("1.500.000"), Some(1500000.0));
        assert_eq!(parse_money_token("1.500.000,00"), Some(1500000.0));
        assert_eq!(parse_money_token("1,500,000.00"), Some(1500000.0));
        assert_eq!(parse_money_token("75.000"), Some(75000.0));
        assert_eq!(parse_money_token("99,50"), Some(99.5));
        assert_eq!(parse_money_token("abc"), None);
        assert_eq!(parse_money_token(""), None);
    }

    #[test]
    fn fallback_and_validation() {
        // Format tidak didukung ditolak di semua OS sebelum engine.
        assert!(ocr_image_bytes(b"bukan gambar", None).is_err());
        assert!(ocr_image_bytes(&[], None).is_err());
        let status = ocr_status();
        assert!(status["available"].is_boolean());
        assert_eq!(status["max_bytes"], MAX_OCR_BYTES);
        #[cfg(not(windows))]
        {
            // PNG valid secara magic byte tetap error jelas di non-Windows.
            let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0];
            let err = ocr_image_bytes(&png, Some("id-ID")).unwrap_err();
            assert!(err.contains("Windows"), "{err}");
            assert_eq!(status["available"], false);
        }
    }
}
