use std::fmt::Write;
use ttf_parser::{Face, GlyphId, OutlineBuilder, name_id};

type Point = (f64, f64);

// A font file, read for the widths and outlines of its letters.
pub struct Font<'a>(Face<'a>);

// One step of a letter outline, in drawing units.
enum Step {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

// Collects a glyph outline, moved to a pen position and scaled, with y growing downward.
struct Pen {
    steps: Vec<Step>,
    x: f64,
    y: f64,
    k: f64,
}

impl Pen {
    fn at(&self, x: f32, y: f32) -> Point {
        (self.x + self.k * x as f64, self.y - self.k * y as f64)
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.steps.push(Step::Move(self.at(x, y)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.steps.push(Step::Line(self.at(x, y)));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.steps.push(Step::Quad(self.at(x1, y1), self.at(x, y)));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.steps.push(Step::Cubic(self.at(x1, y1), self.at(x2, y2), self.at(x, y)));
    }
    fn close(&mut self) {
        self.steps.push(Step::Close);
    }
}

// Number of straight pieces that keep a curve with the given bend within the tolerance.
fn pieces(bend: f64, tolerance: f64) -> usize {
    ((bend / tolerance).sqrt().ceil() as usize).clamp(1, 32)
}

fn bend(a: Point, b: Point, c: Point) -> f64 {
    (a.0 - 2.0 * b.0 + c.0).hypot(a.1 - 2.0 * b.1 + c.1)
}

impl<'a> Font<'a> {
    // Reads a TrueType or OpenType font file.
    pub fn parse(data: &'a [u8]) -> Result<Font<'a>, String> {
        Face::parse(data, 0).map(Font).map_err(|_| "that is not a font file this app can read; use a .ttf or .otf file".into())
    }

    // Returns the font's full name.
    pub fn name(&self) -> String {
        let named = |id| self.0.names().into_iter().find(|n| n.name_id == id && n.is_unicode()).and_then(|n| n.to_string());
        named(name_id::FULL_NAME).or_else(|| named(name_id::FAMILY)).unwrap_or_else(|| "font file".into())
    }

    fn glyph(&self, c: char) -> GlyphId {
        self.0.glyph_index(c).unwrap_or(GlyphId(0))
    }

    // Returns the width of a string in ems.
    pub fn ems(&self, text: &str) -> f64 {
        let units: f64 = text.chars().map(|c| self.0.glyph_hor_advance(self.glyph(c)).unwrap_or(0) as f64).sum();
        units / self.0.units_per_em() as f64
    }

    // Returns the width of a string in ems, and how far the ink of its first and last letters reaches beyond the
    // start and the end of that width.
    pub fn extent(&self, text: &str) -> (f64, f64, f64) {
        let em = self.0.units_per_em() as f64;
        let bounds = |c: char| self.0.glyph_bounding_box(self.glyph(c));
        let before = text.chars().next().and_then(bounds).map_or(0.0, |b| -(b.x_min as f64));
        let after = text.chars().last().and_then(|c| Some(bounds(c)?.x_max as f64 - self.0.glyph_hor_advance(self.glyph(c))? as f64)).unwrap_or(0.0);
        (self.ems(text), before.max(0.0) / em, after.max(0.0) / em)
    }

    // Returns the outline of each letter of a string set at `size` from `left` on the baseline `y`, with `gap`
    // added after every letter.
    fn outlines(&self, text: &str, left: f64, y: f64, size: f64, gap: f64) -> Vec<Vec<Step>> {
        let k = size / self.0.units_per_em() as f64;
        let mut x = left;
        text.chars()
            .map(|c| {
                let id = self.glyph(c);
                let mut pen = Pen { steps: Vec::new(), x, y, k };
                self.0.outline_glyph(id, &mut pen);
                x += k * self.0.glyph_hor_advance(id).unwrap_or(0) as f64 + gap;
                pen.steps
            })
            .collect()
    }

    // Returns a string as SVG path data.
    pub fn path(&self, text: &str, left: f64, y: f64, size: f64, gap: f64) -> String {
        let mut d = String::new();
        for step in self.outlines(text, left, y, size, gap).iter().flatten() {
            match *step {
                Step::Move(p) => write!(d, "M{:.2} {:.2}", p.0, p.1),
                Step::Line(p) => write!(d, "L{:.2} {:.2}", p.0, p.1),
                Step::Quad(a, p) => write!(d, "Q{:.2} {:.2} {:.2} {:.2}", a.0, a.1, p.0, p.1),
                Step::Cubic(a, b, p) => write!(d, "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}", a.0, a.1, b.0, b.1, p.0, p.1),
                Step::Close => write!(d, "Z"),
            }
            .unwrap();
        }
        d
    }

    // Returns a string as closed polygons, one list per letter, with curves straightened to within `tolerance` and
    // points in the middle of a straight run dropped.
    pub fn polygons(&self, text: &str, left: f64, y: f64, size: f64, gap: f64, tolerance: f64) -> Vec<Vec<Vec<Point>>> {
        let mut letters = Vec::new();
        for steps in self.outlines(text, left, y, size, gap) {
            let mut rings: Vec<Vec<Point>> = Vec::new();
            let mut ring: Vec<Point> = Vec::new();
            let mut finish = |ring: &mut Vec<Point>| {
                ring.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
                if ring.len() > 1 && ring.first() == ring.last() {
                    ring.pop();
                }
                let mut i = 0;
                while ring.len() > 2 && i < ring.len() {
                    let (a, b, c) = (ring[(i + ring.len() - 1) % ring.len()], ring[i], ring[(i + 1) % ring.len()]);
                    if ((b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)).abs() < 1e-9 {
                        ring.remove(i);
                        i = i.saturating_sub(1);
                    } else {
                        i += 1;
                    }
                }
                if ring.len() > 2 {
                    rings.push(std::mem::take(ring));
                }
                ring.clear();
            };
            for step in steps {
                let from = ring.last().copied().unwrap_or((0.0, 0.0));
                match step {
                    Step::Move(p) => {
                        finish(&mut ring);
                        ring.push(p);
                    }
                    Step::Line(p) => ring.push(p),
                    Step::Quad(a, p) => {
                        let n = pieces(bend(from, a, p) / 4.0, tolerance);
                        for i in 1..=n {
                            let t = i as f64 / n as f64;
                            let u = 1.0 - t;
                            ring.push((u * u * from.0 + 2.0 * u * t * a.0 + t * t * p.0, u * u * from.1 + 2.0 * u * t * a.1 + t * t * p.1));
                        }
                    }
                    Step::Cubic(a, b, p) => {
                        let n = pieces(bend(from, a, b).max(bend(a, b, p)) * 0.75, tolerance);
                        for i in 1..=n {
                            let t = i as f64 / n as f64;
                            let u = 1.0 - t;
                            let (k0, k1, k2, k3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                            ring.push((k0 * from.0 + k1 * a.0 + k2 * b.0 + k3 * p.0, k0 * from.1 + k1 * a.1 + k2 * b.1 + k3 * p.1));
                        }
                    }
                    Step::Close => finish(&mut ring),
                }
            }
            finish(&mut ring);
            letters.push(rings);
        }
        letters
    }
}
