use crate::poem::{self, Stanza};
use crate::solver::{Found, Problem};
use crate::whole::Whole;
use crate::render::{self, Text};
use crate::pieces;

include!(concat!(env!("OUT_DIR"), "/poems.rs"));

// Boards a single tiling search may visit before giving up.
const SOLVE_BUDGET: u64 = 100_000_000;
// The same for a whole-poem search, whose boards cost far more to visit.
const WHOLE_BUDGET: u64 = 2_000_000;

// Quotes a string as a JSON value.
pub fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// Wraps an error message as a JSON object.
pub fn error(message: &str) -> String {
    format!("{{\"error\":{}}}", json(message))
}

// Names a stanza for display.
pub fn label(i: usize, stanza: &Stanza) -> String {
    format!("stanza {} ({}x{})", i + 1, stanza.rows, stanza.cols)
}

// Parses a layout into its stanzas, rejecting an empty one.
pub fn stanzas(layout: &str) -> Result<Vec<Stanza>, String> {
    match poem::parse(layout)? {
        s if s.is_empty() => Err("the layout is empty".into()),
        s => Ok(s),
    }
}

// Returns the stanza labels of a layout as JSON.
pub fn labels(layout: &str) -> String {
    match stanzas(layout) {
        Ok(s) => format!("{{\"labels\":[{}]}}", s.iter().enumerate().map(|(i, st)| json(&label(i, st))).collect::<Vec<_>>().join(",")),
        Err(e) => error(&e),
    }
}

// Returns the boards of a layout: its stanzas, or with `whole` the poem as a single board.
fn boards(layout: &str, whole: bool) -> Result<Vec<Stanza>, String> {
    stanzas(layout).and_then(|s| if whole { poem::join(&s).map(|j| vec![j]) } else { Ok(s) })
}

// Returns the poems that come with the app as JSON, each with a title taken from its first comment line.
pub fn poems() -> String {
    let items: Vec<String> = POEMS
        .iter()
        .map(|(name, text)| {
            let title = text.lines().next().and_then(|l| l.strip_prefix('#')).map_or(*name, |l| l.split(". ").next().unwrap_or(l).trim());
            format!("{{\"title\":{},\"text\":{}}}", json(title), json(text))
        })
        .collect();
    format!("[{}]", items.join(","))
}

// Finds up to n different tilings and returns them as JSON, plus a note for each board that could not be tiled.
// Each tiling has its piece grid as text and, as `parts`, one "board:grid" line per tiled board for draw.
pub fn solve(layout: &str, n: u64, seed: u64, whole: bool) -> String {
    let boards = match boards(layout, whole) {
        Ok(s) => s,
        Err(e) => return error(&e),
    };
    let mut notes = Vec::new();
    let mut grids: Vec<Vec<String>> = Vec::new();
    for (i, board) in boards.iter().enumerate() {
        let label = if whole { format!("whole poem ({}x{})", board.rows, board.cols) } else { label(i, board) };
        let mut found = Vec::new();
        for k in 0..n.clamp(1, 12) {
            let first = if whole {
                Whole::new(board).map(|mut w| w.first(seed + k, Some(WHOLE_BUDGET)))
            } else {
                Problem::for_stanza(board, Some(seed + k)).map(|p| p.first(Some(SOLVE_BUDGET)))
            };
            match first {
                Ok(Found::Tiling(g)) => {
                    if !found.contains(&g) {
                        found.push(g);
                    }
                }
                Ok(Found::NoTiling) => {
                    notes.push(format!("{label}: no tiling exists"));
                    break;
                }
                Ok(Found::GaveUp) => {
                    let hint = if whole { "" } else { "; count the tilings to be sure" };
                    notes.push(format!("{label}: no tiling found within the search limit{hint}"));
                    break;
                }
                Err(e) => {
                    notes.push(format!("{label}: {e}"));
                    break;
                }
            }
        }
        grids.push(found);
    }
    let solved: Vec<(usize, &Vec<String>)> = grids.iter().enumerate().filter(|(_, g)| !g.is_empty()).collect();
    let most = solved.iter().map(|(_, g)| g.len()).max().unwrap_or(0);
    let tilings: Vec<String> = (0..most)
        .map(|k| {
            let picked: Vec<(usize, &str)> = solved.iter().map(|(i, g)| (*i, g[k % g.len()].as_str())).collect();
            let parts: Vec<String> = picked.iter().map(|(i, g)| format!("{i}:{g}")).collect();
            let text: Vec<String> = picked.iter().map(|(_, g)| pieces::grid_text(g)).collect();
            format!("{{\"parts\":{},\"grid\":{}}}", json(&parts.join("\n")), json(&text.join("\n")))
        })
        .collect();
    let notes: Vec<String> = notes.iter().map(|n| json(n)).collect();
    format!("{{\"tilings\":[{}],\"notes\":[{}]}}", tilings.join(","), notes.join(","))
}

// Draws one tiling as JSON holding the colour and laser pictures. The input is the font family on its first line,
// then the `parts` lines that solve returned, a blank line, and the layout they belong to.
pub fn draw(input: &str, whole: bool, fit: bool, scale: f64, cell_w: f64, cell_h: f64) -> String {
    let Some((head, layout)) = input.split_once("\n\n") else {
        return error("nothing to draw");
    };
    let boards = match boards(layout, whole) {
        Ok(s) => s,
        Err(e) => return error(&e),
    };
    let (cell_w, cell_h) = (cell_w.clamp(1.0, 500.0), cell_h.clamp(1.0, 500.0));
    let mut lines = head.lines();
    let style = Text { font: lines.next().unwrap_or(""), scale: scale.clamp(0.2, 5.0), fit };
    let mut parts: Vec<(&Stanza, &str)> = Vec::new();
    for line in lines {
        let part = line.split_once(':').and_then(|(i, grid)| Some((boards.get(i.parse::<usize>().ok()?)?, grid)));
        match part {
            Some((board, grid)) if grid.split(' ').count() == board.rows && grid.split(' ').all(|r| r.chars().count() == board.cols) => parts.push((board, grid)),
            _ => return error("the tiling does not match the layout"),
        }
    }
    format!(
        "{{\"svg\":{},\"laser\":{}}}",
        json(&render::colour_svg(&parts, cell_h / cell_w, &style)),
        json(&render::laser_svg(&parts, cell_w, cell_h, &style))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_browning_solves_and_draws_fitted_phrases() {
        let (_, layout) = POEMS.iter().find(|(name, _)| *name == "browning").unwrap();
        let found = solve(layout, 1, 1, false);
        let parts = found.split("\"parts\":\"").nth(1).unwrap().split('"').next().unwrap().replace("\\n", "\n");
        let drawn = draw(&format!("Georgia\n{parts}\n\n{layout}"), false, true, 1.0, 20.0, 14.0);
        assert!(drawn.starts_with("{\"svg\""), "{drawn}");
        assert!(drawn.contains("letter-spacing"));
    }
}
