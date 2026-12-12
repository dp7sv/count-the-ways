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

// Returns the pieces for a whole board with how many copies of each: one or two sets of pentominoes (60 cells each)
// plus up to two sets of tetrominoes (20 cells each).
pub fn sets_for_area(area: usize) -> Result<Vec<(Piece, u8)>, String> {
    let (pent, tet) = (area / 60, area % 60 / 20);
    if area % 20 != 0 || pent == 0 || pent > 2 {
        return Err(format!("no piece sets for a whole board of {area} cells (need 60, 80, 100, 120, 140 or 160)"));
    }
    let pents = PENTOMINOES.iter().map(|&(n, s)| (parse(n, s), pent as u8));
    Ok(pents.chain(TETROMINOES.iter().filter(|_| tet > 0).map(|&(n, s)| (parse(n, s), tet as u8))).collect())
}

const CIRCLED_CAPITAL_A: u32 = 0x24B6;
const CIRCLED_SMALL_A: u32 = 0x24D0;

// Letter for a copy of a piece in a tiling grid: the plain name for the first copy, the circled letter for the second.
pub fn copy_name(name: char, copy: usize) -> char {
    match (copy, name.is_ascii_uppercase()) {
        (0, _) => name,
        (_, true) => char::from_u32(CIRCLED_CAPITAL_A + (name as u32 - 'A' as u32)).unwrap(),
        (_, false) => char::from_u32(CIRCLED_SMALL_A + (name as u32 - 'a' as u32)).unwrap(),
    }
}

// The piece name behind a grid letter.
pub fn base_name(letter: char) -> char {
    match letter as u32 {
        n @ 0x24B6..0x24D0 => (b'A' + (n - CIRCLED_CAPITAL_A) as u8) as char,
        n @ 0x24D0..0x24EA => (b'a' + (n - CIRCLED_SMALL_A) as u8) as char,
        _ => letter,
    }
}

// Formats a tiling grid as text, one row per line. Grids with second copies get two characters per cell,
// the second copy marked with an apostrophe.
pub fn grid_text(grid: &str) -> String {
    let wide = grid.chars().any(|c| base_name(c) != c);
    let cell = |c: char| match (wide, base_name(c) != c) {
        (false, _) => c.to_string(),
        (true, false) => format!("{c} "),
        (true, true) => format!("{}'", base_name(c)),
    };
    grid.split(' ').map(|row| row.chars().map(cell).collect::<String>().trim_end().to_string() + "\n").collect()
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
