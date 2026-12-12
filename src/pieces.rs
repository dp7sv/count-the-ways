pub struct Piece {
    pub name: char,
    pub cells: Vec<(usize, usize)>,
}

const PENTOMINOES: [(char, &str); 12] = [
    ('F', ".##/##./.#."),
    ('I', "#####"),
    ('L', "#./#./#./##"),
    ('N', ".#/.#/##/#."),
    ('P', "##/##/#."),
    ('T', "###/.#./.#."),
    ('U', "#.#/###"),
    ('V', "#../#../###"),
    ('W', "#../##./.##"),
    ('X', ".#./###/.#."),
    ('Y', ".#/##/.#/.#"),
    ('Z', "##./.#./.##"),
];

const TETROMINOES: [(char, &str); 5] = [
    ('i', "####"),
    ('o', "##/##"),
    ('t', "###/.#."),
    ('s', ".##/##."),
    ('l', "#./#./##"),
];

pub const ALL_NAMES: &str = "FILNPTUVWXYZiotsl";

// Parses a '/'-separated picture of a piece into its cells.
fn parse(name: char, shape: &str) -> Piece {
    let cells = shape
        .split('/')
        .enumerate()
        .flat_map(|(r, row)| row.chars().enumerate().filter(|&(_, ch)| ch == '#').map(move |(c, _)| (r, c)))
        .collect();
    Piece { name, cells }
}

// Returns the piece set whose total area matches the board: the 12 pentominoes (60) or pentominoes plus the 5 tetrominoes (80).
pub fn set_for_area(area: usize) -> Result<Vec<Piece>, String> {
    let pent = PENTOMINOES.iter().map(|&(n, s)| parse(n, s));
    match area {
        60 => Ok(pent.collect()),
        80 => Ok(pent.chain(TETROMINOES.iter().map(|&(n, s)| parse(n, s))).collect()),
        _ => Err(format!("no piece set for a board of {area} cells (need 60 or 80)")),
    }
}

// Returns every distinct rotation and reflection of a piece, each shifted to touch row 0 and column 0.
pub fn orientations(cells: &[(usize, usize)]) -> Vec<Vec<(usize, usize)>> {
    let mut out: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut cur: Vec<(i32, i32)> = cells.iter().map(|&(r, c)| (r as i32, c as i32)).collect();
    for flip in 0..2 {
        for _ in 0..4 {
            cur = cur.iter().map(|&(r, c)| (c, -r)).collect();
            let (r0, c0) = (cur.iter().map(|p| p.0).min().unwrap(), cur.iter().map(|p| p.1).min().unwrap());
            let mut norm: Vec<(usize, usize)> = cur.iter().map(|&(r, c)| ((r - r0) as usize, (c - c0) as usize)).collect();
            norm.sort();
            if !out.contains(&norm) {
                out.push(norm);
            }
        }
        if flip == 0 {
            cur = cur.iter().map(|&(r, c)| (r, -c)).collect();
        }
    }
    out
}
