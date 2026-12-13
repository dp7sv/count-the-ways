use crate::pieces::{ALL_NAMES, base_name};
use crate::poem::Stanza;
use std::fmt::Write;

// How the words are set: the font family, a multiplier on the usual size, and whether the words on each piece are
// fitted to it as one phrase instead of being set word by word at one size.
pub struct Text<'a> {
    pub font: &'a str,
    pub scale: f64,
    pub fit: bool,
}

// A poem laid out for drawing: its stanzas stacked into one grid, each cell tagged with its stanza and piece letter.
struct Layout<'a> {
    cells: Vec<Vec<(usize, char)>>,
    cols: usize,
    words: Vec<(usize, usize, usize, &'a str)>,
}

// Stacks tiled stanzas, given as (stanza, letter grid) pairs, into one layout.
fn layout<'a>(parts: &[(&'a Stanza, &str)]) -> Layout<'a> {
    let mut l = Layout { cells: Vec::new(), cols: parts.iter().map(|(s, _)| s.cols).max().unwrap_or(0), words: Vec::new() };
    for (i, (stanza, grid)) in parts.iter().enumerate() {
        let top = l.cells.len();
        l.words.extend(stanza.words.iter().map(|w| (top + w.row, w.col, w.len, w.text.as_str())));
        l.cells.extend(grid.split(' ').map(|row| row.chars().map(|c| (i, c)).collect::<Vec<_>>()));
    }
    l
}

// Returns the cell at a position, or None outside the layout.
fn at(l: &Layout, r: isize, c: isize) -> Option<(usize, char)> {
    if r < 0 || c < 0 {
        return None;
    }
    l.cells.get(r as usize)?.get(c as usize).copied()
}

// Returns the outlines between pieces as SVG path data, with collinear edges merged into single strokes.
fn outline(l: &Layout, w: f64, h: f64) -> String {
    let mut d = String::new();
    let rows = l.cells.len() as isize;
    for r in 0..=rows {
        let mut start = None;
        for c in 0..=l.cols as isize {
            let edge = c < l.cols as isize && at(l, r - 1, c) != at(l, r, c);
            match (edge, start) {
                (true, None) => start = Some(c),
                (false, Some(s)) => {
                    write!(d, "M{:.3} {:.3}H{:.3}", s as f64 * w, r as f64 * h, c as f64 * w).unwrap();
                    start = None;
                }
                _ => {}
            }
        }
    }
    for c in 0..=l.cols as isize {
        let mut start = None;
        for r in 0..=rows {
            let edge = r < rows && at(l, r, c - 1) != at(l, r, c);
            match (edge, start) {
                (true, None) => start = Some(r),
                (false, Some(s)) => {
                    write!(d, "M{:.3} {:.3}V{:.3}", c as f64 * w, s as f64 * h, r as f64 * h).unwrap();
                    start = None;
                }
                _ => {}
            }
        }
    }
    d
}

// Estimates the width of a string in ems for a typical book face.
fn ems(text: &str) -> f64 {
    text.chars()
        .map(|c| match c {
            'i' | 'l' | '.' | ',' | ';' | ':' | '!' | '\'' | '’' | '‘' | ' ' => 0.28,
            'f' | 'j' | 't' | 'r' | 'I' | '-' => 0.35,
            'm' | 'w' => 0.8,
            'M' | 'W' | '—' => 0.92,
            '?' | '“' | '”' | '"' => 0.45,
            c if c.is_uppercase() => 0.68,
            _ => 0.52,
        })
        .sum()
}

// Joins the words that sit side by side on one piece into phrases, each given as (row, column, cells, text).
fn phrases(l: &Layout) -> Vec<(usize, usize, usize, String)> {
    let mut out: Vec<(usize, usize, usize, String)> = Vec::new();
    for &(row, col, len, text) in &l.words {
        let piece = at(l, row as isize, col as isize);
        match out.last_mut() {
            Some(last) if last.0 == row && last.1 + last.2 == col && at(l, row as isize, last.1 as isize) == piece => {
                last.2 += len;
                last.3.push(' ');
                last.3.push_str(text);
            }
            _ => out.push((row, col, len, text.to_string())),
        }
    }
    out
}

// Returns the words as SVG text elements: each centred over its cells at one size, or with `fit` each phrase sized
// and spaced to fill its part of a piece.
fn words(l: &Layout, w: f64, h: f64, style: &Text) -> String {
    let mut s = String::new();
    let spans = if style.fit { phrases(l) } else { l.words.iter().map(|&(r, c, n, t)| (r, c, n, t.to_string())).collect() };
    for (row, col, len, text) in spans {
        let room = len as f64 * w * 0.8;
        let width = ems(&text);
        let size = if style.fit { (h * 0.5 * style.scale).min(room / width) } else { h * 0.32 * style.scale };
        let letters = text.chars().count();
        let gap = if style.fit && letters > 1 { ((room * 0.6 - size * width) / (letters - 1) as f64).clamp(0.0, size * 0.3) } else { 0.0 };
        let x = (col as f64 + len as f64 / 2.0) * w + gap / 2.0;
        let y = (row as f64 + 0.5) * h + size * 0.33;
        let text = text.replace('&', "&amp;").replace('<', "&lt;");
        write!(s, r#"<text x="{x:.3}" y="{y:.3}" font-size="{size:.3}""#).unwrap();
        if gap > 0.0 {
            write!(s, r#" letter-spacing="{gap:.3}""#).unwrap();
        }
        write!(s, ">{text}</text>").unwrap();
    }
    s
}

// Returns the font families as the value of an SVG attribute: names quoted, generic families bare, serif last.
fn family(style: &Text) -> String {
    const GENERIC: [&str; 6] = ["serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui"];
    let mut names: Vec<String> = Vec::new();
    for part in style.font.split(',').take(8) {
        let name: String = part.chars().filter(|c| !matches!(c, '"' | '\'' | '\\' | '<' | '>' | '&') && !c.is_control()).take(80).collect();
        match name.trim() {
            "" => {}
            name if GENERIC.contains(&name) => names.push(name.into()),
            name => names.push(format!("'{name}'")),
        }
    }
    if names.is_empty() {
        names.push("Georgia".into());
    }
    if names.last().map(String::as_str) != Some("serif") {
        names.push("serif".into());
    }
    names.join(", ")
}

// Fill colour for a piece letter; tetrominoes get a deeper tone than pentominoes, second copies a slightly darker one.
fn fill(piece: char) -> String {
    let name = base_name(piece);
    let i = ALL_NAMES.find(name).unwrap_or(0);
    let (s, l) = if name.is_lowercase() { (45, 70) } else { (60, 85) };
    let l = if name == piece { l } else { l - 7 };
    format!("hsl({}, {s}%, {l}%)", i * 137 % 360)
}

// Draws tiled stanzas as a colour picture: filled pieces, outlines between pieces, and the words. `shape` is the
// height of a cell as a fraction of its width.
pub fn colour_svg(parts: &[(&Stanza, &str)], shape: f64, style: &Text) -> String {
    let (w, h) = (66.0, (66.0 * shape.clamp(0.2, 5.0)).round());
    let l = layout(parts);
    let (width, height) = (l.cols as f64 * w, l.cells.len() as f64 * h);
    let mut s = String::new();
    write!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-2 -2 {} {}" font-family="{}" text-anchor="middle">"#, width + 4.0, height + 4.0, family(style)).unwrap();
    for (r, row) in l.cells.iter().enumerate() {
        for (c, &(_, piece)) in row.iter().enumerate() {
            write!(s, r#"<rect x="{}" y="{}" width="{w}" height="{h}" fill="{}"/>"#, c as f64 * w, r as f64 * h, fill(piece)).unwrap();
        }
    }
    write!(s, r##"<path d="{}" fill="none" stroke="#222" stroke-width="2.5" stroke-linecap="square"/><g fill="#111">{}</g></svg>"##, outline(&l, w, h), words(&l, w, h, style)).unwrap();
    s
}

// Draws tiled stanzas for a laser cutter, sized in millimetres: red hairlines to cut along piece edges, black words to engrave.
pub fn laser_svg(parts: &[(&Stanza, &str)], cell_w: f64, cell_h: f64, style: &Text) -> String {
    let l = layout(parts);
    let (width, height) = (l.cols as f64 * cell_w, l.cells.len() as f64 * cell_h);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}mm" height="{height}mm" viewBox="0 0 {width} {height}"><path d="{}" fill="none" stroke="#ff0000" stroke-width="0.1"/><g fill="#000000" font-family="{}" text-anchor="middle">{}</g></svg>"##,
        outline(&l, cell_w, cell_h),
        family(style),
        words(&l, cell_w, cell_h, style)
    )
}

// Wraps a drawing in a minimal standalone page.
pub fn page(svg: &str) -> String {
    format!("<!DOCTYPE html>\n<meta charset=\"utf-8\">\n<div style=\"max-width:680px\">\n{svg}\n</div>\n")
}
