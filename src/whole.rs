use crate::pieces;
use crate::poem::Stanza;
use crate::solver::{Found, Rng};

// A whole poem as one board, tiled with as many copies of the piece sets as its area needs.
// Finds tilings only; it does not count them.
pub struct Whole {
    pub rows: usize,
    pub cols: usize,
    names: Vec<char>,
    copies: Vec<u8>,
    // Every placement that splits no word: its piece and its cells, padded with NO_CELL.
    placements: Vec<(u8, [u8; 5])>,
    // For each cell, the placements that cover it.
    covering: Vec<Vec<u32>>,
    // Length in words of a set of placements.
    span: usize,
    // For each placement, the set of placements that share a cell with it; for each piece, the set of its placements.
    conflicts: Vec<u64>,
    of_piece: Vec<u64>,
}

const NO_CELL: u8 = u8::MAX;
const FILLED: u16 = u16::MAX;
// Boards visited before the first restart; each restart reshuffles the search order and allows a tenth more.
const FIRST_RUN: u64 = 500;

impl Whole {
    // Lists the placements for a poem, keeping only those that split no word.
    pub fn new(poem: &Stanza) -> Result<Whole, String> {
        let (rows, cols) = (poem.rows, poem.cols);
        let area = rows * cols;
        let set = pieces::sets_for_area(area)?;
        let mut w = Whole {
            rows,
            cols,
            names: set.iter().map(|(p, _)| p.name).collect(),
            copies: set.iter().map(|&(_, n)| n).collect(),
            placements: Vec::new(),
            covering: vec![Vec::new(); area],
            span: 0,
            conflicts: Vec::new(),
            of_piece: Vec::new(),
        };
        let mut word_of = vec![usize::MAX; area];
        for (i, word) in poem.words.iter().enumerate() {
            for k in 0..word.len {
                word_of[word.row * cols + word.col + k] = i;
            }
        }
        for (pi, (piece, _)) in set.iter().enumerate() {
            for shape in pieces::orientations(&piece.cells) {
                let h = shape.iter().map(|s| s.0).max().unwrap() + 1;
                let width = shape.iter().map(|s| s.1).max().unwrap() + 1;
                for r0 in 0..(rows + 1).saturating_sub(h) {
                    for c0 in 0..(cols + 1).saturating_sub(width) {
                        let cells: Vec<usize> = shape.iter().map(|&(r, c)| (r0 + r) * cols + c0 + c).collect();
                        let whole_words = cells.iter().all(|&i| {
                            word_of[i] == usize::MAX || cells.iter().filter(|&&j| word_of[j] == word_of[i]).count() == poem.words[word_of[i]].len
                        });
                        if whole_words {
                            for &i in &cells {
                                w.covering[i].push(w.placements.len() as u32);
                            }
                            w.placements.push((pi as u8, std::array::from_fn(|k| cells.get(k).map_or(NO_CELL, |&i| i as u8))));
                        }
                    }
                }
            }
        }
        w.span = w.placements.len().div_ceil(64);
        w.conflicts = vec![0; w.placements.len() * w.span];
        w.of_piece = vec![0; w.names.len() * w.span];
        for p in 0..w.placements.len() {
            w.of_piece[w.placements[p].0 as usize * w.span + p / 64] |= 1 << (p % 64);
            for cell in w.cells(p).collect::<Vec<_>>() {
                for &q in &w.covering[cell] {
                    w.conflicts[p * w.span + q as usize / 64] |= 1 << (q % 64);
                }
            }
        }
        Ok(w)
    }

    // The cells a placement covers.
    fn cells(&self, placement: usize) -> impl Iterator<Item = usize> {
        self.placements[placement].1.into_iter().filter(|&c| c != NO_CELL).map(|c| c as usize)
    }

    // Searches for one tiling that completes a partial board, always branching on the empty cell with the fewest
    // placements left. `alive` is the set of placements that still fit and `counts` how many of them cover each cell.
    // Returns None when the budget of boards to visit runs out first.
    fn find(&self, alive: &[u64], counts: &[u16], used: u64, path: &mut Vec<u32>, budget: &mut u64) -> Option<bool> {
        let Some(at) = (0..counts.len()).filter(|&c| counts[c] != FILLED).min_by_key(|&c| counts[c]) else { return Some(true) };
        if counts[at] == 0 {
            return Some(false);
        }
        *budget = budget.checked_sub(1)?;
        for &p in self.covering[at].iter().filter(|&&p| alive[p as usize / 64] >> (p % 64) & 1 != 0) {
            let piece = self.placements[p as usize].0 as usize;
            let used = used + (1 << (2 * piece));
            let last_copy = (used >> (2 * piece)) & 3 == self.copies[piece] as u64;
            let (mut alive, mut counts) = (alive.to_vec(), counts.to_vec());
            for i in 0..self.span {
                let same_piece = if last_copy { self.of_piece[piece * self.span + i] } else { 0 };
                let mut killed = alive[i] & (self.conflicts[p as usize * self.span + i] | same_piece);
                alive[i] &= !killed;
                while killed != 0 {
                    let q = i * 64 + killed.trailing_zeros() as usize;
                    killed &= killed - 1;
                    for cell in self.cells(q) {
                        counts[cell] -= 1;
                    }
                }
            }
            for cell in self.cells(p as usize) {
                counts[cell] = FILLED;
            }
            path.push(p);
            if self.find(&alive, &counts, used, path, budget)? {
                return Some(true);
            }
            path.pop();
        }
        Some(false)
    }

    // Looks for one tiling, giving up after visiting `limit` boards if a limit is given. The seed picks the search order,
    // so different seeds find different tilings. A search that drags on restarts in a new order.
    pub fn first(&mut self, seed: u64, limit: Option<u64>) -> Found {
        let mut rng = Rng::new(seed);
        let alive: Vec<u64> = (0..self.span).map(|i| if (i + 1) * 64 <= self.placements.len() { !0 } else { (1 << (self.placements.len() % 64)) - 1 }).collect();
        let counts: Vec<u16> = self.covering.iter().map(|c| c.len() as u16).collect();
        let (mut left, mut run) = (limit.unwrap_or(u64::MAX), FIRST_RUN);
        loop {
            for list in &mut self.covering {
                rng.shuffle(list);
            }
            let (mut path, mut budget) = (Vec::new(), run.min(left));
            match self.find(&alive, &counts, 0, &mut path, &mut budget) {
                Some(true) => return Found::Tiling(self.grid(&path)),
                Some(false) => return Found::NoTiling,
                None => {}
            }
            left -= run.min(left);
            if left == 0 {
                return Found::GaveUp;
            }
            run += run / 10;
        }
    }

    // Formats a tiling as rows of piece letters separated by spaces; later copies of a piece get marked letters.
    fn grid(&self, path: &[u32]) -> String {
        let mut letters = vec!['?'; self.rows * self.cols];
        let mut placed = vec![0; self.names.len()];
        for &p in path {
            let piece = self.placements[p as usize].0 as usize;
            for cell in self.cells(p as usize) {
                letters[cell] = pieces::copy_name(self.names[piece], placed[piece]);
            }
            placed[piece] += 1;
        }
        let rows: Vec<String> = letters.chunks(self.cols).map(|r| r.iter().collect()).collect();
        rows.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poem;

    #[test]
    fn whole_browning_tiling_uses_every_piece_and_keeps_words_whole() {
        let stanzas = poem::parse(include_str!("../poems/browning.txt")).unwrap();
        let sonnet = poem::join(&stanzas).unwrap();
        let Found::Tiling(grid) = Whole::new(&sonnet).unwrap().first(3, None) else { panic!("no tiling") };
        let rows: Vec<Vec<char>> = grid.split(' ').map(|r| r.chars().collect()).collect();
        assert_eq!((rows.len(), rows[0].len()), (14, 10));
        let mut sizes = std::collections::HashMap::new();
        for &c in rows.iter().flatten() {
            *sizes.entry(c).or_insert(0) += 1;
        }
        assert_eq!(sizes.len(), 29);
        assert!(sizes.iter().all(|(&c, &n)| n == if pieces::base_name(c).is_uppercase() { 5 } else { 4 }));
        for w in &sonnet.words {
            assert!((0..w.len).all(|k| rows[w.row][w.col + k] == rows[w.row][w.col]));
        }
    }
}
