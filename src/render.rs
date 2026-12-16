use crate::font::Font;
use crate::pieces::{ALL_NAMES, base_name};
use crate::poem::Stanza;
use std::collections::HashMap;
use std::fmt::Write;

// The size of a word in ems: its width, and how far its ink reaches beyond the start and the end of that width.
pub type Extent = (f64, f64, f64);

// Where the sizes of the words come from: a rough table of letter widths, sizes that the page measured for each
// word in the chosen font, or a font file, whose letters are then drawn as outlines instead of live text.
pub enum Metrics<'a> {
    Rough,
    Measured(&'a HashMap<&'a str, Extent>),
    Outlined(&'a Font<'a>),
}

// How the words are set: the font family, a multiplier on the usual size, whether the words on each piece are
// fitted to it as one phrase instead of being set word by word, and where their widths come from.
pub struct Text<'a> {
    pub font: &'a str,
    pub scale: f64,
    pub fit: bool,
    pub metrics: Metrics<'a>,
}

// A poem laid out for drawing: its stanzas stacked into one grid, each cell tagged with its stanza and piece letter.
pub(crate) struct Layout<'a> {
    pub cells: Vec<Vec<(usize, char)>>,
    pub cols: usize,
    words: Vec<(usize, usize, usize, &'a str)>,
}

// A run of text placed in a drawing: where it starts on its baseline, its font size, the gap added after each
// letter, and its length including those gaps.
pub(crate) struct Span {
    pub text: String,
    pub left: f64,
    pub y: f64,
    pub size: f64,
    pub gap: f64,
    pub length: f64,
}

// Stacks tiled stanzas, given as (stanza, letter grid) pairs, into one layout.
pub(crate) fn layout<'a>(parts: &[(&'a Stanza, &str)]) -> Layout<'a> {
    let mut l = Layout { cells: Vec::new(), cols: parts.iter().map(|(s, _)| s.cols).max().unwrap_or(0), words: Vec::new() };
    for (i, (stanza, grid)) in parts.iter().enumerate() {
        let top = l.cells.len();
        l.words.extend(stanza.words.iter().map(|w| (top + w.row, w.col, w.len, w.text.as_str())));
        l.cells.extend(grid.split(' ').map(|row| row.chars().map(|c| (i, c)).collect::<Vec<_>>()));
    }
    l
}

// Returns the cell at a position, or None outside the layout.
pub(crate) fn at(l: &Layout, r: isize, c: isize) -> Option<(usize, char)> {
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

// Groups the words to set together, each group given as (row, column, cells, words): single words, or with `fit`
// the words that sit side by side on one piece.
fn groups<'a>(l: &Layout<'a>, fit: bool) -> Vec<(usize, usize, usize, Vec<&'a str>)> {
    let mut out: Vec<(usize, usize, usize, Vec<&'a str>)> = Vec::new();
    for &(row, col, len, text) in &l.words {
        let piece = at(l, row as isize, col as isize);
        match out.last_mut() {
            Some(last) if fit && last.0 == row && last.1 + last.2 == col && at(l, row as isize, last.1 as isize) == piece => {
                last.2 += len;
                last.3.push(text);
            }
            _ => out.push((row, col, len, vec![text])),
        }
    }
    out
}

// Returns the size of words set with spaces between them.
fn extent(words: &[&str], metrics: &Metrics) -> Extent {
    let one = |text: &str| match metrics {
        Metrics::Rough => (ems(text), 0.0, 0.0),
        Metrics::Measured(known) => known.get(text).copied().unwrap_or((ems(text), 0.0, 0.0)),
        Metrics::Outlined(font) => font.extent(text),
    };
    let width = words.iter().map(|w| one(w).0).sum::<f64>() + one(" ").0 * (words.len() - 1) as f64;
    (width, one(words[0]).1, one(words[words.len() - 1]).2)
}

// Places the words in cells of the given size: each centred over its cells and shrunk if its ink is too wide for
// them, or with `fit` each phrase sized and spaced to fill its part of a piece.
pub(crate) fn spans(l: &Layout, w: f64, h: f64, style: &Text) -> Vec<Span> {
    let margin = if matches!(style.metrics, Metrics::Rough) { 0.8 } else { 0.86 };
    groups(l, style.fit)
        .into_iter()
        .map(|(row, col, len, words)| {
            let room = len as f64 * w * margin;
            let (width, before, after) = extent(&words, &style.metrics);
            let ink = (width + before + after).max(0.01);
            let text = words.join(" ");
            let size = (h * if style.fit { 0.5 } else { 0.32 } * style.scale).min(h * 0.8).min(room / ink);
            let letters = text.chars().count();
            let gap = if style.fit && letters > 1 { ((room * 0.6 - size * ink) / (letters - 1) as f64).clamp(0.0, size * 0.3) } else { 0.0 };
            let length = size * width + gap * (letters - 1) as f64;
            let left = (col as f64 + len as f64 / 2.0) * w - (length + size * (after - before)) / 2.0;
            Span { text, left, y: (row as f64 + 0.5) * h + size * 0.33, size, gap, length }
        })
        .collect()
}

// Returns the words as SVG: text elements, or paths when the style has a font file to take outlines from.
fn words(l: &Layout, w: f64, h: f64, style: &Text) -> String {
    let mut s = String::new();
    for span in spans(l, w, h, style) {
        if let Metrics::Outlined(font) = style.metrics {
            write!(s, r#"<path d="{}"/>"#, font.path(&span.text, span.left, span.y, span.size, span.gap)).unwrap();
            continue;
        }
        write!(s, r#"<text x="{:.3}" y="{:.3}" font-size="{:.3}""#, span.left + (span.length + span.gap) / 2.0, span.y, span.size).unwrap();
        if span.gap > 0.0 {
            write!(s, r#" letter-spacing="{:.3}""#, span.gap).unwrap();
        }
        write!(s, ">{}</text>", span.text.replace('&', "&amp;").replace('<', "&lt;")).unwrap();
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
