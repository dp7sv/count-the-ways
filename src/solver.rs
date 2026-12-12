use crate::pieces::{self, Piece};
use crate::poem::Stanza;
use std::io::Write;
use std::sync::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

pub type Mask = u128;
type Path = Vec<(u8, Mask)>;

pub struct Problem {
    pub rows: usize,
    pub cols: usize,
    names: Vec<char>,
    minor: u32,
    done: Mask,
    first: Vec<u64>,
    last: Vec<u64>,
    entries: Vec<u64>,
    index: Vec<u32>,
}

const KEYS: usize = 256;
const SHAPE_BITS: u64 = (1 << 56) - 1;

struct Task {
    board: Mask,
    used: u32,
    path: Path,
}

pub struct CountOptions {
    pub threads: usize,
    pub memory_mb: usize,
    // Boards with fewer unplaced pieces than this are not cached.
    pub memo_left: u32,
    pub checkpoint: Option<String>,
    pub progress: Option<Arc<Progress>>,
}

// Live state of a count, readable from another thread; setting cancel stops it.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub tilings: AtomicU64,
    pub cancel: AtomicBool,
}

pub enum Found {
    Tiling(String),
    NoTiling,
    GaveUp,
}

// A count split into independent subtrees, for callers that schedule the work themselves.
pub struct Subtrees {
    problem: Problem,
    tasks: Vec<Task>,
    memo: Memo,
}

impl Subtrees {
    pub fn new(problem: Problem, memory_mb: usize) -> Result<Subtrees, String> {
        problem.check_countable()?;
        let tasks = problem.tasks(5000);
        Ok(Subtrees { problem, tasks, memo: Memo::new(memory_mb) })
    }

    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    // Counts the tilings in subtree i.
    pub fn count(&self, i: usize) -> u64 {
        self.problem.count_from(self.tasks[i].board, self.tasks[i].used, &self.memo, 5)
    }
}

pub struct Estimate {
    pub solutions: f64,
    pub std_err: f64,
    pub nodes: f64,
}

// Lossy cache, shared between threads, from a partial board to the number of tilings that complete it.
// A slot holds the low 64 cells mixed with its second word, which packs the other cells, the used pieces and the count;
// a slot torn by a concurrent write then fails the key comparison.
struct Memo {
    slots: Vec<[AtomicU64; 2]>,
    shift: u32,
}

// Megabytes of dead-end cache for a first-tiling search; a larger table costs more in page faults than it saves.
const FIRST_MEMO_MB: usize = 8;
const MEMO_MIX: u64 = 0x9E3779B97F4A7C15;
const MEMO_KEY_BITS: u32 = 33;

impl Memo {
    // Allocates the largest power-of-two table that fits in the given number of megabytes.
    fn new(megabytes: usize) -> Memo {
        let bits = (megabytes.max(1) << 16).ilog2();
        let mut zeroed = std::mem::ManuallyDrop::new(vec![[0u64; 2]; 1 << bits]);
        // SAFETY: [AtomicU64; 2] has the same layout as [u64; 2]; going through a zeroed Vec keeps the pages untouched until used.
        let slots = unsafe { Vec::from_raw_parts(zeroed.as_mut_ptr() as *mut [AtomicU64; 2], zeroed.len(), zeroed.capacity()) };
        Memo { slots, shift: 64 - bits }
    }

    // Splits a board and used-piece set into the low 64 cells and the 33-bit remainder of the key.
    #[inline(always)]
    fn split(board: Mask, used: u32) -> (u64, u64) {
        (board as u64, ((board >> 64) as u64 & 0xFFFF) | (used as u64) << 16)
    }

    #[inline(always)]
    fn slot(&self, lo: u64, key: u64) -> &[AtomicU64; 2] {
        let h = (lo ^ key.wrapping_mul(MEMO_MIX)).wrapping_mul(MEMO_MIX) ^ lo.rotate_left(29);
        &self.slots[(h.wrapping_mul(MEMO_MIX) >> self.shift) as usize]
    }

    // Returns the cached count for a board, if present.
    #[inline(always)]
    fn get(&self, board: Mask, used: u32) -> Option<u64> {
        let (lo, key) = Memo::split(board, used);
        let slot = self.slot(lo, key);
        let b = slot[1].load(Ordering::Relaxed);
        let a = slot[0].load(Ordering::Relaxed) ^ b.wrapping_mul(MEMO_MIX);
        (a == lo && b & ((1 << MEMO_KEY_BITS) - 1) == key).then_some(b >> MEMO_KEY_BITS)
    }

    // Starts loading the slot for a board so a later get() finds it in cache.
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn prefetch(&self, board: Mask, used: u32) {
        use std::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
        let (lo, key) = Memo::split(board, used);
        unsafe { _mm_prefetch(self.slot(lo, key) as *const _ as *const i8, _MM_HINT_T0) };
    }

    #[cfg(not(target_arch = "x86_64"))]
    #[inline(always)]
    fn prefetch(&self, _board: Mask, _used: u32) {}

    // Caches the count for a board, overwriting whatever shares its slot. Counts too large to pack are skipped.
    #[inline(always)]
    fn put(&self, board: Mask, used: u32, count: u64) {
        if count >> (64 - MEMO_KEY_BITS) != 0 {
            return;
        }
        let (lo, key) = Memo::split(board, used);
        let slot = self.slot(lo, key);
        let b = key | count << MEMO_KEY_BITS;
        slot[0].store(lo ^ b.wrapping_mul(MEMO_MIX), Ordering::Relaxed);
        slot[1].store(b, Ordering::Relaxed);
    }
}

// Calls f with the piece and board mask of each placement selected by the bitmask.
#[inline(always)]
fn each(cell: usize, list: &[u64], mut selected: u64, mut f: impl FnMut(usize, Mask)) {
    while selected != 0 {
        let e = list[selected.trailing_zeros() as usize];
        selected &= selected - 1;
        f((e >> 56) as usize, ((e & SHAPE_BITS) as Mask) << cell);
    }
}

// Small xorshift generator, enough for shuffling and random probes.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

impl Problem {
    // Builds the placement tables for a blank board, with the X pentomino confined to one quadrant
    // so each tiling is counted once rather than once per rotation/reflection of the board.
    pub fn blank(rows: usize, cols: usize) -> Result<Problem, String> {
        if rows % 2 != 0 || cols % 2 != 0 || rows == cols {
            return Err("blank boards need two different even side lengths".into());
        }
        Problem::build(rows, cols, &[], true, None)
    }

    // Builds the placement tables for a stanza, keeping only placements that split no word.
    // A seed shuffles the search order so a different first solution is found.
    pub fn for_stanza(stanza: &Stanza, seed: Option<u64>) -> Result<Problem, String> {
        let words: Vec<Vec<(usize, usize)>> =
            stanza.words.iter().map(|w| (0..w.len).map(|i| (w.row, w.col + i)).collect()).collect();
        Problem::build(stanza.rows, stanza.cols, &words, false, seed)
    }

    // Builds, for every cell and neighbourhood key, the list of placements that have that cell as their lowest and fit the key.
    fn build(rows: usize, cols: usize, words: &[Vec<(usize, usize)>], confine_x: bool, seed: Option<u64>) -> Result<Problem, String> {
        let mut pieces: Vec<Piece> = pieces::set_for_area(rows * cols)?;
        let mut rng = seed.map(Rng::new);
        if let Some(rng) = rng.as_mut() {
            rng.shuffle(&mut pieces);
        }
        let area = rows * cols;
        let mut p = Problem {
            rows,
            cols,
            names: pieces.iter().map(|p| p.name).collect(),
            minor: rows.min(cols) as u32,
            done: !0,
            first: Vec::new(),
            last: Vec::new(),
            entries: Vec::new(),
            index: Vec::new(),
        };
        let (mut first_minor, mut last_minor): (Mask, Mask) = (0, 0);
        for r in 0..rows {
            for c in 0..cols {
                let minor_pos = if rows <= cols { r } else { c };
                if minor_pos == 0 {
                    first_minor |= 1 << p.cell(r, c);
                }
                if minor_pos + 1 == p.minor as usize {
                    last_minor |= 1 << p.cell(r, c);
                }
            }
        }
        p.first = (0..area).map(|i| (first_minor >> i) as u64).collect();
        p.last = (0..area).map(|i| (last_minor >> i) as u64).collect();

        let mut word_of: Vec<Mask> = (0..area).map(|i| 1 << i).collect();
        for w in words {
            let m = w.iter().fold(0, |m, &(r, c)| m | 1 << p.cell(r, c));
            for &(r, c) in w {
                word_of[p.cell(r, c)] = m;
            }
        }

        let mut by_cell: Vec<Vec<u64>> = vec![Vec::new(); area];
        for (pi, piece) in pieces.iter().enumerate() {
            for shape in pieces::orientations(&piece.cells) {
                let h = shape.iter().map(|s| s.0).max().unwrap() + 1;
                let w = shape.iter().map(|s| s.1).max().unwrap() + 1;
                for r0 in 0..(rows + 1).saturating_sub(h) {
                    for c0 in 0..(cols + 1).saturating_sub(w) {
                        if confine_x && piece.name == 'X' && (r0 + 1 >= rows / 2 || c0 + 1 >= cols / 2) {
                            continue;
                        }
                        let cells: Vec<usize> = shape.iter().map(|&(r, c)| p.cell(r0 + r, c0 + c)).collect();
                        let mask = cells.iter().fold(0, |m, &i| m | 1 << i);
                        if cells.iter().any(|&i| word_of[i] & !mask != 0) {
                            continue;
                        }
                        let anchor = mask.trailing_zeros();
                        let shape = (mask >> anchor) as u64;
                        assert!(shape <= SHAPE_BITS);
                        by_cell[anchor as usize].push(shape | (pi as u64) << 56);
                    }
                }
            }
        }
        for mut list in by_cell {
            if let Some(rng) = rng.as_mut() {
                rng.shuffle(&mut list);
            }
            for key in 0..KEYS {
                let filled = p.key_cells(key);
                p.index.push(p.entries.len() as u32);
                p.entries.extend(list.iter().filter(|&&e| e & filled == 0));
            }
        }
        p.index.push(p.entries.len() as u32);
        Ok(p)
    }

    // Maps a board position to its bit index. Bits run along the shorter side so the search frontier stays narrow.
    fn cell(&self, r: usize, c: usize) -> usize {
        if self.rows <= self.cols { c * self.rows + r } else { r * self.cols + c }
    }

    // Summarises the cells around the first empty cell as a table key. `window` holds the board from that cell onward.
    #[inline(always)]
    fn key(&self, window: u64) -> usize {
        ((window >> 1) & 7 | ((window >> (self.minor - 2)) & 15) << 3 | ((window >> (2 * self.minor)) & 1) << 7) as usize
    }

    // The window cells that a key says are filled; inverse of key().
    fn key_cells(&self, key: usize) -> u64 {
        let k = key as u64;
        (k & 7) << 1 | ((k >> 3) & 15) << (self.minor - 2) | (k >> 7) << (2 * self.minor)
    }

    // Returns a bitmask of the viable placements in a list of at most 64. A placement is viable if it overlaps nothing,
    // its piece is unused, and it leaves no empty cell without an empty neighbour.
    #[inline(never)]
    fn viable(&self, list: &[u64], window: u64, cell: usize, used: u32) -> u64 {
        let (not_first, not_last, m) = (!self.first[cell], !self.last[cell], self.minor);
        let beyond = !0 << (64 - m);
        let mut viable = 0;
        for (j, &e) in list.iter().enumerate() {
            let (shape, p) = (e & SHAPE_BITS, e >> 56);
            let empty = !(window | shape);
            let near = ((empty & not_last) << 1) | ((empty & not_first) >> 1) | (empty << m) | (empty >> m) | beyond;
            let ok = (shape & window == 0) & (used >> p & 1 == 0) & (empty & !near == 0);
            viable |= (ok as u64) << j;
        }
        viable
    }

    // Finds the viable placements at the first empty cell and passes them to f as (cell, placement list, bitmask of viable entries).
    #[inline(always)]
    fn for_lists(&self, board: Mask, used: u32, mut f: impl FnMut(usize, &[u64], u64)) {
        let cell = (!board).trailing_zeros() as usize;
        let window = (board >> cell) as u64;
        let i = cell * KEYS + self.key(window);
        let list = &self.entries[self.index[i] as usize..self.index[i + 1] as usize];
        for chunk in list.chunks(64) {
            f(cell, chunk, self.viable(chunk, window, cell, used));
        }
    }

    // Calls f with the piece and mask of every viable way to cover the first empty cell of the board.
    #[inline(always)]
    fn for_children(&self, board: Mask, used: u32, mut f: impl FnMut(usize, Mask)) {
        self.for_lists(board, used, |cell, list, viable| each(cell, list, viable, &mut f));
    }

    // The empty board: cells are the low bits, everything past the board counts as filled.
    fn start(&self) -> Mask {
        !0 << (self.rows * self.cols)
    }

    // Counts the tilings that extend a partial board, caching the counts of boards with at least memo_left pieces unplaced.
    fn count_from(&self, board: Mask, used: u32, memo: &Memo, memo_left: u32) -> u64 {
        if board == self.done {
            return 1;
        }
        let left = self.names.len() as u32 - used.count_ones();
        let cached = used != 0 && left >= memo_left;
        if cached {
            if let Some(n) = memo.get(board, used) {
                return n;
            }
        }
        let mut total = 0;
        self.for_lists(board, used, |cell, list, viable| {
            if left > memo_left {
                each(cell, list, viable, |p, m| memo.prefetch(board | m, used | 1 << p));
            }
            each(cell, list, viable, |p, m| total += self.count_from(board | m, used | 1 << p, memo, memo_left));
        });
        if cached {
            memo.put(board, used, total);
        }
        total
    }

    // Visits every tiling that extends a partial board, stopping early once f returns false.
    fn walk(&self, board: Mask, used: u32, path: &mut Path, f: &mut impl FnMut(&Path) -> bool) -> bool {
        if board == self.done {
            return f(path);
        }
        let mut children = Vec::new();
        self.for_children(board, used, |p, m| children.push((p, m)));
        for (p, m) in children {
            path.push((p as u8, m));
            let go_on = self.walk(board | m, used | 1 << p, path, f);
            path.pop();
            if !go_on {
                return false;
            }
        }
        true
    }

    // Searches for one tiling that extends a partial board, remembering boards found to be dead ends.
    // Returns None when the budget of boards to visit runs out first.
    fn find(&self, board: Mask, used: u32, path: &mut Path, dead: &Memo, budget: &mut u64) -> Option<bool> {
        if board == self.done {
            return Some(true);
        }
        let cached = used != 0 && self.names.len() as u32 - used.count_ones() >= 4;
        if cached && dead.get(board, used).is_some() {
            return Some(false);
        }
        *budget = budget.checked_sub(1)?;
        let mut children = Vec::new();
        self.for_children(board, used, |p, m| children.push((p, m)));
        for (p, m) in children {
            path.push((p as u8, m));
            if self.find(board | m, used | 1 << p, path, dead, budget)? {
                return Some(true);
            }
            path.pop();
        }
        if cached {
            dead.put(board, used, 0);
        }
        Some(false)
    }

    // Looks for one tiling, giving up after visiting `limit` boards if a limit is given.
    pub fn first(&self, limit: Option<u64>) -> Found {
        let mut path = Vec::new();
        match self.find(self.start(), 0, &mut path, &Memo::new(FIRST_MEMO_MB), &mut limit.unwrap_or(u64::MAX)) {
            Some(true) => Found::Tiling(self.grid(&path)),
            Some(false) => Found::NoTiling,
            None => Found::GaveUp,
        }
    }

    // Formats a tiling as rows of piece letters separated by spaces.
    fn grid(&self, path: &Path) -> String {
        let letter = |r, c| {
            let bit: Mask = 1 << self.cell(r, c);
            path.iter().find(|(_, m)| m & bit != 0).map_or('?', |&(p, _)| self.names[p as usize])
        };
        let rows: Vec<String> = (0..self.rows).map(|r| (0..self.cols).map(|c| letter(r, c)).collect()).collect();
        rows.join(" ")
    }

    // Expands the search tree breadth-first until there are enough partial boards to share between threads.
    fn tasks(&self, want: usize) -> Vec<Task> {
        let mut tasks = vec![Task { board: self.start(), used: 0, path: Vec::new() }];
        for _ in 0..6 {
            if tasks.len() >= want || tasks.is_empty() {
                break;
            }
            let mut next = Vec::new();
            for t in &tasks {
                self.for_children(t.board, t.used, |p, m| {
                    let mut path = t.path.clone();
                    path.push((p as u8, m));
                    next.push(Task { board: t.board | m, used: t.used | 1 << p, path });
                });
            }
            tasks = next;
        }
        tasks
    }

    // Runs work(task) for every unfinished subtree on the given number of threads and returns the results by task index.
    // With a checkpoint file, results are appended to it as they complete and subtrees already listed there are skipped.
    fn run<T: Send + Sync>(&self, threads: usize, checkpoint: Option<&str>, progress: Option<&Progress>, done: Vec<Option<T>>, tasks: &[Task], work: impl Fn(&Task) -> (u64, T) + Sync) -> Vec<Option<T>> {
        let log = checkpoint.map(|path| Mutex::new(std::fs::OpenOptions::new().append(true).open(path).expect("checkpoint file")));
        let skipped = done.iter().flatten().count();
        if let Some(p) = progress {
            p.total.store(tasks.len(), Ordering::Relaxed);
            p.done.store(skipped, Ordering::Relaxed);
        }
        let results = Mutex::new(done);
        let (next, finished, tilings) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicU64::new(0));
        let start = Instant::now();
        let next_report = AtomicU64::new(10);
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(task) = tasks.get(i) else { break };
                        if progress.is_some_and(|p| p.cancel.load(Ordering::Relaxed)) {
                            break;
                        }
                        if results.lock().unwrap()[i].is_some() {
                            continue;
                        }
                        let (n, result) = work(task);
                        if let Some(log) = &log {
                            log.lock().unwrap().write_all(format!("{i} {n}\n").as_bytes()).expect("checkpoint write");
                        }
                        results.lock().unwrap()[i] = Some(result);
                        tilings.fetch_add(n, Ordering::Relaxed);
                        let ran = finished.fetch_add(1, Ordering::Relaxed) + 1;
                        let secs = start.elapsed().as_secs();
                        let due = next_report.load(Ordering::Relaxed);
                        if let Some(p) = progress {
                            p.done.fetch_add(1, Ordering::Relaxed);
                            p.tilings.fetch_add(n, Ordering::Relaxed);
                        } else if secs >= due && next_report.compare_exchange(due, secs + if secs < 120 { 10 } else { 60 }, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                            let eta = secs as f64 * (tasks.len() - skipped - ran) as f64 / ran as f64;
                            eprintln!("  {}/{} subtrees, {} tilings this run, {secs}s elapsed, ~{:.0}s left", skipped + ran, tasks.len(), tilings.load(Ordering::Relaxed), eta);
                        }
                    }
                });
            }
        });
        results.into_inner().unwrap()
    }

    // Reads the per-subtree counts from a checkpoint file, creating it with a header if it does not exist.
    // A final line cut short by an interrupted run is removed.
    fn load_checkpoint(&self, path: &str, tasks: usize) -> Result<Vec<Option<u64>>, String> {
        let header = format!("{}x{} {} subtrees {} placements", self.rows, self.cols, tasks, self.entries.len());
        let mut done = vec![None; tasks];
        match std::fs::read_to_string(path) {
            Ok(mut text) => {
                if !text.ends_with('\n') {
                    text.truncate(text.rfind('\n').map_or(0, |i| i + 1));
                    std::fs::write(path, &text).map_err(|e| format!("{path}: {e}"))?;
                }
                let mut lines = text.lines();
                if lines.next() != Some(header.as_str()) {
                    return Err(format!("{path} is a checkpoint for a different problem"));
                }
                for line in lines {
                    if let Some((i, n)) = line.split_once(' ') {
                        if let (Ok(i), Ok(n)) = (i.parse::<usize>(), n.parse()) {
                            done[i] = Some(n);
                        }
                    }
                }
            }
            Err(_) => std::fs::write(path, header + "\n").map_err(|e| format!("{path}: {e}"))?,
        }
        Ok(done)
    }

    // Fails if the board is too big for the cache's packed keys.
    fn check_countable(&self) -> Result<(), String> {
        if self.rows * self.cols > 80 || self.names.len() > 17 {
            return Err("counting supports boards of at most 80 cells and 17 pieces".into());
        }
        Ok(())
    }

    // Counts all tilings.
    pub fn count(&self, o: &CountOptions) -> Result<u64, String> {
        self.check_countable()?;
        let tasks = self.tasks(5000);
        let done = match &o.checkpoint {
            Some(path) => self.load_checkpoint(path, tasks.len())?,
            None => vec![None; tasks.len()],
        };
        let memo = Memo::new(o.memory_mb);
        let counts = self.run(o.threads, o.checkpoint.as_deref(), o.progress.as_deref(), done, &tasks, |t| {
            let n = self.count_from(t.board, t.used, &memo, o.memo_left);
            (n, n)
        });
        if counts.iter().any(Option::is_none) {
            return Err("cancelled".into());
        }
        Ok(counts.into_iter().flatten().sum())
    }

    // Returns every tiling as a letter grid, sorted.
    pub fn collect(&self, threads: usize) -> Vec<String> {
        let tasks = self.tasks(5000);
        let none = tasks.iter().map(|_| None).collect();
        let found = self.run(threads, None, None, none, &tasks, |t| {
            let mut grids = Vec::new();
            self.walk(t.board, t.used, &mut t.path.clone(), &mut |p| {
                grids.push(self.grid(p));
                true
            });
            (grids.len() as u64, grids)
        });
        let mut grids: Vec<String> = found.into_iter().flatten().flatten().collect();
        grids.sort();
        grids
    }

    // Estimates the number of tilings and search-tree nodes from random root-to-leaf probes (Knuth's method).
    pub fn estimate(&self, probes: u64, threads: usize, seed: u64) -> Estimate {
        let per_thread = probes.div_ceil(threads as u64);
        let sums = Mutex::new((0.0f64, 0.0f64, 0.0f64));
        std::thread::scope(|s| {
            for t in 0..threads {
                let sums = &sums;
                s.spawn(move || {
                    let mut rng = Rng::new(seed.wrapping_add(t as u64 * 7919 + 1));
                    let (mut sol, mut sq, mut nodes) = (0.0, 0.0, 0.0);
                    let mut children = Vec::new();
                    for _ in 0..per_thread {
                        let (mut board, mut used, mut weight) = (self.start(), 0u32, 1.0f64);
                        loop {
                            nodes += weight;
                            if board == self.done {
                                sol += weight;
                                sq += weight * weight;
                                break;
                            }
                            children.clear();
                            self.for_children(board, used, |p, m| children.push((p, m)));
                            if children.is_empty() {
                                break;
                            }
                            let (p, m) = children[rng.below(children.len())];
                            weight *= children.len() as f64;
                            board |= m;
                            used |= 1 << p;
                        }
                    }
                    let mut s = sums.lock().unwrap();
                    *s = (s.0 + sol, s.1 + sq, s.2 + nodes);
                });
            }
        });
        let (sol, sq, nodes) = sums.into_inner().unwrap();
        let n = (per_thread * threads as u64) as f64;
        let mean = sol / n;
        Estimate { solutions: mean, std_err: ((sq / n - mean * mean) / n).sqrt(), nodes: nodes / n }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poem;

    #[test]
    fn blank_6x10_has_2339_tilings() {
        let p = Problem::blank(6, 10).unwrap();
        let plain = CountOptions { threads: 4, memory_mb: 1, memo_left: 99, checkpoint: None, progress: None };
        let cached = CountOptions { threads: 4, memory_mb: 64, memo_left: 3, checkpoint: None, progress: None };
        assert_eq!(p.count(&plain), Ok(2339));
        assert_eq!(p.count(&cached), Ok(2339));
    }

    #[test]
    fn collected_tilings_keep_words_whole() {
        let text = "a b|b c d e f g h i\n".repeat(6);
        let p = Problem::for_stanza(&poem::parse(&text).unwrap()[0], None).unwrap();
        let grids = p.collect(4);
        let o = CountOptions { threads: 4, memory_mb: 64, memo_left: 4, checkpoint: None, progress: None };
        assert_eq!(p.count(&o), Ok(grids.len() as u64));
        assert!(!grids.is_empty());
        for g in grids {
            assert!(g.split(' ').all(|row| row.as_bytes()[1] == row.as_bytes()[2]));
        }
    }
}
