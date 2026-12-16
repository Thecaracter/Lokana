//! Excel power tools lokal (v0.1.2, diperluas v0.1.4): evaluator
//! formula, audit, rekonsiliasi, pivot, cleaning terstruktur,
//! chart data/series. Semua proses lokal di Rust supaya irit
//! token: model hanya menerima ringkasan.
//! Formula yang didukung: aritmetika + - * / ^ %, perbandingan,
//! referensi cell/range (termasuk Sheet!A1), SUM, AVERAGE, COUNT,
//! COUNTA, COUNTIF, SUMIF, SUMIFS, COUNTIFS, AVERAGEIF,
//! AVERAGEIFS, MIN, MAX, IF, IFERROR, ABS, ROUND, VLOOKUP,
//! XLOOKUP, INDEX, MATCH, TEXT, DATE, YEAR, MONTH, DAY, LEFT,
//! RIGHT, MID, LEN, TRIM, SUBSTITUTE, UPPER, LOWER, PROPER,
//! CONCAT, TEXTJOIN. Fungsi lain -> #NAME? jelas, tidak menebak.
//! Nilai cached dari file tetap dibandingkan untuk mendeteksi
//! formula basi/rusak.
//!
//! Tanggal memakai sistem serial 1900 Excel, termasuk bug leap
//! year-nya: serial 60 adalah 1900-02-29 fiktif (DATE(1900,2,29)
//! = 60, DATE(1900,3,1) = 61), persis seperti Excel. Lihat
//! `date_to_serial` / `serial_to_ymd`.

use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Num(f64),
    Text(String),
    Bool(bool),
    Empty,
    Err(String),
}

impl Val {
    pub fn as_num(&self) -> Result<f64, String> {
        match self {
            Val::Num(n) => Ok(*n),
            Val::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
            Val::Empty => Ok(0.0),
            Val::Text(t) => parse_id_number(t).ok_or_else(|| "#VALUE!".to_string()),
            Val::Err(e) => Err(e.clone()),
        }
    }
    pub fn display(&self) -> String {
        match self {
            Val::Num(n) => fmt_num(*n),
            Val::Text(t) => t.clone(),
            Val::Bool(b) => if *b { "TRUE".into() } else { "FALSE".into() },
            Val::Empty => String::new(),
            Val::Err(e) => e.clone(),
        }
    }
    fn truthy(&self) -> Result<bool, String> {
        match self {
            Val::Bool(b) => Ok(*b),
            Val::Num(n) => Ok(*n != 0.0),
            Val::Text(t) => Ok(t.eq_ignore_ascii_case("true")),
            Val::Empty => Ok(false),
            Val::Err(e) => Err(e.clone()),
        }
    }
}

pub fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        let s = format!("{n:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Angka format Indonesia/Inggris: "Rp1.500.000", "1.500,50", "1500.50".
pub fn parse_id_number(s: &str) -> Option<f64> {
    let t = s.trim().replace("Rp", "").replace(' ', "");
    if t.is_empty() {
        return None;
    }
    // 1.500,50 -> 1500.50 ; 1,500.50 -> 1500.50 ; 1500,5 -> 1500.5
    let normalized = if t.contains(',') && t.contains('.') {
        if t.rfind(',') > t.rfind('.') {
            t.replace('.', "").replace(',', ".")
        } else {
            t.replace(',', "")
        }
    } else if t.contains(',') {
        // Koma tunggal: desimal bila bukan pola ribuan 1,500
        let parts: Vec<&str> = t.split(',').collect();
        if parts.len() == 2 && parts[1].len() == 3 && parts[0].len() <= 3 {
            t.replace(',', "")
        } else {
            t.replace(',', ".")
        }
    } else if t.matches('.').count() > 1 {
        t.replace('.', "")
    } else {
        t
    };
    normalized.parse::<f64>().ok()
}

pub fn col_to_idx(col: &str) -> Option<u32> {
    let mut n: u32 = 0;
    for c in col.chars() {
        if !c.is_ascii_alphabetic() {
            return None;
        }
        n = n * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1);
    }
    Some(n)
}

pub fn idx_to_col(mut n: u32) -> String {
    let mut s = String::new();
    while n > 0 {
        let r = (n - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

/// Grid satu sheet: (col,row) 1-based -> (nilai tampil, formula).
#[derive(Default, Clone)]
pub struct SheetGrid {
    pub name: String,
    pub cells: HashMap<(u32, u32), (String, String)>,
    pub max_row: u32,
    pub max_col: u32,
}

impl SheetGrid {
    pub fn value(&self, col: u32, row: u32) -> String {
        self.cells.get(&(col, row)).map(|c| c.0.clone()).unwrap_or_default()
    }
    pub fn formula(&self, col: u32, row: u32) -> String {
        self.cells.get(&(col, row)).map(|c| c.1.clone()).unwrap_or_default()
    }
    pub fn rows(&self, limit: u32) -> Vec<Vec<String>> {
        (1..=self.max_row.min(limit))
            .map(|r| (1..=self.max_col).map(|c| self.value(c, r)).collect())
            .collect()
    }
}

pub struct Evaluator<'a> {
    pub sheets: &'a [SheetGrid],
    cache: HashMap<(usize, u32, u32), Val>,
    visiting: HashSet<(usize, u32, u32)>,
    /// Column indexes for exact-match lookups (v0.1.3):
    /// (sheet, col, first_row, last_row) -> normalized key ->
    /// rows carrying that key. Built lazily once per column
    /// range, so repeated VLOOKUP/XLOOKUP/MATCH/COUNTIF/SUMIF
    /// over a large sheet stop rescanning every row.
    column_indexes: HashMap<(usize, u32, u32, u32), HashMap<String, Vec<u32>>>,
    pub index_builds: usize,
    pub index_hits: usize,
}

fn index_key(v: &Val) -> Option<String> {
    match v {
        Val::Empty | Val::Err(_) => None,
        Val::Num(n) => Some(format!("n:{n:.10}")),
        Val::Bool(b) => Some(format!("b:{b}")),
        Val::Text(t) => {
            let t = t.trim().to_lowercase();
            if t.is_empty() { None } else { Some(format!("t:{t}")) }
        }
    }
}

impl<'a> Evaluator<'a> {
    pub fn new(sheets: &'a [SheetGrid]) -> Self {
        Self {
            sheets,
            cache: HashMap::new(),
            visiting: HashSet::new(),
            column_indexes: HashMap::new(),
            index_builds: 0,
            index_hits: 0,
        }
    }

    /// Rows in `col`/`r1..=r2` whose value exactly matches
    /// `key`, via the lazy column index. Returns None when the
    /// key cannot be indexed (empty/error), so callers fall
    /// back to the linear scan and semantics stay identical.
    fn indexed_rows(
        &mut self,
        sheet: usize,
        col: u32,
        r1: u32,
        r2: u32,
        key: &Val,
    ) -> Option<Vec<u32>> {
        let wanted = index_key(key)?;
        let cache_key = (sheet, col, r1.min(r2), r1.max(r2));
        if self.column_indexes.contains_key(&cache_key) {
            self.index_hits += 1;
        } else {
            let mut index: HashMap<String, Vec<u32>> = HashMap::new();
            for r in cache_key.2..=cache_key.3 {
                let v = self.cell(sheet, col, r);
                if let Some(k) = index_key(&v) {
                    index.entry(k).or_default().push(r);
                }
            }
            self.column_indexes.insert(cache_key, index);
            self.index_builds += 1;
        }
        Some(
            self.column_indexes
                .get(&cache_key)
                .and_then(|index| index.get(&wanted))
                .cloned()
                .unwrap_or_default(),
        )
    }

    fn sheet_idx(&self, name: Option<&str>, current: usize) -> Result<usize, String> {
        match name {
            None => Ok(current),
            Some(n) => self
                .sheets
                .iter()
                .position(|s| s.name.eq_ignore_ascii_case(n))
                .ok_or_else(|| "#REF!".to_string()),
        }
    }

    pub fn cell(&mut self, sheet: usize, col: u32, row: u32) -> Val {
        let key = (sheet, col, row);
        if let Some(v) = self.cache.get(&key) {
            return v.clone();
        }
        if !self.visiting.insert(key) {
            return Val::Err("#CIRCULAR!".into());
        }
        let (raw, formula) = self.sheets[sheet]
            .cells
            .get(&(col, row))
            .cloned()
            .unwrap_or_default();
        let out = if !formula.trim().is_empty() {
            let f = formula.trim().trim_start_matches('=');
            match self.eval_expr(f, sheet) {
                Ok(v) => v,
                Err(e) => Val::Err(e),
            }
        } else if raw.trim().is_empty() {
            Val::Empty
        } else if let Some(n) = parse_id_number(&raw) {
            // Hindari mengubah kode/nomor HP berawalan 0 jadi angka.
            if raw.trim().len() > 1 && raw.trim().starts_with('0') && !raw.trim().starts_with("0.") && !raw.trim().starts_with("0,") {
                Val::Text(raw)
            } else {
                Val::Num(n)
            }
        } else if raw.eq_ignore_ascii_case("true") {
            Val::Bool(true)
        } else if raw.eq_ignore_ascii_case("false") {
            Val::Bool(false)
        } else {
            Val::Text(raw)
        };
        self.visiting.remove(&key);
        self.cache.insert(key, out.clone());
        out
    }

    fn range_vals(&mut self, sheet: usize, c1: u32, r1: u32, c2: u32, r2: u32) -> Vec<Val> {
        let mut out = Vec::new();
        for r in r1.min(r2)..=r1.max(r2) {
            for c in c1.min(c2)..=c1.max(c2) {
                out.push(self.cell(sheet, c, r));
                if out.len() > 200_000 {
                    return out;
                }
            }
        }
        out
    }

    pub fn eval_expr(&mut self, expr: &str, sheet: usize) -> Result<Val, String> {
        let mut p = Parser { chars: expr.chars().collect(), pos: 0 };
        let v = p.parse_comparison(self, sheet)?;
        p.skip_ws();
        if p.pos < p.chars.len() {
            return Err("#VALUE!".into());
        }
        Ok(v)
    }
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }
    fn peek(&mut self) -> Option<char> {
        self.skip_ws();
        self.chars.get(self.pos).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn parse_comparison(&mut self, ev: &mut Evaluator, sheet: usize) -> Result<Val, String> {
        let left = self.parse_add(ev, sheet)?;
        for op in [">=", "<=", "<>", ">", "<", "="] {
            let save = self.pos;
            self.skip_ws();
            let rest: String = self.chars[self.pos..].iter().collect();
            if rest.starts_with(op) {
                self.pos += op.len();
                let right = self.parse_add(ev, sheet)?;
                let cmp = compare(&left, &right);
                let b = match op {
                    ">=" => cmp >= 0,
                    "<=" => cmp <= 0,
                    "<>" => cmp != 0,
                    ">" => cmp > 0,
                    "<" => cmp < 0,
                    _ => cmp == 0,
                };
                return Ok(Val::Bool(b));
            }
            self.pos = save;
        }
        Ok(left)
    }
    fn parse_add(&mut self, ev: &mut Evaluator, sheet: usize) -> Result<Val, String> {
        let mut left = self.parse_mul(ev, sheet)?;
        loop {
            if self.eat('+') {
                let r = self.parse_mul(ev, sheet)?;
                left = Val::Num(left.as_num()? + r.as_num()?);
            } else if self.eat('-') {
                let r = self.parse_mul(ev, sheet)?;
                left = Val::Num(left.as_num()? - r.as_num()?);
            } else if self.eat('&') {
                let r = self.parse_mul(ev, sheet)?;
                left = Val::Text(format!("{}{}", left.display(), r.display()));
            } else {
                break;
            }
        }
        Ok(left)
    }
    fn parse_mul(&mut self, ev: &mut Evaluator, sheet: usize) -> Result<Val, String> {
        let mut left = self.parse_pow(ev, sheet)?;
        loop {
            if self.eat('*') {
                let r = self.parse_pow(ev, sheet)?;
                left = Val::Num(left.as_num()? * r.as_num()?);
            } else if self.eat('/') {
                let r = self.parse_pow(ev, sheet)?.as_num()?;
                if r == 0.0 {
                    return Err("#DIV/0!".into());
                }
                left = Val::Num(left.as_num()? / r);
            } else {
                break;
            }
        }
        Ok(left)
    }
    fn parse_pow(&mut self, ev: &mut Evaluator, sheet: usize) -> Result<Val, String> {
        let left = self.parse_unary(ev, sheet)?;
        if self.eat('^') {
            let r = self.parse_pow(ev, sheet)?;
            return Ok(Val::Num(left.as_num()?.powf(r.as_num()?)));
        }
        Ok(left)
    }
    fn parse_unary(&mut self, ev: &mut Evaluator, sheet: usize) -> Result<Val, String> {
        if self.eat('-') {
            return Ok(Val::Num(-self.parse_unary(ev, sheet)?.as_num()?));
        }
        if self.eat('+') {
            return self.parse_unary(ev, sheet);
        }
        let v = self.parse_atom(ev, sheet)?;
        if self.eat('%') {
            return Ok(Val::Num(v.as_num()? / 100.0));
        }
        Ok(v)
    }

    /// Baca argumen fungsi mentah (pisah koma/semicolon di level atas).
    fn read_args(&mut self) -> Result<Vec<String>, String> {
        // pos tepat setelah '('
        let mut args = Vec::new();
        let mut depth = 0i32;
        let mut in_str = false;
        let mut cur = String::new();
        while self.pos < self.chars.len() {
            let c = self.chars[self.pos];
            self.pos += 1;
            if in_str {
                cur.push(c);
                if c == '"' {
                    in_str = false;
                }
                continue;
            }
            match c {
                '"' => {
                    in_str = true;
                    cur.push(c);
                }
                '(' => {
                    depth += 1;
                    cur.push(c);
                }
                ')' => {
                    if depth == 0 {
                        if !cur.trim().is_empty() || !args.is_empty() {
                            args.push(cur.trim().to_string());
                        }
                        return Ok(args);
                    }
                    depth -= 1;
                    cur.push(c);
                }
                ',' | ';' if depth == 0 => {
                    args.push(cur.trim().to_string());
                    cur = String::new();
                }
                _ => cur.push(c),
            }
        }
        Err("#VALUE!".into())
    }

    fn parse_atom(&mut self, ev: &mut Evaluator, sheet: usize) -> Result<Val, String> {
        self.skip_ws();
        match self.peek() {
            Some('(') => {
                self.pos += 1;
                let v = self.parse_comparison(ev, sheet)?;
                if !self.eat(')') {
                    return Err("#VALUE!".into());
                }
                Ok(v)
            }
            Some('"') => {
                self.pos += 1;
                let mut s = String::new();
                while self.pos < self.chars.len() {
                    let c = self.chars[self.pos];
                    self.pos += 1;
                    if c == '"' {
                        if self.chars.get(self.pos) == Some(&'"') {
                            s.push('"');
                            self.pos += 1;
                        } else {
                            break;
                        }
                    } else {
                        s.push(c);
                    }
                }
                Ok(Val::Text(s))
            }
            Some(c) if c.is_ascii_digit() || c == '.' => {
                let start = self.pos;
                while self.pos < self.chars.len()
                    && (self.chars[self.pos].is_ascii_digit() || self.chars[self.pos] == '.')
                {
                    self.pos += 1;
                }
                let txt: String = self.chars[start..self.pos].iter().collect();
                txt.parse::<f64>().map(Val::Num).map_err(|_| "#VALUE!".to_string())
            }
            Some(_) => {
                // Identifier: fungsi, TRUE/FALSE, referensi, Sheet!A1, 'Sheet Name'!A1
                let ident = self.read_ident()?;
                if self.peek() == Some('(') {
                    self.pos += 1;
                    let args = self.read_args()?;
                    return call_function(ev, sheet, &ident.to_uppercase(), &args);
                }
                if ident.eq_ignore_ascii_case("true") {
                    return Ok(Val::Bool(true));
                }
                if ident.eq_ignore_ascii_case("false") {
                    return Ok(Val::Bool(false));
                }
                // Referensi tunggal (range hanya valid sebagai argumen fungsi)
                let (sh, col, row) = parse_ref(&ident, ev, sheet)?;
                Ok(ev.cell(sh, col, row))
            }
            None => Err("#VALUE!".into()),
        }
    }

    fn read_ident(&mut self) -> Result<String, String> {
        self.skip_ws();
        let mut s = String::new();
        if self.peek() == Some('\'') {
            self.pos += 1;
            while self.pos < self.chars.len() && self.chars[self.pos] != '\'' {
                s.push(self.chars[self.pos]);
                self.pos += 1;
            }
            self.pos += 1; // closing quote
            if self.peek() == Some('!') {
                s.push('!');
                self.pos += 1;
            }
        }
        while self.pos < self.chars.len() {
            let c = self.chars[self.pos];
            if c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '$' || c == '!' {
                s.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }
        if s.is_empty() {
            return Err("#VALUE!".into());
        }
        Ok(s)
    }
}

fn compare(a: &Val, b: &Val) -> i32 {
    if let (Ok(x), Ok(y)) = (a.as_num(), b.as_num()) {
        if !matches!(a, Val::Text(_)) || !matches!(b, Val::Text(_)) {
            return if x < y { -1 } else if x > y { 1 } else { 0 };
        }
    }
    let (x, y) = (a.display().to_lowercase(), b.display().to_lowercase());
    if x < y { -1 } else if x > y { 1 } else { 0 }
}

/// "A1", "$B$12", "Sheet2!C3", "'Data Kongsi'!D4"
fn parse_ref(ident: &str, ev: &Evaluator, sheet: usize) -> Result<(usize, u32, u32), String> {
    let (sheet_name, cell_part) = match ident.rsplit_once('!') {
        Some((s, c)) => (Some(s.trim_matches('\'')), c),
        None => (None, ident),
    };
    let clean = cell_part.replace('$', "");
    let split = clean.find(|c: char| c.is_ascii_digit()).ok_or("#REF!")?;
    let (col_s, row_s) = clean.split_at(split);
    let col = col_to_idx(col_s).ok_or("#REF!")?;
    let row: u32 = row_s.parse().map_err(|_| "#REF!".to_string())?;
    Ok((ev.sheet_idx(sheet_name, sheet)?, col, row))
}

fn arg_vals(ev: &mut Evaluator, sheet: usize, arg: &str) -> Result<Vec<Val>, String> {
    let a = arg.trim();
    // Range A1:B9 atau Sheet!A1:B9
    if let Some((left, right)) = a.split_once(':') {
        if let (Ok((sh, c1, r1)), Ok((_, c2, r2))) = (parse_ref(left, ev, sheet), parse_ref(right, ev, sheet)) {
            return Ok(ev.range_vals(sh, c1, r1, c2, r2));
        }
    }
    Ok(vec![ev.eval_expr(a, sheet)?])
}

fn nums(vals: &[Val]) -> Vec<f64> {
    vals.iter().filter_map(|v| match v {
        Val::Num(n) => Some(*n),
        Val::Text(t) => parse_id_number(t),
        _ => None,
    }).collect()
}

/// Target kriteria teks: angka bila bisa, lalu tanggal teks
/// (jadi serial, supaya ">=2026-01-01" bekerja atas cell serial
/// maupun cell teks tanggal), selain itu teks apa adanya.
fn criteria_target(rest: &str) -> Val {
    let rest = rest.trim();
    if let Some(n) = parse_id_number(rest) {
        Val::Num(n)
    } else if let Some(serial) = parse_date_text(rest) {
        Val::Num(serial)
    } else {
        Val::Text(rest.to_string())
    }
}

/// Wildcard Excel: `*` = urutan karakter apa pun, `?` = satu
/// karakter, `~*`/`~?`/`~~` = karakter literal. Case-insensitive.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    #[derive(PartialEq)]
    enum Tok {
        AnySeq,
        AnyOne,
        Lit(char),
    }
    let mut toks = Vec::new();
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '*' => toks.push(Tok::AnySeq),
            '?' => toks.push(Tok::AnyOne),
            '~' => match chars.next() {
                Some(esc @ ('*' | '?' | '~')) => toks.push(Tok::Lit(esc)),
                Some(other) => {
                    toks.push(Tok::Lit('~'));
                    toks.push(Tok::Lit(other));
                }
                None => toks.push(Tok::Lit('~')),
            },
            _ => toks.push(Tok::Lit(c)),
        }
    }
    let text: Vec<char> = text.chars().collect();
    // DP klasik wildcard, O(pola x teks); pola kriteria pendek.
    let mut dp = vec![vec![false; text.len() + 1]; toks.len() + 1];
    dp[0][0] = true;
    for i in 1..=toks.len() {
        if toks[i - 1] == Tok::AnySeq {
            dp[i][0] = dp[i - 1][0];
        }
    }
    for i in 1..=toks.len() {
        for j in 1..=text.len() {
            dp[i][j] = match &toks[i - 1] {
                Tok::AnySeq => dp[i - 1][j] || dp[i][j - 1],
                Tok::AnyOne => dp[i - 1][j - 1],
                Tok::Lit(c) => {
                    dp[i - 1][j - 1]
                        && c.to_lowercase().eq(text[j - 1].to_lowercase())
                }
            };
        }
    }
    dp[toks.len()][text.len()]
}

fn criteria_match(v: &Val, crit: &Val) -> bool {
    if matches!(v, Val::Err(_)) {
        return false;
    }
    let c = crit.display();
    for op in [">=", "<=", "<>", ">", "<", "="] {
        if let Some(rest) = c.strip_prefix(op) {
            if rest.trim().is_empty() {
                // "=" menghitung cell kosong, "<>" yang tidak kosong.
                return match op {
                    "=" => matches!(v, Val::Empty) || v.display().is_empty(),
                    "<>" => !(matches!(v, Val::Empty) || v.display().is_empty()),
                    _ => false,
                };
            }
            let target = criteria_target(rest);
            // Cell teks tanggal dibandingkan sebagai serial juga.
            let lhs = match v {
                Val::Text(t) if matches!(target, Val::Num(_)) => {
                    parse_date_text(t).map(Val::Num).unwrap_or_else(|| v.clone())
                }
                _ => v.clone(),
            };
            let cmp = compare(&lhs, &target);
            return match op {
                ">=" => cmp >= 0,
                "<=" => cmp <= 0,
                "<>" => cmp != 0,
                ">" => cmp > 0,
                "<" => cmp < 0,
                _ => cmp == 0,
            };
        }
    }
    if c.contains('*') || c.contains('?') {
        return wildcard_match(&c, &v.display());
    }
    // Jalur cepat teks persis (kriteria paling umum di IFS).
    if let (Val::Text(vt), Val::Text(ct)) = (v, crit) {
        if vt.eq_ignore_ascii_case(ct) {
            return true;
        }
    }
    // Kriteria tanggal teks atas cell serial (dan sebaliknya).
    // Tanggal selalu mengandung digit; lewati parse untuk teks
    // biasa supaya scan IFS besar tidak membayar parse per baris.
    if let Val::Text(t) = crit {
        if t.chars().any(|c| c.is_ascii_digit()) {
            if let Some(serial) = parse_date_text(t) {
                return match v {
                    Val::Num(n) => (*n - serial).abs() < 0.5,
                    Val::Text(vt) => parse_date_text(vt)
                        .map(|s| (s - serial).abs() < 0.5)
                        .unwrap_or(false),
                    _ => false,
                };
            }
        }
    }
    compare(v, crit) == 0
}

// ---- Tanggal: serial Excel sistem 1900 (termasuk bug leap) ----
//
// Serial 1 = 1900-01-01. Excel menganggap 1900 tahun kabisat,
// jadi serial 60 = 1900-02-29 yang sebenarnya tidak pernah ada
// dan serial 61 = 1900-03-01. Konversi di bawah meniru persis:
// tanggal >= 1900-03-01 digeser +1, dan 1900-02-29 diterima
// sebagai serial 60. Serial 0 = "1900-01-00" (YEAR 1899, MONTH
// 1, DAY 0) seperti Excel; serial negatif -> #NUM!.

const MAX_SERIAL: f64 = 2_958_465.0; // 9999-12-31

/// Hari sejak epoch sipil (algoritma Howard Hinnant).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = ((m + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if is_leap(y) { 29 } else { 28 },
        _ => 0,
    }
}

/// (tahun, bulan, hari) sipil valid -> serial Excel.
/// 1900-02-29 fiktif diterima sebagai 60 (bug Excel).
fn ymd_to_serial(y: i64, m: u32, d: u32) -> Option<f64> {
    if (y, m, d) == (1900, 2, 29) {
        return Some(60.0);
    }
    if !(1..=12).contains(&m) || d == 0 || d > days_in_month(y, m) {
        return None;
    }
    let mut serial = days_from_civil(y, m, d) - days_from_civil(1899, 12, 31);
    if (y, m, d) >= (1900, 3, 1) {
        serial += 1; // lompatan bug leap 1900
    }
    if (0..=MAX_SERIAL as i64).contains(&serial) {
        Some(serial as f64)
    } else {
        None
    }
}

/// Serial Excel -> (tahun, bulan, hari); bagian pecahan (jam)
/// diabaikan. Serial 60 -> 1900-02-29 fiktif, 0 -> (1899,1,0).
fn serial_to_ymd(serial: f64) -> Result<(i64, u32, u32), String> {
    if !serial.is_finite() || serial < 0.0 || serial > MAX_SERIAL {
        return Err("#NUM!".into());
    }
    let s = serial.trunc() as i64;
    match s {
        0 => Ok((1899, 1, 0)),
        60 => Ok((1900, 2, 29)),
        _ => {
            // Di atas bug leap, serial satu lebih besar dari
            // hitungan sipil murni.
            let civil = if s > 60 { s - 1 } else { s };
            Ok(civil_from_days(days_from_civil(1899, 12, 31) + civil))
        }
    }
}

const MONTHS_ID: [&str; 12] = [
    "Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli",
    "Agustus", "September", "Oktober", "November", "Desember",
];
const MONTHS_ID_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep",
    "Okt", "Nov", "Des",
];
const MONTHS_EN: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July",
    "August", "September", "October", "November", "December",
];
const MONTHS_EN_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep",
    "Oct", "Nov", "Dec",
];
const DAYS_ID: [&str; 7] = ["Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu"];
const DAYS_EN: [&str; 7] = [
    "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday",
];

fn month_from_name(name: &str) -> Option<u32> {
    let n = name.trim().trim_end_matches('.').to_lowercase();
    let aliases: [(&str, u32); 8] = [
        ("sept", 9), ("ags", 8), ("agust", 8), ("oktober", 10),
        ("nopember", 11), ("nop", 11), ("pebruari", 2), ("maret", 3),
    ];
    for (alias, m) in aliases {
        if n == alias {
            return Some(m);
        }
    }
    for (i, full) in MONTHS_ID.iter().chain(MONTHS_EN.iter()).enumerate() {
        if n == full.to_lowercase() {
            return Some((i % 12) as u32 + 1);
        }
    }
    for (i, short) in MONTHS_ID_SHORT.iter().chain(MONTHS_EN_SHORT.iter()).enumerate() {
        if n == short.to_lowercase() {
            return Some((i % 12) as u32 + 1);
        }
    }
    None
}

/// Teks tanggal -> serial. Format yang diterima:
/// `yyyy-mm-dd`, `yyyy/mm/dd`, `dd/mm/yyyy`, `dd-mm-yyyy`,
/// `dd.mm.yyyy`, `dd mmm yyyy` / `dd MMMM yyyy` (nama bulan
/// Indonesia/Inggris), `mmm dd, yyyy`. Urutan hari-bulan
/// (Indonesia); `mm/dd/yyyy` hanya dipakai bila tafsir
/// hari-bulan mustahil (mis. 12/25/2026). Jam di belakang
/// tanggal (setelah spasi/T) diabaikan. Tanggal tidak valid
/// (2026-02-29) -> None, kecuali 1900-02-29 fiktif Excel.
pub fn parse_date_text(s: &str) -> Option<f64> {
    let raw = s.trim();
    if raw.is_empty() {
        return None;
    }
    // Buang bagian jam di belakang: "2026-01-15 10:30",
    // "2026-01-15T10:30", "17 Agustus 2026 10:30:00".
    // 'T' pemisah ISO hanya di antara digit (bukan di "OKT").
    let bytes = raw.as_bytes();
    let iso_t = (1..bytes.len().saturating_sub(1))
        .find(|&i| bytes[i] == b'T' && bytes[i - 1].is_ascii_digit() && bytes[i + 1].is_ascii_digit());
    let without_t = iso_t.map(|i| &raw[..i]).unwrap_or(raw);
    let date_part = match without_t.rsplit_once(' ') {
        Some((d, time))
            if time.contains(':')
                && time.chars().all(|c| c.is_ascii_digit() || c == ':' || c == '.') =>
        {
            d
        }
        _ => without_t,
    }
    .trim()
    .trim_end_matches(',');
    // Bentuk bernama: token dipisah spasi/strip/koma.
    let tokens: Vec<&str> = date_part
        .split(|c: char| c == ' ' || c == '-' || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.len() == 3 {
        // dd mmm yyyy
        if let (Ok(d), Some(m), Ok(y)) = (
            tokens[0].parse::<u32>(),
            month_from_name(tokens[1]),
            tokens[2].parse::<i64>(),
        ) {
            return ymd_to_serial(y, m, d);
        }
        // mmm dd yyyy
        if let (Some(m), Ok(d), Ok(y)) = (
            month_from_name(tokens[0]),
            tokens[1].parse::<u32>(),
            tokens[2].parse::<i64>(),
        ) {
            return ymd_to_serial(y, m, d);
        }
    }
    let parts: Vec<&str> = date_part
        .split(|c| c == '-' || c == '/' || c == '.')
        .collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let (a, b, c) = (
        parts[0].parse::<i64>().ok()?,
        parts[1].parse::<u32>().ok()?,
        parts[2].parse::<i64>().ok()?,
    );
    if parts[0].len() == 4 {
        // yyyy-mm-dd
        ymd_to_serial(a, b, c as u32)
    } else if parts[2].len() == 4 || c > 31 {
        // dd/mm/yyyy; fallback mm/dd/yyyy bila bulan mustahil.
        ymd_to_serial(c, b, a as u32)
            .or_else(|| ymd_to_serial(c, a as u32, b))
    } else {
        None
    }
}

/// Argumen YEAR/MONTH/DAY/TEXT tanggal: serial angka, angka
/// teks, atau teks tanggal.
fn val_to_serial(v: &Val) -> Result<f64, String> {
    match v {
        Val::Err(e) => Err(e.clone()),
        Val::Text(t) => parse_date_text(t)
            .or_else(|| parse_id_number(t))
            .ok_or_else(|| "#VALUE!".to_string()),
        _ => v.as_num(),
    }
}

// ---- TEXT(value, format) ----

fn group_thousands(int_part: &str) -> String {
    let mut out = String::new();
    for (i, c) in int_part.chars().enumerate() {
        if i > 0 && (int_part.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Format angka TEXT: `0`, `0.00`, `#,##0`, `#,##0.00`, `0%`,
/// `0.00%` (dan varian jumlah desimal lain). Pemisah mengikuti
/// kode format apa adanya: `,` ribuan, `.` desimal. Format di
/// luar pola ini -> #VALUE! jelas, tidak menebak.
fn text_number(value: f64, fmt: &str) -> Result<String, String> {
    let (body, percent) = match fmt.strip_suffix('%') {
        Some(b) => (b, true),
        None => (fmt, false),
    };
    let (int_fmt, frac_fmt) = match body.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (body, None),
    };
    let grouping = match int_fmt {
        "0" => false,
        "#,##0" => true,
        _ => return Err(format!("#VALUE! (format TEXT '{fmt}' belum didukung)")),
    };
    let decimals = match frac_fmt {
        None => 0,
        Some(f) if !f.is_empty() && f.chars().all(|c| c == '0') => f.len(),
        _ => return Err(format!("#VALUE! (format TEXT '{fmt}' belum didukung)")),
    };
    let scaled = if percent { value * 100.0 } else { value };
    let rendered = format!("{:.*}", decimals, scaled);
    let (sign, digits) = match rendered.strip_prefix('-') {
        Some(d) => ("-", d),
        None => ("", rendered.as_str()),
    };
    let (int_digits, frac_digits) = match digits.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (digits, None),
    };
    let mut out = String::from(sign);
    out.push_str(&if grouping {
        group_thousands(int_digits)
    } else {
        int_digits.to_string()
    });
    if let Some(f) = frac_digits {
        out.push('.');
        out.push_str(f);
    }
    if percent {
        out.push('%');
    }
    Ok(out)
}

/// Format tanggal TEXT: token `yyyy`, `yy`, `mmmm`, `mmm`, `mm`,
/// `m`, `dddd`, `ddd`, `dd`, `d` dengan pemisah bebas, mis.
/// `yyyy-mm-dd`, `dd/mm/yyyy`, `dd mmm yyyy`. Nama bulan/hari
/// Indonesia secara bawaan; awalan locale `[$-en-US]` /
/// `[$-id-ID]` memilih bahasa. Literal dalam tanda kutip dan
/// `\x` diteruskan apa adanya. Token lain -> #VALUE! jelas.
fn text_date(serial: f64, fmt: &str) -> Result<String, String> {
    let (english, fmt) = if let Some(rest) = fmt.strip_prefix("[$-") {
        match rest.split_once(']') {
            Some((locale, body)) => (
                locale.to_lowercase().starts_with("en"),
                body,
            ),
            None => return Err(format!("#VALUE! (format TEXT '{fmt}' belum didukung)")),
        }
    } else {
        (false, fmt)
    };
    let (y, m, d) = serial_to_ymd(serial)?;
    // Hari dalam seminggu: serial 1 = Senin; di atas bug leap
    // geser satu (serial 61 = Kamis 1900-03-01).
    let s = serial.trunc() as i64;
    let weekday = if s > 60 { (s - 2).rem_euclid(7) } else { (s - 1).rem_euclid(7) } as usize;
    let months = if english { &MONTHS_EN } else { &MONTHS_ID };
    let months_short = if english { &MONTHS_EN_SHORT } else { &MONTHS_ID_SHORT };
    let days = if english { &DAYS_EN } else { &DAYS_ID };

    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '"' => {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    out.push(chars[i]);
                    i += 1;
                }
                i += 1; // kutip penutup (atau akhir string)
            }
            '\\' if i + 1 < chars.len() => {
                out.push(chars[i + 1]);
                i += 2;
            }
            'y' | 'm' | 'd' => {
                let mut j = i;
                while j < chars.len() && chars[j] == c {
                    j += 1;
                }
                let token: String = chars[i..j].iter().collect();
                let piece = match token.as_str() {
                    "yyyy" => format!("{y:04}"),
                    "yy" => format!("{:02}", y.rem_euclid(100)),
                    "mmmm" => months[(m - 1) as usize].to_string(),
                    "mmm" => months_short[(m - 1) as usize].to_string(),
                    "mm" => format!("{m:02}"),
                    "m" => format!("{m}"),
                    "dddd" => days[weekday].to_string(),
                    "ddd" => days[weekday][..3].to_string(),
                    "dd" => format!("{d:02}"),
                    "d" => format!("{d}"),
                    _ => {
                        return Err(format!(
                            "#VALUE! (format TEXT '{fmt}' belum didukung)"
                        ))
                    }
                };
                out.push_str(&piece);
                i = j;
            }
            // Pemisah umum diteruskan; huruf lain tidak ditebak.
            '-' | '/' | '.' | ' ' | ',' | ':' | '(' | ')' => {
                out.push(c);
                i += 1;
            }
            _ => return Err(format!("#VALUE! (format TEXT '{fmt}' belum didukung)")),
        }
    }
    Ok(out)
}

fn is_date_format(fmt: &str) -> bool {
    let body = fmt
        .strip_prefix("[$-")
        .and_then(|r| r.split_once(']').map(|(_, b)| b))
        .unwrap_or(fmt);
    // Di luar literal berkutip, token y/d/mmm+ menandai tanggal.
    let mut in_quote = false;
    let mut plain = String::new();
    for c in body.chars() {
        if c == '"' {
            in_quote = !in_quote;
        } else if !in_quote {
            plain.push(c);
        }
    }
    plain.contains('y') || plain.contains('d') || plain.contains("mmm")
}

// ---- Bantuan argumen fungsi baru ----

fn need_args(name: &str, args: &[String], min: usize) -> Result<(), String> {
    if args.len() < min || args.iter().take(min).any(|a| a.trim().is_empty()) {
        Err("#VALUE!".into())
    } else {
        let _ = name;
        Ok(())
    }
}

/// Teks argumen; error cell diteruskan, bukan ditampilkan.
fn text_arg(v: &Val) -> Result<String, String> {
    match v {
        Val::Err(e) => Err(e.clone()),
        _ => Ok(v.display()),
    }
}

fn int_arg(v: &Val) -> Result<i64, String> {
    Ok(v.as_num()?.trunc() as i64)
}

/// Angka untuk agregasi IFS: angka dan angka-teks dihitung,
/// kosong/teks/logika diabaikan (seperti SUM atas range),
/// error diteruskan.
fn agg_num(v: &Val) -> Result<Option<f64>, String> {
    match v {
        Val::Num(n) => Ok(Some(*n)),
        Val::Text(t) => Ok(parse_id_number(t)),
        Val::Err(e) => Err(e.clone()),
        _ => Ok(None),
    }
}

/// Inti SUMIFS/COUNTIFS/AVERAGEIFS/AVERAGEIF: kumpulkan nilai
/// `value_range` (None untuk COUNTIFS) pada posisi yang cocok
/// dengan semua pasangan (range kriteria, kriteria). Semua
/// range harus sama panjang, selain itu #VALUE! seperti Excel.
fn ifs_collect(
    ev: &mut Evaluator,
    sheet: usize,
    value_arg: Option<&str>,
    pairs: &[String],
) -> Result<Vec<Val>, String> {
    if pairs.is_empty() || pairs.len() % 2 != 0 {
        return Err("#VALUE!".into());
    }
    let mut crit_ranges: Vec<Vec<Val>> = Vec::new();
    let mut crits: Vec<Val> = Vec::new();
    for pair in pairs.chunks(2) {
        crit_ranges.push(arg_vals(ev, sheet, &pair[0])?);
        crits.push(ev.eval_expr(&pair[1], sheet)?);
    }
    let len = crit_ranges[0].len();
    if crit_ranges.iter().any(|r| r.len() != len) {
        return Err("#VALUE!".into());
    }
    let values = match value_arg {
        Some(arg) => {
            let vals = arg_vals(ev, sheet, arg)?;
            if vals.len() != len {
                return Err("#VALUE!".into());
            }
            vals
        }
        None => vec![Val::Empty; len],
    };
    let mut out = Vec::new();
    for i in 0..len {
        if crit_ranges
            .iter()
            .zip(&crits)
            .all(|(range, crit)| criteria_match(&range[i], crit))
        {
            out.push(values[i].clone());
        }
    }
    Ok(out)
}

fn call_function(ev: &mut Evaluator, sheet: usize, name: &str, args: &[String]) -> Result<Val, String> {
    // Fungsi baru Excel tersimpan di .xlsx dengan prefix
    // _xlfn. (mis. _xlfn.TEXTJOIN, _xlfn.CONCAT) dan sebagian
    // dengan _xlfn._xlws. (dynamic array). Normalisasi dulu
    // sebelum dispatch; `name` sudah uppercase dari parser.
    let mut name = name;
    loop {
        if let Some(rest) = name.strip_prefix("_XLFN._XLWS.") {
            name = rest;
        } else if let Some(rest) = name.strip_prefix("_XLFN.") {
            name = rest;
        } else if let Some(rest) = name.strip_prefix("_XLWS.") {
            name = rest;
        } else {
            break;
        }
    }
    match name {
        "SUM" | "AVERAGE" | "COUNT" | "COUNTA" | "MIN" | "MAX" => {
            let mut all = Vec::new();
            for a in args {
                all.extend(arg_vals(ev, sheet, a)?);
            }
            let ns = nums(&all);
            Ok(match name {
                "SUM" => Val::Num(ns.iter().sum()),
                "AVERAGE" => {
                    if ns.is_empty() { return Err("#DIV/0!".into()); }
                    Val::Num(ns.iter().sum::<f64>() / ns.len() as f64)
                }
                "COUNT" => Val::Num(ns.len() as f64),
                "COUNTA" => Val::Num(all.iter().filter(|v| !matches!(v, Val::Empty)).count() as f64),
                "MIN" => Val::Num(ns.iter().cloned().fold(f64::INFINITY, f64::min)),
                _ => Val::Num(ns.iter().cloned().fold(f64::NEG_INFINITY, f64::max)),
            })
        }
        "COUNTIF" | "SUMIF" => {
            if args.len() < 2 {
                return Err("#VALUE!".into());
            }
            let crit = ev.eval_expr(&args[1], sheet)?;
            // Exact-match criteria over a single column use the
            // column index (v0.1.3); operators/wildcards keep
            // the linear scan below, semantics unchanged.
            let crit_text = crit.display();
            // Indeks hanya untuk teks non-angka/non-tanggal murni:
            // kriteria angka/tanggal juga harus cocok dengan cell
            // teks ("100", "2026-01-01") yang tidak terindeks sama.
            let exact = matches!(crit, Val::Text(_))
                && !crit_text.starts_with(['>', '<', '='])
                && !crit_text.contains(['*', '?'])
                && parse_id_number(&crit_text).is_none()
                && parse_date_text(&crit_text).is_none();
            if exact {
                if let Ok((sh, c1, r1, c2, r2)) = parse_range(&args[0], ev, sheet) {
                    if c1 == c2 {
                        if let Some(rows) = ev.indexed_rows(sh, c1, r1, r2, &crit) {
                            if name == "COUNTIF" {
                                return Ok(Val::Num(rows.len() as f64));
                            }
                            let (sum_sh, sum_col, sum_r1) = if args.len() >= 3 {
                                match parse_range(&args[2], ev, sheet) {
                                    Ok((ssh, sc1, sr1, _, _)) => (ssh, sc1, sr1),
                                    Err(_) => (sh, c1, r1),
                                }
                            } else {
                                (sh, c1, r1)
                            };
                            let total: f64 = rows
                                .iter()
                                .filter_map(|r| {
                                    let sum_row = sum_r1 + (r - r1);
                                    ev.cell(sum_sh, sum_col, sum_row).as_num().ok()
                                })
                                .sum();
                            return Ok(Val::Num(total));
                        }
                    }
                }
            }
            let range = arg_vals(ev, sheet, &args[0])?;
            if name == "COUNTIF" {
                Ok(Val::Num(range.iter().filter(|v| criteria_match(v, &crit)).count() as f64))
            } else {
                let sum_range = if args.len() >= 3 { arg_vals(ev, sheet, &args[2])? } else { range.clone() };
                let total: f64 = range.iter().enumerate()
                    .filter(|(_, v)| criteria_match(v, &crit))
                    .filter_map(|(i, _)| sum_range.get(i).and_then(|v| v.as_num().ok()))
                    .sum();
                Ok(Val::Num(total))
            }
        }
        "IF" => {
            if args.len() < 2 {
                return Err("#VALUE!".into());
            }
            let cond = ev.eval_expr(&args[0], sheet)?.truthy()?;
            if cond {
                ev.eval_expr(&args[1], sheet)
            } else if args.len() >= 3 {
                ev.eval_expr(&args[2], sheet)
            } else {
                Ok(Val::Bool(false))
            }
        }
        "IFERROR" => match ev.eval_expr(&args[0], sheet) {
            Ok(Val::Err(_)) | Err(_) => {
                if args.len() >= 2 { ev.eval_expr(&args[1], sheet) } else { Ok(Val::Empty) }
            }
            other => other,
        },
        "ABS" => Ok(Val::Num(ev.eval_expr(&args[0], sheet)?.as_num()?.abs())),
        "ROUND" => {
            let n = ev.eval_expr(&args[0], sheet)?.as_num()?;
            let d = if args.len() >= 2 { ev.eval_expr(&args[1], sheet)?.as_num()? } else { 0.0 };
            let f = 10f64.powf(d);
            Ok(Val::Num((n * f).round() / f))
        }
        "XLOOKUP" => {
            if args.len() < 3 {
                return Err("#VALUE!".into());
            }
            let key = ev.eval_expr(&args[0], sheet)?;
            if let (Ok((sh, c1, r1, c2, r2)), Ok((rsh, rc1, rr1, rc2, _))) = (
                parse_range(&args[1], ev, sheet),
                parse_range(&args[2], ev, sheet),
            ) {
                if c1 == c2 && rc1 == rc2 {
                    if let Some(rows) = ev.indexed_rows(sh, c1, r1, r2, &key) {
                        if let Some(first) = rows.first() {
                            return Ok(ev.cell(rsh, rc1, rr1 + (first - r1)));
                        }
                        if args.len() >= 4 {
                            return ev.eval_expr(&args[3], sheet);
                        }
                        return Err("#N/A".into());
                    }
                }
            }
            let lookup = arg_vals(ev, sheet, &args[1])?;
            let returns = arg_vals(ev, sheet, &args[2])?;
            for (i, v) in lookup.iter().enumerate() {
                if compare(v, &key) == 0 {
                    return Ok(returns.get(i).cloned().unwrap_or(Val::Empty));
                }
            }
            if args.len() >= 4 { ev.eval_expr(&args[3], sheet) } else { Err("#N/A".into()) }
        }
        "VLOOKUP" => {
            if args.len() < 3 {
                return Err("#VALUE!".into());
            }
            let key = ev.eval_expr(&args[0], sheet)?;
            let (sh, c1, r1, c2, r2) = parse_range(&args[1], ev, sheet)?;
            let col_off = ev.eval_expr(&args[2], sheet)?.as_num()? as u32;
            if col_off == 0 || c1 + col_off - 1 > c2 {
                return Err("#REF!".into());
            }
            if let Some(rows) = ev.indexed_rows(sh, c1, r1, r2, &key) {
                return match rows.first() {
                    Some(r) => Ok(ev.cell(sh, c1 + col_off - 1, *r)),
                    None => Err("#N/A".into()),
                };
            }
            for r in r1..=r2 {
                if compare(&ev.cell(sh, c1, r), &key) == 0 {
                    return Ok(ev.cell(sh, c1 + col_off - 1, r));
                }
            }
            Err("#N/A".into())
        }
        "INDEX" => {
            let (sh, c1, r1, c2, r2) = parse_range(&args[0], ev, sheet)?;
            let row = ev.eval_expr(&args[1], sheet)?.as_num()? as u32;
            let col = if args.len() >= 3 { ev.eval_expr(&args[2], sheet)?.as_num()? as u32 } else { 1 };
            if row == 0 || r1 + row - 1 > r2 || col == 0 || c1 + col - 1 > c2 {
                return Err("#REF!".into());
            }
            Ok(ev.cell(sh, c1 + col - 1, r1 + row - 1))
        }
        "MATCH" => {
            let key = ev.eval_expr(&args[0], sheet)?;
            if let Ok((sh, c1, r1, c2, r2)) = parse_range(&args[1], ev, sheet) {
                if c1 == c2 {
                    if let Some(rows) = ev.indexed_rows(sh, c1, r1, r2, &key) {
                        return match rows.first() {
                            Some(r) => Ok(Val::Num((r - r1 + 1) as f64)),
                            None => Err("#N/A".into()),
                        };
                    }
                }
            }
            let vals = arg_vals(ev, sheet, &args[1])?;
            for (i, v) in vals.iter().enumerate() {
                if compare(v, &key) == 0 {
                    return Ok(Val::Num((i + 1) as f64));
                }
            }
            Err("#N/A".into())
        }
        "SUMIFS" => {
            need_args(name, args, 3)?;
            let matched = ifs_collect(ev, sheet, Some(&args[0]), &args[1..])?;
            let mut total = 0.0;
            for v in &matched {
                if let Some(n) = agg_num(v)? {
                    total += n;
                }
            }
            Ok(Val::Num(total))
        }
        "COUNTIFS" => {
            need_args(name, args, 2)?;
            let matched = ifs_collect(ev, sheet, None, args)?;
            Ok(Val::Num(matched.len() as f64))
        }
        "AVERAGEIF" => {
            need_args(name, args, 2)?;
            // AVERAGEIF(range, kriteria, [range_rata_rata])
            let pairs = vec![args[0].clone(), args[1].clone()];
            let value_arg = if args.len() >= 3 { &args[2] } else { &args[0] };
            let matched = ifs_collect(ev, sheet, Some(value_arg), &pairs)?;
            let mut ns = Vec::new();
            for v in &matched {
                if let Some(n) = agg_num(v)? {
                    ns.push(n);
                }
            }
            if ns.is_empty() {
                return Err("#DIV/0!".into());
            }
            Ok(Val::Num(ns.iter().sum::<f64>() / ns.len() as f64))
        }
        "AVERAGEIFS" => {
            need_args(name, args, 3)?;
            let matched = ifs_collect(ev, sheet, Some(&args[0]), &args[1..])?;
            let mut ns = Vec::new();
            for v in &matched {
                if let Some(n) = agg_num(v)? {
                    ns.push(n);
                }
            }
            if ns.is_empty() {
                return Err("#DIV/0!".into());
            }
            Ok(Val::Num(ns.iter().sum::<f64>() / ns.len() as f64))
        }
        "TEXT" => {
            need_args(name, args, 2)?;
            let value = ev.eval_expr(&args[0], sheet)?;
            if let Val::Err(e) = value {
                return Err(e);
            }
            let fmt = text_arg(&ev.eval_expr(&args[1], sheet)?)?;
            let fmt = fmt.trim();
            if fmt.eq_ignore_ascii_case("general") {
                return Ok(Val::Text(value.display()));
            }
            if is_date_format(fmt) {
                let serial = val_to_serial(&value)?;
                Ok(Val::Text(text_date(serial, fmt)?))
            } else {
                // Nilai teks tanggal dengan format angka -> #VALUE!
                let n = match &value {
                    Val::Text(t) => parse_id_number(t)
                        .ok_or_else(|| "#VALUE!".to_string())?,
                    _ => value.as_num()?,
                };
                Ok(Val::Text(text_number(n, fmt)?))
            }
        }
        "DATE" => {
            need_args(name, args, 3)?;
            let mut y = int_arg(&ev.eval_expr(&args[0], sheet)?)?;
            let m = int_arg(&ev.eval_expr(&args[1], sheet)?)?;
            let d = int_arg(&ev.eval_expr(&args[2], sheet)?)?;
            // Excel: tahun 0..=1899 ditambah 1900.
            if (0..=1899).contains(&y) {
                y += 1900;
            }
            if !(1900..=9999).contains(&y) {
                return Err("#NUM!".into());
            }
            // Bulan/hari overflow digeser seperti Excel:
            // DATE(2026,13,1) = 2027-01-01, DATE(2026,1,0) =
            // 2025-12-31.
            let total_months = y * 12 + (m - 1);
            let ny = total_months.div_euclid(12);
            let nm = (total_months.rem_euclid(12) + 1) as u32;
            if (ny, nm, d) == (1900, 2, 29) {
                return Ok(Val::Num(60.0)); // bug leap Excel
            }
            let civil = days_from_civil(ny, nm, 1) + (d - 1);
            let (fy, fm, fd) = civil_from_days(civil);
            match ymd_to_serial(fy, fm, fd) {
                Some(serial) => Ok(Val::Num(serial)),
                None => Err("#NUM!".into()),
            }
        }
        "YEAR" | "MONTH" | "DAY" => {
            need_args(name, args, 1)?;
            let serial = val_to_serial(&ev.eval_expr(&args[0], sheet)?)?;
            let (y, m, d) = serial_to_ymd(serial)?;
            Ok(Val::Num(match name {
                "YEAR" => y as f64,
                "MONTH" => m as f64,
                _ => d as f64,
            }))
        }
        "LEFT" | "RIGHT" => {
            need_args(name, args, 1)?;
            let text = text_arg(&ev.eval_expr(&args[0], sheet)?)?;
            let n = if args.len() >= 2 {
                int_arg(&ev.eval_expr(&args[1], sheet)?)?
            } else {
                1
            };
            if n < 0 {
                return Err("#VALUE!".into());
            }
            let chars: Vec<char> = text.chars().collect();
            let take = (n as usize).min(chars.len());
            let slice = if name == "LEFT" {
                &chars[..take]
            } else {
                &chars[chars.len() - take..]
            };
            Ok(Val::Text(slice.iter().collect()))
        }
        "MID" => {
            need_args(name, args, 3)?;
            let text = text_arg(&ev.eval_expr(&args[0], sheet)?)?;
            let start = int_arg(&ev.eval_expr(&args[1], sheet)?)?;
            let n = int_arg(&ev.eval_expr(&args[2], sheet)?)?;
            if start < 1 || n < 0 {
                return Err("#VALUE!".into());
            }
            let chars: Vec<char> = text.chars().collect();
            let from = (start as usize - 1).min(chars.len());
            let to = (from + n as usize).min(chars.len());
            Ok(Val::Text(chars[from..to].iter().collect()))
        }
        "LEN" => {
            need_args(name, args, 1)?;
            let text = text_arg(&ev.eval_expr(&args[0], sheet)?)?;
            Ok(Val::Num(text.chars().count() as f64))
        }
        "TRIM" => {
            need_args(name, args, 1)?;
            let text = text_arg(&ev.eval_expr(&args[0], sheet)?)?;
            // Excel TRIM: buang spasi tepi, rapatkan spasi ganda.
            Ok(Val::Text(text.split_whitespace().collect::<Vec<_>>().join(" ")))
        }
        "SUBSTITUTE" => {
            need_args(name, args, 3)?;
            let text = text_arg(&ev.eval_expr(&args[0], sheet)?)?;
            let old = text_arg(&ev.eval_expr(&args[1], sheet)?)?;
            let new = text_arg(&ev.eval_expr(&args[2], sheet)?)?;
            if old.is_empty() {
                return Ok(Val::Text(text));
            }
            if args.len() >= 4 {
                let instance = int_arg(&ev.eval_expr(&args[3], sheet)?)?;
                if instance < 1 {
                    return Err("#VALUE!".into());
                }
                // Ganti hanya kemunculan ke-`instance`.
                let mut seen = 0i64;
                let mut rest = text.as_str();
                let mut out = String::new();
                while let Some(pos) = rest.find(&old) {
                    seen += 1;
                    if seen == instance {
                        out.push_str(&rest[..pos]);
                        out.push_str(&new);
                        out.push_str(&rest[pos + old.len()..]);
                        return Ok(Val::Text(out));
                    }
                    out.push_str(&rest[..pos + old.len()]);
                    rest = &rest[pos + old.len()..];
                }
                Ok(Val::Text(text))
            } else {
                Ok(Val::Text(text.replace(&old, &new)))
            }
        }
        "UPPER" | "LOWER" | "PROPER" => {
            need_args(name, args, 1)?;
            let text = text_arg(&ev.eval_expr(&args[0], sheet)?)?;
            let out = match name {
                "UPPER" => text.to_uppercase(),
                "LOWER" => text.to_lowercase(),
                _ => {
                    // PROPER: huruf pertama tiap kata kapital,
                    // sisanya kecil (kata = setelah non-huruf).
                    let mut out = String::new();
                    let mut prev_alpha = false;
                    for c in text.chars() {
                        if c.is_alphabetic() {
                            if prev_alpha {
                                out.extend(c.to_lowercase());
                            } else {
                                out.extend(c.to_uppercase());
                            }
                            prev_alpha = true;
                        } else {
                            out.push(c);
                            prev_alpha = false;
                        }
                    }
                    out
                }
            };
            Ok(Val::Text(out))
        }
        "CONCAT" | "CONCATENATE" => {
            need_args(name, args, 1)?;
            let mut out = String::new();
            for a in args {
                for v in arg_vals(ev, sheet, a)? {
                    out.push_str(&text_arg(&v)?);
                }
            }
            Ok(Val::Text(out))
        }
        "TEXTJOIN" => {
            need_args(name, args, 3)?;
            let delim = text_arg(&ev.eval_expr(&args[0], sheet)?)?;
            let ignore_empty = ev.eval_expr(&args[1], sheet)?.truthy()?;
            let mut out = String::new();
            let mut first = true;
            for a in &args[2..] {
                for v in arg_vals(ev, sheet, a)? {
                    let is_empty = matches!(v, Val::Empty)
                        || matches!(&v, Val::Text(t) if t.is_empty());
                    if ignore_empty && is_empty {
                        continue;
                    }
                    if let Val::Err(e) = &v {
                        return Err(e.clone());
                    }
                    if !first {
                        out.push_str(&delim);
                    }
                    first = false;
                    match &v {
                        Val::Text(t) => out.push_str(t),
                        Val::Empty => {}
                        other => out.push_str(&other.display()),
                    }
                }
            }
            Ok(Val::Text(out))
        }
        _ => Err(format!("#NAME? ({name} belum didukung evaluator lokal)")),
    }
}

fn parse_range(arg: &str, ev: &Evaluator, sheet: usize) -> Result<(usize, u32, u32, u32, u32), String> {
    let a = arg.trim();
    if let Some((left, right)) = a.split_once(':') {
        let (sh, c1, r1) = parse_ref(left, ev, sheet)?;
        let (_, c2, r2) = parse_ref(right, ev, sheet)?;
        Ok((sh, c1.min(c2), r1.min(r2), c1.max(c2), r1.max(r2)))
    } else {
        let (sh, c, r) = parse_ref(a, ev, sheet)?;
        Ok((sh, c, r, c, r))
    }
}

// ---- Audit, pivot, rekonsiliasi, cleaning, chart data ----

pub struct AuditReport {
    pub lines: Vec<String>,
    pub formula_checked: usize,
    pub formula_mismatch: usize,
    pub errors: usize,
}

pub fn audit_workbook(sheets: &[SheetGrid]) -> AuditReport {
    let mut lines = Vec::new();
    let mut ev = Evaluator::new(sheets);
    let (mut checked, mut mismatch, mut errors) = (0usize, 0usize, 0usize);
    for (si, sh) in sheets.iter().enumerate() {
        // Formula: hitung ulang lokal, bandingkan nilai cached.
        let mut mismatch_cells = Vec::new();
        for (&(c, r), (cached, formula)) in &sh.cells {
            if formula.trim().is_empty() {
                if cached.starts_with('#') {
                    errors += 1;
                }
                continue;
            }
            checked += 1;
            let computed = ev.cell(si, c, r);
            if let Val::Err(e) = &computed {
                errors += 1;
                if mismatch_cells.len() < 8 {
                    mismatch_cells.push(format!("{}{} {formula} -> {e}", idx_to_col(c), r));
                }
            } else if !cached.trim().is_empty() {
                let same = match (parse_id_number(cached), &computed) {
                    (Some(a), Val::Num(b)) => (a - b).abs() <= 0.01,
                    _ => cached.eq_ignore_ascii_case(&computed.display()),
                };
                if !same {
                    mismatch += 1;
                    if mismatch_cells.len() < 8 {
                        mismatch_cells.push(format!(
                            "{}{} cached={cached} hitung={}",
                            idx_to_col(c), r, computed.display()
                        ));
                    }
                }
            }
        }
        if !mismatch_cells.is_empty() {
            lines.push(format!("[{}] Formula bermasalah/basi: {}", sh.name, mismatch_cells.join("; ")));
        }
        // Baris dobel + kosong per kolom + anomali numerik.
        let rows = sh.rows(5000);
        if rows.len() > 1 {
            let headers = &rows[0];
            let mut seen: HashMap<String, usize> = HashMap::new();
            let mut dup = 0usize;
            for (i, row) in rows.iter().enumerate().skip(1) {
                if row.iter().all(|v| v.trim().is_empty()) {
                    continue;
                }
                let key = row.join("\u{1f}").to_lowercase();
                if seen.insert(key, i + 1).is_some() {
                    dup += 1;
                }
            }
            if dup > 0 {
                lines.push(format!("[{}] Baris dobel persis: {dup} baris", sh.name));
            }
            for (ci, h) in headers.iter().enumerate() {
                if h.trim().is_empty() {
                    continue;
                }
                let blank = rows[1..].iter().filter(|r| r.get(ci).map(|v| v.trim().is_empty()).unwrap_or(true)).count();
                if blank > 0 {
                    lines.push(format!("[{}] Kolom '{h}' kosong di {blank}/{} baris", sh.name, rows.len() - 1));
                }
                let vals: Vec<f64> = rows[1..].iter().filter_map(|r| r.get(ci).and_then(|v| parse_id_number(v))).collect();
                if vals.len() >= 8 {
                    let mean = vals.iter().sum::<f64>() / vals.len() as f64;
                    let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len() as f64;
                    let sd = var.sqrt();
                    if sd > 0.0 {
                        let outliers: Vec<String> = vals.iter()
                            .filter(|v| (**v - mean).abs() > 3.0 * sd)
                            .take(5).map(|v| fmt_num(*v)).collect();
                        if !outliers.is_empty() {
                            lines.push(format!("[{}] Kolom '{h}' anomali (>3 sigma, rata-rata {}): {}", sh.name, fmt_num(mean), outliers.join(", ")));
                        }
                    }
                }
            }
        }
    }
    AuditReport { lines, formula_checked: checked, formula_mismatch: mismatch, errors }
}

/// Pivot sederhana: grup kolom teks -> SUM/COUNT kolom numerik.
pub fn pivot(headers: &[String], rows: &[Vec<String>], group_col: usize, value_col: usize) -> Vec<(String, f64, usize)> {
    let _ = headers;
    let mut map: BTreeMap<String, (f64, usize)> = BTreeMap::new();
    for row in rows {
        let key = row.get(group_col).cloned().unwrap_or_default();
        if key.trim().is_empty() {
            continue;
        }
        let e = map.entry(key).or_default();
        e.1 += 1;
        if let Some(n) = row.get(value_col).and_then(|v| parse_id_number(v)) {
            e.0 += n;
        }
    }
    let mut out: Vec<_> = map.into_iter().map(|(k, (sum, count))| (k, sum, count)).collect();
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Rekonsiliasi dua tabel berdasarkan kolom kunci (indeks 0-based):
/// hanya di A, hanya di B, dan beda nilai kolom pembanding.
pub fn reconcile(a: &[Vec<String>], b: &[Vec<String>], key_col: usize, cmp_col: usize) -> Vec<String> {
    let index = |rows: &[Vec<String>]| -> BTreeMap<String, String> {
        rows.iter().skip(1).filter_map(|r| {
            let k = r.get(key_col)?.trim().to_lowercase();
            if k.is_empty() { None } else { Some((k, r.get(cmp_col).cloned().unwrap_or_default())) }
        }).collect()
    };
    let (ia, ib) = (index(a), index(b));
    let mut out = Vec::new();
    for (k, va) in &ia {
        match ib.get(k) {
            None => out.push(format!("Hanya di A: {k} ({va})")),
            Some(vb) => {
                let same = match (parse_id_number(va), parse_id_number(vb)) {
                    (Some(x), Some(y)) => (x - y).abs() <= 0.01,
                    _ => va.eq_ignore_ascii_case(vb),
                };
                if !same {
                    out.push(format!("Beda nilai: {k} A={va} B={vb}"));
                }
            }
        }
    }
    for k in ib.keys() {
        if !ia.contains_key(k) {
            out.push(format!("Hanya di B: {k} ({})", ib[k]));
        }
    }
    out
}

/// Satu usulan cleaning terstruktur untuk UI (preview diff,
/// tidak mengubah file). `cell` alamat A1, `kind` salah satu
/// `"trim"` (spasi tepi/ganda dirapatkan ke `new`) atau
/// `"number_text"` (teks terbaca angka, `new` bentuk angkanya;
/// cek format sebelum menerapkan).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CleaningChange {
    pub sheet: String,
    pub cell: String,
    pub old: String,
    pub new: String,
    pub kind: String,
}

/// Semua usulan cleaning satu sheet, terurut baris lalu kolom
/// (deterministik untuk UI/paginasi; tanpa batas jumlah —
/// `cleaning_proposals` yang membatasi tampilan teksnya).
/// Cell berformula tidak diusulkan.
pub fn cleaning_changes(sheet: &SheetGrid) -> Vec<CleaningChange> {
    let mut keys: Vec<(u32, u32)> = sheet.cells.keys().copied().collect();
    keys.sort_by_key(|&(c, r)| (r, c));
    let mut out = Vec::new();
    for (c, r) in keys {
        let (value, formula) = &sheet.cells[&(c, r)];
        if !formula.trim().is_empty() || value.is_empty() {
            continue;
        }
        // Rapatkan run spasi biasa; whitespace lain dibiarkan.
        let mut trimmed = String::with_capacity(value.len());
        let mut prev_space = false;
        for ch in value.trim().chars() {
            if ch == ' ' {
                if !prev_space {
                    trimmed.push(ch);
                }
                prev_space = true;
            } else {
                trimmed.push(ch);
                prev_space = false;
            }
        }
        let cell = format!("{}{}", idx_to_col(c), r);
        if trimmed != *value {
            out.push(CleaningChange {
                sheet: sheet.name.clone(),
                cell,
                old: value.clone(),
                new: trimmed,
                kind: "trim".into(),
            });
        } else if value.chars().any(|ch| ch == '.' || ch == ',') {
            if let Some(n) = parse_id_number(value) {
                out.push(CleaningChange {
                    sheet: sheet.name.clone(),
                    cell,
                    old: value.clone(),
                    new: fmt_num(n),
                    kind: "number_text".into(),
                });
            }
        }
    }
    out
}

/// Usulan cleaning sebagai diff teks (tidak mengubah file),
/// berbasis `cleaning_changes`, dibatasi 20 baris pertama
/// seperti perilaku lama.
pub fn cleaning_proposals(sheet: &SheetGrid) -> Vec<String> {
    cleaning_changes(sheet)
        .into_iter()
        .take(20)
        .map(|ch| match ch.kind.as_str() {
            "number_text" => format!(
                "{}: '{}' terbaca angka {} (cek format)",
                ch.cell, ch.old, ch.new
            ),
            _ => format!("{}: '{}' -> '{}' (trim/spasi)", ch.cell, ch.old, ch.new),
        })
        .collect()
}

/// Satu seri chart terstruktur untuk UI: nama seri (header
/// kolom numerik), label grup, dan nilai sejajar label.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ChartSeries {
    pub name: String,
    pub labels: Vec<String>,
    pub values: Vec<f64>,
}

/// Seri chart dari tabel (header + baris data): kolom pertama
/// jadi grup/label, tiap kolom numerik lain jadi satu seri
/// berisi SUM per grup. Label = 8 grup teratas menurut total
/// kolom numerik pertama (seri-seri lain sejajar label yang
/// sama, grup tanpa nilai = 0). Kosong bila tidak ada kolom
/// numerik. `chart_data` lama tetap ada untuk ringkasan teks.
pub fn chart_series(headers: &[String], rows: &[Vec<String>]) -> Vec<ChartSeries> {
    if headers.len() < 2 || rows.is_empty() {
        return Vec::new();
    }
    let numeric_cols: Vec<usize> = (1..headers.len())
        .filter(|&vc| {
            rows.iter()
                .any(|r| r.get(vc).and_then(|v| parse_id_number(v)).is_some())
        })
        .collect();
    if numeric_cols.is_empty() {
        return Vec::new();
    }
    // Label teratas dari kolom numerik pertama (pivot terurut
    // menurun, seri dengan `chart_data`).
    let labels: Vec<String> = pivot(headers, rows, 0, numeric_cols[0])
        .into_iter()
        .take(8)
        .map(|(k, _, _)| k)
        .collect();
    if labels.is_empty() {
        return Vec::new();
    }
    numeric_cols
        .iter()
        .map(|&vc| {
            let sums: BTreeMap<String, f64> = pivot(headers, rows, 0, vc)
                .into_iter()
                .map(|(k, sum, _)| (k, sum))
                .collect();
            ChartSeries {
                name: if headers[vc].trim().is_empty() {
                    format!("Kolom {}", idx_to_col(vc as u32 + 1))
                } else {
                    headers[vc].clone()
                },
                values: labels
                    .iter()
                    .map(|label| sums.get(label).copied().unwrap_or(0.0))
                    .collect(),
                labels: labels.clone(),
            }
        })
        .collect()
}

/// Data chart batang sederhana (label, nilai) dari pivot teratas.
pub fn chart_data(headers: &[String], rows: &[Vec<String>]) -> Vec<(String, f64)> {
    if headers.len() < 2 {
        return Vec::new();
    }
    // Kolom numerik pertama setelah kolom grup.
    for vc in 1..headers.len() {
        let numeric = rows.iter().filter(|r| r.get(vc).and_then(|v| parse_id_number(v)).is_some()).count();
        if numeric >= 2 {
            return pivot(headers, rows, 0, vc).into_iter().take(8).map(|(k, sum, _)| (k, sum)).collect();
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(name: &str, cells: &[(&str, &str, &str)]) -> SheetGrid {
        let mut g = SheetGrid { name: name.into(), ..Default::default() };
        for (addr, value, formula) in cells {
            let split = addr.find(|c: char| c.is_ascii_digit()).unwrap();
            let (col, row) = addr.split_at(split);
            let c = col_to_idx(col).unwrap();
            let r: u32 = row.parse().unwrap();
            g.max_col = g.max_col.max(c);
            g.max_row = g.max_row.max(r);
            g.cells.insert((c, r), (value.to_string(), formula.to_string()));
        }
        g
    }

    #[test]
    fn formula_engine_core() {
        let sh = grid("Data", &[
            ("A1", "Nama", ""), ("B1", "Jumlah", ""), ("C1", "Status", ""),
            ("A2", "Budi", ""), ("B2", "100000", ""), ("C2", "Lunas", ""),
            ("A3", "Budi", ""), ("B3", "50000", ""), ("C3", "Belum", ""),
            ("A4", "Sari", ""), ("B4", "75000", ""), ("C4", "Belum", ""),
            ("B5", "", "SUM(B2:B4)"),
            ("B6", "", "AVERAGE(B2:B4)"),
            ("B7", "", "COUNTIF(C2:C4,\"Belum\")"),
            ("B8", "", "SUMIF(A2:A4,\"Budi\",B2:B4)"),
            ("B9", "", "VLOOKUP(\"Sari\",A2:B4,2,FALSE)"),
            ("B10", "", "XLOOKUP(\"X\",A2:A4,B2:B4,0)"),
            ("B11", "", "IF(B5>200000,\"Besar\",\"Kecil\")"),
            ("B12", "", "INDEX(B2:B4,MATCH(\"Sari\",A2:A4,0))"),
        ]);
        let sheets = vec![sh];
        let mut ev = Evaluator::new(&sheets);
        assert_eq!(ev.cell(0, 2, 5), Val::Num(225000.0));
        assert_eq!(ev.cell(0, 2, 6), Val::Num(75000.0));
        assert_eq!(ev.cell(0, 2, 7), Val::Num(2.0));
        assert_eq!(ev.cell(0, 2, 8), Val::Num(150000.0));
        assert_eq!(ev.cell(0, 2, 9), Val::Num(75000.0));
        assert_eq!(ev.cell(0, 2, 10), Val::Num(0.0));
        assert_eq!(ev.cell(0, 2, 11), Val::Text("Besar".into()));
        assert_eq!(ev.cell(0, 2, 12), Val::Num(75000.0));
    }

    #[test]
    fn audit_detects_stale_formula_dup_blank() {
        let sh = grid("Data", &[
            ("A1", "Nama", ""), ("B1", "Jumlah", ""),
            ("A2", "Budi", ""), ("B2", "100", ""),
            ("A3", "Budi", ""), ("B3", "100", ""),
            ("A4", "", ""), ("B4", "50", ""),
            ("B5", "999", "SUM(B2:B4)"),
        ]);
        let report = audit_workbook(&[sh]);
        assert_eq!(report.formula_checked, 1);
        assert_eq!(report.formula_mismatch, 1);
        assert!(report.lines.iter().any(|l| l.contains("dobel")));
        assert!(report.lines.iter().any(|l| l.contains("kosong")));
    }

    #[test]
    fn reconcile_and_pivot() {
        let a = vec![
            vec!["Nama".into(), "Total".into()],
            vec!["Budi".into(), "100".into()],
            vec!["Sari".into(), "75".into()],
        ];
        let b = vec![
            vec!["Nama".into(), "Total".into()],
            vec!["Budi".into(), "120".into()],
            vec!["Dewi".into(), "10".into()],
        ];
        let diff = reconcile(&a, &b, 0, 1);
        assert_eq!(diff.len(), 3);
        let p = pivot(&a[0], &a[1..], 0, 1);
        assert_eq!(p[0].0, "Budi");
    }

    #[test]
    fn large_fixture_audit() {
        let mut g = SheetGrid { name: "Besar".into(), max_col: 3, max_row: 5001, ..Default::default() };
        g.cells.insert((1, 1), ("Nama".into(), "".into()));
        g.cells.insert((2, 1), ("Jumlah".into(), "".into()));
        g.cells.insert((3, 1), ("Status".into(), "".into()));
        for r in 2..=5001u32 {
            g.cells.insert((1, r), (format!("Pelanggan{}", r % 50), "".into()));
            g.cells.insert((2, r), ("1000".into(), "".into()));
            g.cells.insert((3, r), (if r % 2 == 0 { "Lunas".into() } else { "Belum".into() }, "".into()));
        }
        g.cells.insert((2, 5002), ("5000000".into(), "SUM(B2:B5001)".into()));
        g.max_row = 5002;
        let report = audit_workbook(&[g]);
        assert_eq!(report.formula_checked, 1);
        assert_eq!(report.formula_mismatch, 0);
    }

    #[test]
    fn column_index_reused_for_repeated_lookups_large_sheet() {
        // 50k-row fixture: 100 exact lookups over the same
        // column must build the index once, not rescan.
        let mut g = SheetGrid { name: "Besar".into(), max_col: 3, max_row: 50_001, ..Default::default() };
        for r in 2..=50_001u32 {
            g.cells.insert((1, r), (format!("Pelanggan{}", r % 500), "".into()));
            g.cells.insert((2, r), ("1000".into(), "".into()));
            g.cells.insert((3, r), (if r % 2 == 0 { "Lunas".into() } else { "Belum".into() }, "".into()));
        }
        let sheets = vec![g];
        let mut ev = Evaluator::new(&sheets);
        for _ in 0..100 {
            assert_eq!(
                ev.eval_expr("VLOOKUP(\"Pelanggan42\",A2:B50001,2,FALSE)", 0).unwrap(),
                Val::Num(1000.0)
            );
            assert_eq!(
                ev.eval_expr("SUMIF(C2:C50001,\"Belum\",B2:B50001)", 0).unwrap(),
                Val::Num(25_000_000.0)
            );
        }
        assert_eq!(ev.index_builds, 2);
        assert!(ev.index_hits >= 198);
    }

    fn eval_on(sh: SheetGrid, expr: &str) -> Result<Val, String> {
        let sheets = vec![sh];
        Evaluator::new(&sheets).eval_expr(expr, 0)
    }

    fn sales_grid() -> SheetGrid {
        grid("Data", &[
            ("A1", "Nama", ""), ("B1", "Jumlah", ""), ("C1", "Status", ""), ("D1", "Wilayah", ""),
            ("A2", "Budi", ""), ("B2", "100000", ""), ("C2", "Lunas", ""), ("D2", "Jakarta", ""),
            ("A3", "Budi", ""), ("B3", "50000", ""), ("C3", "Belum", ""), ("D3", "Jakarta", ""),
            ("A4", "Sari", ""), ("B4", "75000", ""), ("C4", "Belum", ""), ("D4", "Bogor", ""),
            ("A5", "Sari Dewi", ""), ("B5", "25000", ""), ("C5", "Lunas", ""), ("D5", "Bogor", ""),
        ])
    }

    #[test]
    fn ifs_family_with_operators_and_wildcards() {
        let sh = sales_grid();
        // SUMIFS: dua kriteria persis + operator.
        assert_eq!(
            eval_on(sh.clone(), "SUMIFS(B2:B5,A2:A5,\"Budi\",C2:C5,\"Belum\")").unwrap(),
            Val::Num(50000.0)
        );
        assert_eq!(
            eval_on(sh.clone(), "SUMIFS(B2:B5,B2:B5,\">=75000\",D2:D5,\"Jakarta\")").unwrap(),
            Val::Num(100000.0)
        );
        // COUNTIFS: wildcard * dan ?.
        assert_eq!(
            eval_on(sh.clone(), "COUNTIFS(A2:A5,\"Sari*\",C2:C5,\"Lunas\")").unwrap(),
            Val::Num(1.0)
        );
        assert_eq!(
            eval_on(sh.clone(), "COUNTIFS(A2:A5,\"B?di\")").unwrap(),
            Val::Num(2.0)
        );
        assert_eq!(
            eval_on(sh.clone(), "COUNTIFS(C2:C5,\"<>Lunas\")").unwrap(),
            Val::Num(2.0)
        );
        // AVERAGEIF dengan dan tanpa range rata-rata terpisah.
        assert_eq!(
            eval_on(sh.clone(), "AVERAGEIF(C2:C5,\"Belum\",B2:B5)").unwrap(),
            Val::Num(62500.0)
        );
        assert_eq!(
            eval_on(sh.clone(), "AVERAGEIF(B2:B5,\">50000\")").unwrap(),
            Val::Num(87500.0)
        );
        // AVERAGEIFS.
        assert_eq!(
            eval_on(sh.clone(), "AVERAGEIFS(B2:B5,D2:D5,\"Bogor\",C2:C5,\"Belum\")").unwrap(),
            Val::Num(75000.0)
        );
        // Tidak ada yang cocok: SUMIFS/COUNTIFS 0, AVERAGE* #DIV/0!.
        assert_eq!(
            eval_on(sh.clone(), "SUMIFS(B2:B5,A2:A5,\"X\")").unwrap(),
            Val::Num(0.0)
        );
        assert_eq!(
            eval_on(sh.clone(), "AVERAGEIF(A2:A5,\"X\",B2:B5)"),
            Err("#DIV/0!".into())
        );
        assert_eq!(
            eval_on(sh.clone(), "AVERAGEIFS(B2:B5,A2:A5,\"X\")"),
            Err("#DIV/0!".into())
        );
        // Range beda ukuran -> #VALUE!; argumen kurang -> #VALUE!.
        assert_eq!(
            eval_on(sh.clone(), "SUMIFS(B2:B5,A2:A4,\"Budi\")"),
            Err("#VALUE!".into())
        );
        assert_eq!(eval_on(sh.clone(), "COUNTIFS(A2:A5)"), Err("#VALUE!".into()));
        // Kriteria tanggal atas cell serial.
        let dates = grid("T", &[
            ("A1", "46023", ""), ("B1", "10", ""),
            ("A2", "46100", ""), ("B2", "20", ""),
        ]);
        assert_eq!(
            eval_on(dates, "SUMIFS(B1:B2,A1:A2,\">=2026-02-01\")").unwrap(),
            Val::Num(20.0)
        );
    }

    #[test]
    fn text_formats_number_percent_date() {
        let sh = sales_grid();
        let t = |expr: &str| eval_on(sh.clone(), expr);
        assert_eq!(t("TEXT(1234.567,\"0\")").unwrap(), Val::Text("1235".into()));
        assert_eq!(t("TEXT(1234.5,\"0.00\")").unwrap(), Val::Text("1234.50".into()));
        assert_eq!(t("TEXT(1234567,\"#,##0\")").unwrap(), Val::Text("1,234,567".into()));
        assert_eq!(
            t("TEXT(-1234.5,\"#,##0.00\")").unwrap(),
            Val::Text("-1,234.50".into())
        );
        assert_eq!(t("TEXT(0.856,\"0%\")").unwrap(), Val::Text("86%".into()));
        assert_eq!(t("TEXT(0.856,\"0.00%\")").unwrap(), Val::Text("85.60%".into()));
        // Tanggal: serial 46023 = 2026-01-01.
        assert_eq!(
            t("TEXT(46023,\"yyyy-mm-dd\")").unwrap(),
            Val::Text("2026-01-01".into())
        );
        assert_eq!(
            t("TEXT(DATE(2026,8,17),\"dd/mm/yyyy\")").unwrap(),
            Val::Text("17/08/2026".into())
        );
        // Bulan Indonesia bawaan, Inggris via locale.
        assert_eq!(
            t("TEXT(DATE(2026,8,17),\"dd mmm yyyy\")").unwrap(),
            Val::Text("17 Agu 2026".into())
        );
        assert_eq!(
            t("TEXT(DATE(2026,8,17),\"[$-en-US]dd mmm yyyy\")").unwrap(),
            Val::Text("17 Aug 2026".into())
        );
        assert_eq!(
            t("TEXT(DATE(2026,12,25),\"dddd, dd mmmm yyyy\")").unwrap(),
            Val::Text("Jumat, 25 Desember 2026".into())
        );
        // Nilai teks tanggal juga diterima untuk format tanggal.
        assert_eq!(
            t("TEXT(\"17/08/2026\",\"yyyy-mm-dd\")").unwrap(),
            Val::Text("2026-08-17".into())
        );
        // Format tidak dikenal -> #VALUE! jelas, bukan tebakan.
        assert!(t("TEXT(1,\"Rp#,##0\")").unwrap_err().starts_with("#VALUE!"));
        assert!(t("TEXT(1,\"0.0.0\")").unwrap_err().starts_with("#VALUE!"));
        assert_eq!(t("TEXT(\"abc\",\"0.00\")"), Err("#VALUE!".into()));
    }

    #[test]
    fn date_serial_1900_system_and_leap_bug() {
        let sh = sales_grid();
        let t = |expr: &str| eval_on(sh.clone(), expr);
        assert_eq!(t("DATE(1900,1,1)").unwrap(), Val::Num(1.0));
        assert_eq!(t("DATE(1900,2,28)").unwrap(), Val::Num(59.0));
        // Bug leap Excel: 1900-02-29 fiktif = serial 60.
        assert_eq!(t("DATE(1900,2,29)").unwrap(), Val::Num(60.0));
        assert_eq!(t("DATE(1900,3,1)").unwrap(), Val::Num(61.0));
        assert_eq!(t("DATE(2026,1,1)").unwrap(), Val::Num(46023.0));
        // Tahun dua digit: 0..=1899 ditambah 1900.
        assert_eq!(t("YEAR(DATE(26,1,1))").unwrap(), Val::Num(1926.0));
        // Overflow bulan/hari digeser seperti Excel.
        assert_eq!(t("DATE(2026,13,1)").unwrap(), t("DATE(2027,1,1)").unwrap());
        assert_eq!(t("DATE(2026,1,0)").unwrap(), t("DATE(2025,12,31)").unwrap());
        let mar1 = t("DATE(2024,3,1)").unwrap().as_num().unwrap();
        assert_eq!(t("DATE(2024,2,29)").unwrap(), Val::Num(mar1 - 1.0));
        // Di luar rentang -> #NUM!.
        assert_eq!(t("DATE(10000,1,1)"), Err("#NUM!".into()));
        assert_eq!(t("DATE(1900,1,-1)"), Err("#NUM!".into()));
    }

    #[test]
    fn year_month_day_serial_and_text() {
        let sh = sales_grid();
        let t = |expr: &str| eval_on(sh.clone(), expr);
        assert_eq!(t("YEAR(46023)").unwrap(), Val::Num(2026.0));
        assert_eq!(t("MONTH(46023.75)").unwrap(), Val::Num(1.0));
        assert_eq!(t("DAY(DATE(2026,8,17))").unwrap(), Val::Num(17.0));
        // Serial 60 fiktif dan serial 0 seperti Excel.
        assert_eq!(t("YEAR(60)").unwrap(), Val::Num(1900.0));
        assert_eq!(t("DAY(60)").unwrap(), Val::Num(29.0));
        assert_eq!(t("YEAR(0)").unwrap(), Val::Num(1899.0));
        assert_eq!(t("DAY(0)").unwrap(), Val::Num(0.0));
        // Teks tanggal Indonesia/Inggris.
        assert_eq!(t("YEAR(\"2026-08-17\")").unwrap(), Val::Num(2026.0));
        assert_eq!(t("MONTH(\"17/08/2026\")").unwrap(), Val::Num(8.0));
        assert_eq!(t("DAY(\"17 Agustus 2026\")").unwrap(), Val::Num(17.0));
        assert_eq!(t("MONTH(\"Aug 17, 2026\")").unwrap(), Val::Num(8.0));
        assert_eq!(t("MONTH(\"17 Agu 2026\")").unwrap(), Val::Num(8.0));
        assert_eq!(t("MONTH(\"17 OKT 2026\")").unwrap(), Val::Num(10.0));
        assert_eq!(t("DAY(\"2026-08-17 10:30\")").unwrap(), Val::Num(17.0));
        // Tidak valid -> error jelas.
        assert_eq!(t("YEAR(\"2026-02-29\")"), Err("#VALUE!".into()));
        assert_eq!(t("YEAR(-5)"), Err("#NUM!".into()));
        assert_eq!(t("YEAR(\"bukan tanggal\")"), Err("#VALUE!".into()));
    }

    #[test]
    fn string_functions() {
        let sh = sales_grid();
        let t = |expr: &str| eval_on(sh.clone(), expr);
        assert_eq!(t("LEFT(\"Budi Santoso\",4)").unwrap(), Val::Text("Budi".into()));
        assert_eq!(t("LEFT(\"Budi\")").unwrap(), Val::Text("B".into()));
        assert_eq!(t("RIGHT(\"Budi Santoso\",7)").unwrap(), Val::Text("Santoso".into()));
        assert_eq!(t("MID(\"Budi Santoso\",6,3)").unwrap(), Val::Text("San".into()));
        assert_eq!(t("MID(\"Budi\",10,3)").unwrap(), Val::Text("".into()));
        assert_eq!(t("LEFT(\"Budi\",-1)"), Err("#VALUE!".into()));
        assert_eq!(t("MID(\"Budi\",0,2)"), Err("#VALUE!".into()));
        assert_eq!(t("LEN(\"Budi\")").unwrap(), Val::Num(4.0));
        assert_eq!(t("LEN(\"\")").unwrap(), Val::Num(0.0));
        assert_eq!(
            t("TRIM(\"  Budi   Santoso  \")").unwrap(),
            Val::Text("Budi Santoso".into())
        );
        assert_eq!(
            t("SUBSTITUTE(\"a-b-a\",\"a\",\"x\")").unwrap(),
            Val::Text("x-b-x".into())
        );
        assert_eq!(
            t("SUBSTITUTE(\"a-b-a\",\"a\",\"x\",2)").unwrap(),
            Val::Text("a-b-x".into())
        );
        assert_eq!(
            t("SUBSTITUTE(\"abc\",\"\",\"x\")").unwrap(),
            Val::Text("abc".into())
        );
        assert_eq!(t("SUBSTITUTE(\"abc\",\"a\",\"x\",0)"), Err("#VALUE!".into()));
        assert_eq!(t("UPPER(\"Budi\")").unwrap(), Val::Text("BUDI".into()));
        assert_eq!(t("LOWER(\"BUDI\")").unwrap(), Val::Text("budi".into()));
        assert_eq!(
            t("PROPER(\"budi SANTOSO, pt. maju\")").unwrap(),
            Val::Text("Budi Santoso, Pt. Maju".into())
        );
        // Gabungan khas: LEFT + UPPER atas cell.
        assert_eq!(t("UPPER(LEFT(A2,2))").unwrap(), Val::Text("BU".into()));
    }

    #[test]
    fn concat_textjoin_and_xlfn_prefix() {
        let sh = grid("Data", &[
            ("A1", "Budi", ""), ("A2", "", ""), ("A3", "Sari", ""),
            ("B1", "Jakarta", ""), ("B2", "Bogor", ""),
        ]);
        let t = |expr: &str| eval_on(sh.clone(), expr);
        assert_eq!(t("CONCAT(A1,\"-\",B1)").unwrap(), Val::Text("Budi-Jakarta".into()));
        assert_eq!(t("CONCAT(A1:A3)").unwrap(), Val::Text("BudiSari".into()));
        assert_eq!(
            t("TEXTJOIN(\", \",TRUE,A1:A3)").unwrap(),
            Val::Text("Budi, Sari".into())
        );
        assert_eq!(
            t("TEXTJOIN(\",\",FALSE,A1:A3)").unwrap(),
            Val::Text("Budi,,Sari".into())
        );
        assert_eq!(
            t("TEXTJOIN(\"-\",TRUE,A1,B1:B2)").unwrap(),
            Val::Text("Budi-Jakarta-Bogor".into())
        );
        assert_eq!(t("TEXTJOIN(\",\",TRUE)"), Err("#VALUE!".into()));
        // Di .xlsx fungsi ini tersimpan sebagai _xlfn.* dan
        // sebagian _xlfn._xlws.*; evaluator wajib menormalisasi.
        assert_eq!(
            t("_xlfn.TEXTJOIN(\", \",TRUE,A1:A3)").unwrap(),
            Val::Text("Budi, Sari".into())
        );
        assert_eq!(t("_xlfn.CONCAT(A1,B1)").unwrap(), Val::Text("BudiJakarta".into()));
        assert_eq!(
            t("_xlfn._xlws.TEXTJOIN(\",\",TRUE,A1:A3)").unwrap(),
            Val::Text("Budi,Sari".into())
        );
        assert_eq!(
            t("_xlfn.SUMIFS(B1:B2,A1:A2,\"Budi\")").unwrap(),
            Val::Num(0.0) // ternormalisasi; nilai teks diabaikan
        );
        // Fungsi tak dikenal tetap #NAME? jelas (prefix dibuang).
        assert!(t("_xlfn.FOO(1)").unwrap_err().starts_with("#NAME?"));
        assert!(t("FOO(1)").unwrap_err().starts_with("#NAME?"));
    }

    #[test]
    fn cleaning_changes_structured_and_proposals() {
        let sh = grid("Data", &[
            ("A1", "  Budi   Santoso ", ""),
            ("B1", "1.500,50", ""),
            ("A2", "Sari", ""),
            ("B2", "999", "SUM(B1:B1)"), // berformula: dilewati
        ]);
        let changes = cleaning_changes(&sh);
        assert_eq!(changes.len(), 2);
        assert_eq!(
            changes[0],
            CleaningChange {
                sheet: "Data".into(),
                cell: "A1".into(),
                old: "  Budi   Santoso ".into(),
                new: "Budi Santoso".into(),
                kind: "trim".into(),
            }
        );
        assert_eq!(changes[1].cell, "B1");
        assert_eq!(changes[1].kind, "number_text");
        assert_eq!(changes[1].new, "1500.5");
        // Serializable untuk UI.
        let json = serde_json::to_string(&changes).unwrap();
        assert!(json.contains("\"kind\":\"trim\""));
        let back: Vec<CleaningChange> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, changes);
        // Proposal teks lama berbasis struktur yang sama.
        let proposals = cleaning_proposals(&sh);
        assert_eq!(proposals.len(), 2);
        assert!(proposals[0].contains("A1") && proposals[0].contains("trim/spasi"));
        assert!(proposals[1].contains("terbaca angka 1500.5"));
    }

    #[test]
    fn chart_series_aligned_multi_column() {
        let headers = vec!["Wilayah".into(), "Omzet".into(), "Order".into()];
        let rows = vec![
            vec!["Jakarta".into(), "100".into(), "2".into()],
            vec!["Bogor".into(), "50".into(), "1".into()],
            vec!["Jakarta".into(), "25".into(), "3".into()],
        ];
        let series = chart_series(&headers, &rows);
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].name, "Omzet");
        assert_eq!(series[0].labels, vec!["Jakarta".to_string(), "Bogor".to_string()]);
        assert_eq!(series[0].values, vec![125.0, 50.0]);
        assert_eq!(series[1].name, "Order");
        assert_eq!(series[1].labels, series[0].labels);
        assert_eq!(series[1].values, vec![5.0, 1.0]);
        let json = serde_json::to_string(&series).unwrap();
        assert!(json.contains("\"name\":\"Omzet\""));
        // API lama tidak berubah.
        assert_eq!(chart_data(&headers, &rows)[0], ("Jakarta".into(), 125.0));
        // Tanpa kolom numerik -> kosong.
        assert!(chart_series(&headers, &[vec!["X".into(), "a".into(), "b".into()]]).is_empty());
    }

    #[test]
    fn bench_light_sumifs_textjoin() {
        // Benchmark ringan (bukan gate waktu): 20 ribu baris,
        // SUMIFS + TEXTJOIN berulang harus selesai dan benar.
        let mut g = SheetGrid { name: "Besar".into(), max_col: 3, max_row: 20_001, ..Default::default() };
        for r in 2..=20_001u32 {
            g.cells.insert((1, r), (format!("Pelanggan{}", r % 100), "".into()));
            g.cells.insert((2, r), ("1000".into(), "".into()));
            g.cells.insert((3, r), (if r % 2 == 0 { "Lunas".into() } else { "Belum".into() }, "".into()));
        }
        let sheets = vec![g];
        let mut ev = Evaluator::new(&sheets);
        let start = std::time::Instant::now();
        for _ in 0..10 {
            assert_eq!(
                ev.eval_expr("SUMIFS(B2:B20001,C2:C20001,\"Belum\",B2:B20001,\">=1000\")", 0).unwrap(),
                Val::Num(10_000_000.0)
            );
            let joined = ev.eval_expr("TEXTJOIN(\",\",TRUE,A2:A20001)", 0).unwrap();
            assert!(matches!(&joined, Val::Text(s) if s.starts_with("Pelanggan2,") && s.len() > 200_000));
        }
        // Longgar sekali supaya tidak flaky di CI lambat; angka
        // sebenarnya dicetak untuk dilihat manual.
        eprintln!("bench_light_sumifs_textjoin: {:?}", start.elapsed());
        assert!(start.elapsed() < std::time::Duration::from_secs(30));
    }

    #[test]
    fn indonesian_numbers() {
        assert_eq!(parse_id_number("Rp1.500.000"), Some(1500000.0));
        assert_eq!(parse_id_number("1.500,50"), Some(1500.5));
        assert_eq!(parse_id_number("1500.50"), Some(1500.5));
    }
}
