use crate::pieces::{ALL_NAMES, base_name};
use crate::poem::Stanza;
use std::fmt::Write;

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

// Returns the words as SVG text elements, each centred over its cells.
fn words(l: &Layout, w: f64, h: f64, size: f64) -> String {
    let mut s = String::new();
    for &(row, col, len, text) in &l.words {
        let x = (col as f64 + len as f64 / 2.0) * w;
        let y = (row as f64 + 0.5) * h + size * 0.35;
        let text = text.replace('&', "&amp;").replace('<', "&lt;");
        write!(s, r#"<text x="{x:.3}" y="{y:.3}">{text}</text>"#).unwrap();
    }
    s
}

// Fill colour for a piece letter; tetrominoes get a deeper tone than pentominoes, second copies a slightly darker one.
fn fill(piece: char) -> String {
    let name = base_name(piece);
    let i = ALL_NAMES.find(name).unwrap_or(0);
    let (s, l) = if name.is_lowercase() { (45, 70) } else { (60, 85) };
    let l = if name == piece { l } else { l - 7 };
    format!("hsl({}, {s}%, {l}%)", i * 137 % 360)
}

// Draws tiled stanzas as a colour picture: filled pieces, outlines between pieces, and the words.
pub fn colour_svg(parts: &[(&Stanza, &str)]) -> String {
    let (w, h) = (66.0, 46.0);
    let l = layout(parts);
    let (width, height) = (l.cols as f64 * w, l.cells.len() as f64 * h);
    let mut s = String::new();
    write!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-2 -2 {} {}" font-family="Georgia, serif" font-size="15" text-anchor="middle">"#, width + 4.0, height + 4.0).unwrap();
    for (r, row) in l.cells.iter().enumerate() {
        for (c, &(_, piece)) in row.iter().enumerate() {
            write!(s, r#"<rect x="{}" y="{}" width="{w}" height="{h}" fill="{}"/>"#, c as f64 * w, r as f64 * h, fill(piece)).unwrap();
        }
    }
    write!(s, r##"<path d="{}" fill="none" stroke="#222" stroke-width="2.5" stroke-linecap="square"/><g fill="#111">{}</g></svg>"##, outline(&l, w, h), words(&l, w, h, 15.0)).unwrap();
    s
}

// Draws tiled stanzas for a laser cutter, sized in millimetres: red hairlines to cut along piece edges, black words to engrave.
pub fn laser_svg(parts: &[(&Stanza, &str)], cell_w: f64, cell_h: f64) -> String {
    let l = layout(parts);
    let (width, height) = (l.cols as f64 * cell_w, l.cells.len() as f64 * cell_h);
    let size = cell_h * 0.3;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}mm" height="{height}mm" viewBox="0 0 {width} {height}"><path d="{}" fill="none" stroke="#ff0000" stroke-width="0.1"/><g fill="#000000" font-family="Georgia, serif" font-size="{size:.3}" text-anchor="middle">{}</g></svg>"##,
        outline(&l, cell_w, cell_h),
        words(&l, cell_w, cell_h, size)
    )
}

// Wraps a drawing in a minimal standalone page.
pub fn page(svg: &str) -> String {
    format!("<!DOCTYPE html>\n<meta charset=\"utf-8\">\n<div style=\"max-width:680px\">\n{svg}\n</div>\n")
}
