use crate::poem::{self, Stanza};
use crate::render;
use crate::solver::{Found, Problem};

// Boards a single tiling search may visit before giving up.
const SOLVE_BUDGET: u64 = 100_000_000;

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

// Finds up to n different tilings of each stanza and returns them as JSON: one drawn, stacked poem per tiling,
// plus a note for each stanza that could not be tiled.
pub fn solve(layout: &str, n: u64, seed: u64, cell_w: f64, cell_h: f64) -> String {
    let stanzas = match stanzas(layout) {
        Ok(s) => s,
        Err(e) => return error(&e),
    };
    let mut notes = Vec::new();
    let mut grids: Vec<Vec<String>> = Vec::new();
    for (i, stanza) in stanzas.iter().enumerate() {
        let label = label(i, stanza);
        let mut found = Vec::new();
        for k in 0..n.clamp(1, 12) {
            match Problem::for_stanza(stanza, Some(seed + k)).map(|p| p.first(Some(SOLVE_BUDGET))) {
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
                    notes.push(format!("{label}: no tiling found yet; count the tilings to be sure"));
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
    let solved: Vec<(&Stanza, &Vec<String>)> = stanzas.iter().zip(&grids).filter(|(_, g)| !g.is_empty()).collect();
    let most = solved.iter().map(|(_, g)| g.len()).max().unwrap_or(0);
    let tilings: Vec<String> = (0..most)
        .map(|k| {
            let parts: Vec<(&Stanza, &str)> = solved.iter().map(|(s, g)| (*s, g[k % g.len()].as_str())).collect();
            let text: Vec<String> = parts.iter().map(|(_, g)| g.replace(' ', "\n")).collect();
            format!(
                "{{\"svg\":{},\"laser\":{},\"grid\":{}}}",
                json(&render::colour_svg(&parts)),
                json(&render::laser_svg(&parts, cell_w.clamp(1.0, 500.0), cell_h.clamp(1.0, 500.0))),
                json(&(text.join("\n\n") + "\n"))
            )
        })
        .collect();
    let notes: Vec<String> = notes.iter().map(|n| json(n)).collect();
    format!("{{\"tilings\":[{}],\"notes\":[{}]}}", tilings.join(","), notes.join(","))
}
