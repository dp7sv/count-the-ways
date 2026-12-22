use crate::poem::Stanza;
use crate::render::{Layout, Metrics, Text, at, layout, spans};

// Millimeters: piece thickness, height of the raised letters, the margin taken off every piece edge so that printed
// pieces slide together, how far the letters reach down into the piece, and how closely curves are followed.
const THICKNESS: f64 = 3.0;
const RELIEF: f64 = 0.6;
const CLEARANCE: f64 = 0.15;
const SINK: f64 = 0.2;
const TOLERANCE: f64 = 0.02;

type Point = (f64, f64);
type Triangle = [[f64; 3]; 3];

// Adds a vertical wall from a to b between two heights, facing the right-hand side of that direction.
fn wall(mesh: &mut Vec<Triangle>, a: Point, b: Point, low: f64, high: f64) {
    mesh.push([[a.0, a.1, low], [b.0, b.1, low], [b.0, b.1, high]]);
    mesh.push([[a.0, a.1, low], [b.0, b.1, high], [a.0, a.1, high]]);
}

// Adds a flat triangle at a height, facing up or down.
fn flat(mesh: &mut Vec<Triangle>, a: Point, b: Point, c: Point, z: f64, up: bool) {
    let turn = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    if turn.abs() < 1e-12 {
        return;
    }
    let (b, c) = if (turn > 0.0) == up { (b, c) } else { (c, b) };
    mesh.push([[a.0, a.1, z], [b.0, b.1, z], [c.0, c.1, z]]);
}

// Builds the pieces as separate solids, each shrunk by the clearance on every side. Every cell is cut into a
// three by three grid so that edge strips and corners can be left out where the neighbor is another piece.
pub(crate) fn pieces(l: &Layout, w: f64, h: f64) -> Vec<Triangle> {
    let (rows, cols) = (l.cells.len() as isize, l.cols as isize);
    let solid = |fx: isize, fy: isize| {
        if fx < 0 || fy < 0 {
            return false;
        }
        let (c, i, r, j) = (fx / 3, fx % 3 - 1, fy / 3, fy % 3 - 1);
        let me = at(l, r, c);
        me.is_some() && (i == 0 || at(l, r, c + i) == me) && (j == 0 || at(l, r + j, c) == me) && (i == 0 || j == 0 || at(l, r + j, c + i) == me)
    };
    let x = |fx: isize| (fx / 3) as f64 * w + [0.0, CLEARANCE, w - CLEARANCE][(fx % 3) as usize];
    let y = |fy: isize| rows as f64 * h - ((fy / 3) as f64 * h + [0.0, CLEARANCE, h - CLEARANCE][(fy % 3) as usize]);
    let mut mesh = Vec::new();
    for fy in 0..rows * 3 {
        for fx in 0..cols * 3 {
            if !solid(fx, fy) {
                continue;
            }
            let (sw, se, ne, nw) = ((x(fx), y(fy + 1)), (x(fx + 1), y(fy + 1)), (x(fx + 1), y(fy)), (x(fx), y(fy)));
            for (z, up) in [(THICKNESS, true), (0.0, false)] {
                flat(&mut mesh, sw, se, ne, z, up);
                flat(&mut mesh, sw, ne, nw, z, up);
            }
            for (a, b, nx, ny) in [(sw, se, fx, fy + 1), (se, ne, fx + 1, fy), (ne, nw, fx, fy - 1), (nw, sw, fx - 1, fy)] {
                if !solid(nx, ny) {
                    wall(&mut mesh, a, b, 0.0, THICKNESS);
                }
            }
        }
    }
    mesh
}

// Twice the area of a polygon, positive when it runs counterclockwise.
fn area(ring: &[Point]) -> f64 {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()])).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum()
}

fn inside(p: Point, ring: &[Point]) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            odd = !odd;
        }
    }
    odd
}

// Builds one letter as solids between two heights from its outline rings, pairing each outer ring with its holes.
fn letter(mesh: &mut Vec<Triangle>, mut rings: Vec<Vec<Point>>, low: f64, high: f64) {
    let depth: Vec<usize> = rings.iter().map(|r| rings.iter().filter(|o| !std::ptr::eq(*o, r) && inside(r[0], o)).count()).collect();
    for (ring, d) in rings.iter_mut().zip(&depth) {
        if (area(ring) > 0.0) != (d % 2 == 0) {
            ring.reverse();
        }
    }
    for (i, outer) in rings.iter().enumerate().filter(|(i, _)| depth[*i] % 2 == 0) {
        let holes = rings.iter().enumerate().filter(|(j, hole)| depth[*j] == depth[i] + 1 && inside(hole[0], outer)).map(|(_, hole)| hole);
        let mut points: Vec<Point> = outer.clone();
        let mut starts = Vec::new();
        for hole in holes {
            starts.push(points.len());
            points.extend(hole);
        }
        let coords: Vec<f64> = points.iter().flat_map(|p| [p.0, p.1]).collect();
        for t in earcutr::earcut(&coords, &starts, 2).unwrap_or_default().chunks_exact(3) {
            flat(mesh, points[t[0]], points[t[1]], points[t[2]], high, true);
            flat(mesh, points[t[0]], points[t[1]], points[t[2]], low, false);
        }
        for (k, &start) in std::iter::once(&0).chain(&starts).enumerate() {
            let end = starts.get(k).copied().unwrap_or(points.len());
            for n in start..end {
                wall(mesh, points[n], points[if n + 1 == end { start } else { n + 1 }], low, high);
            }
        }
    }
}

// Returns tiled stanzas as a binary STL file in millimeters for 3D printing: the pieces lying in place with a small
// gap between them and the words raised on top. Needs a font file for the outlines of the letters.
pub fn stl(parts: &[(&Stanza, &str)], cell_w: f64, cell_h: f64, style: &Text) -> Result<Vec<u8>, String> {
    let Metrics::Outlined(font) = style.metrics else {
        return Err("a 3D print needs the outlines of the letters: load a font file first".into());
    };
    let l = layout(parts);
    let top = l.cells.len() as f64 * cell_h;
    let mut mesh = pieces(&l, cell_w, cell_h);
    for span in spans(&l, cell_w, cell_h, style) {
        for rings in font.polygons(&span.text, span.left, span.y, span.size, span.gap, TOLERANCE) {
            let rings = rings.into_iter().map(|r| r.into_iter().map(|p| (p.0, top - p.1)).collect()).collect();
            letter(&mut mesh, rings, THICKNESS - SINK, THICKNESS + RELIEF);
        }
    }
    let mut out = vec![0u8; 80];
    out[..14].copy_from_slice(b"Count the Ways");
    out.extend((mesh.len() as u32).to_le_bytes());
    for [a, b, c] in &mesh {
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let size = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
        for value in n.iter().map(|k| k / size).chain([a, b, c].into_iter().flatten().copied()) {
            out.extend((value as f32).to_le_bytes());
        }
        out.extend([0u8, 0]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poem;
    use std::collections::HashMap;

    #[test]
    fn piece_solids_are_closed() {
        let stanza = &poem::parse("a b c d\ne f g h\ni j k l\n").unwrap()[0];
        let mesh = pieces(&layout(&[(stanza, "AABB AABC DDCC")]), 10.0, 10.0);
        let key = |p: [f64; 3]| p.map(|v| (v * 1000.0).round() as i64);
        let mut edges: HashMap<([i64; 3], [i64; 3]), i32> = HashMap::new();
        for t in &mesh {
            for i in 0..3 {
                *edges.entry((key(t[i]), key(t[(i + 1) % 3]))).or_default() += 1;
            }
        }
        assert!(edges.iter().all(|((a, b), n)| *n == 1 && edges.get(&(*b, *a)) == Some(&1)));
    }
}
