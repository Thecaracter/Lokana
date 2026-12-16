//! Excel power tools lokal (v0.1.2): evaluator formula dasar, audit,
//! rekonsiliasi, pivot, cleaning preview, chart data. Semua proses
//! lokal di Rust supaya irit token: model hanya menerima ringkasan.
//! Formula yang didukung: aritmetika + - * / ^ %, perbandingan,
//! referensi cell/range (termasuk Sheet!A1), SUM, AVERAGE, COUNT,
//! COUNTA, COUNTIF, SUMIF, MIN, MAX, IF, IFERROR, ABS, ROUND,
//! VLOOKUP, XLOOKUP, INDEX, MATCH. Fungsi lain -> error jelas,
//! tidak menebak. Nilai cached dari file tetap dibandingkan untuk
//! mendeteksi formula basi/rusak.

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

fn criteria_match(v: &Val, crit: &Val) -> bool {
    let c = crit.display();
    for op in [">=", "<=", "<>", ">", "<", "="] {
        if let Some(rest) = c.strip_prefix(op) {
            let target = parse_id_number(rest.trim())
                .map(Val::Num)
                .unwrap_or_else(|| Val::Text(rest.trim().to_string()));
            let cmp = compare(v, &target);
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
    // Wildcard sederhana *teks*
    let (cv, vv) = (c.to_lowercase(), v.display().to_lowercase());
    if cv.contains('*') {
        let core = cv.trim_matches('*');
        return vv.contains(core);
    }
    compare(v, crit) == 0
}

fn call_function(ev: &mut Evaluator, sheet: usize, name: &str, args: &[String]) -> Result<Val, String> {
    let name = name.trim_start_matches("_XLFN.");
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
            let exact = !crit_text.starts_with(['>', '<', '=']) && !crit_text.contains('*');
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

/// Usulan cleaning sebagai diff (tidak mengubah file): trim,
/// spasi ganda, angka teks -> angka, baris dobel.
pub fn cleaning_proposals(sheet: &SheetGrid) -> Vec<String> {
    let mut out = Vec::new();
    for (&(c, r), (value, formula)) in &sheet.cells {
        if !formula.trim().is_empty() || value.is_empty() {
            continue;
        }
        let trimmed = value.trim().replace("  ", " ");
        if trimmed != *value && out.len() < 20 {
            out.push(format!("{}{}: '{value}' -> '{trimmed}' (trim/spasi)", idx_to_col(c), r));
        } else if parse_id_number(value).is_some()
            && value.chars().any(|ch| ch == '.' || ch == ',')
            && out.len() < 20
        {
            out.push(format!("{}{}: '{value}' terbaca angka {} (cek format)", idx_to_col(c), r, fmt_num(parse_id_number(value).unwrap())));
        }
    }
    out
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

    #[test]
    fn indonesian_numbers() {
        assert_eq!(parse_id_number("Rp1.500.000"), Some(1500000.0));
        assert_eq!(parse_id_number("1.500,50"), Some(1500.5));
        assert_eq!(parse_id_number("1500.50"), Some(1500.5));
    }
}
