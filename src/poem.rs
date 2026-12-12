pub struct Word {
    pub row: usize,
    pub col: usize,
    pub len: usize,
    pub text: String,
}

pub struct Stanza {
    pub rows: usize,
    pub cols: usize,
    pub words: Vec<Word>,
}

// Parses a poem file into stanzas. Blank lines separate stanzas, '#' starts a comment line,
// '|' splits a word into cells and '_' joins words that share one cell.
pub fn parse(text: &str) -> Result<Vec<Stanza>, String> {
    let mut stanzas = Vec::new();
    let mut lines: Vec<Vec<Word>> = Vec::new();
    for (n, raw) in text.lines().chain(std::iter::once("")).enumerate() {
        let line = raw.trim();
        if line.starts_with('#') {
            continue;
        }
        if line.is_empty() {
            if !lines.is_empty() {
                stanzas.push(stanza(std::mem::take(&mut lines), n)?);
            }
            continue;
        }
        let mut col = 0;
        let mut words = Vec::new();
        for token in line.split_whitespace() {
            let len = token.split('|').count();
            words.push(Word { row: lines.len(), col, len, text: token.replace('|', "").replace('_', " ") });
            col += len;
        }
        lines.push(words);
    }
    Ok(stanzas)
}

// Stacks stanzas into one board, checking that they are equally wide.
pub fn join(stanzas: &[Stanza]) -> Result<Stanza, String> {
    let cols = stanzas.first().map_or(0, |s| s.cols);
    if stanzas.iter().any(|s| s.cols != cols) {
        return Err("every stanza needs the same number of cells per line to make one board".into());
    }
    let mut whole = Stanza { rows: 0, cols, words: Vec::new() };
    for s in stanzas {
        whole.words.extend(s.words.iter().map(|w| Word { row: whole.rows + w.row, col: w.col, len: w.len, text: w.text.clone() }));
        whole.rows += s.rows;
    }
    Ok(whole)
}

// Builds a stanza from its lines, checking that every line has the same number of cells.
fn stanza(lines: Vec<Vec<Word>>, end_line: usize) -> Result<Stanza, String> {
    let width = |l: &Vec<Word>| l.iter().map(|w| w.len).sum::<usize>();
    let cols = width(&lines[0]);
    for (i, l) in lines.iter().enumerate() {
        if width(l) != cols {
            let at = end_line - lines.len() + i + 1;
            return Err(format!("line {at} has {} cells, expected {cols}", width(l)));
        }
    }
    Ok(Stanza { rows: lines.len(), cols, words: lines.into_iter().flatten().collect() })
}
