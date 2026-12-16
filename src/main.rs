mod serve;

use count_the_ways::solver::{CountOptions, Found, Problem};
use count_the_ways::whole::Whole;
use count_the_ways::font::Font;
use count_the_ways::{pieces, poem, render, stl, syllables};
use std::time::Instant;

const USAGE: &str = "usage:
  count-the-ways serve     [--port N] [--threads N] [--memory MB]
  count-the-ways syllables <verse.txt> [--target N]
  count-the-ways solve     <poem.txt> [--seed N] [--whole] [--html FILE] [--stl FILE] [--font NAME] [--font-file FILE] [--text-size PERCENT] [--fit] [--cell WxH]
  count-the-ways count     <poem.txt | RxC> [--stanza N] [--threads N] [--memory MB] [--memo-left N] [--checkpoint FILE]
  count-the-ways list      <poem.txt | RxC> [--stanza N] [--threads N] --save FILE
  count-the-ways estimate  <poem.txt | RxC> [--stanza N] [--threads N] [--probes N]";

struct Args {
    command: String,
    target: String,
    stanza: Option<usize>,
    threads: usize,
    probes: u64,
    memory: usize,
    memo_left: u32,
    port: u16,
    syllables: usize,
    checkpoint: Option<String>,
    seed: Option<u64>,
    save: Option<String>,
    html: Option<String>,
    stl: Option<String>,
    whole: bool,
    font: String,
    font_file: Option<String>,
    text_size: u64,
    fit: bool,
    cell: (f64, f64),
}

// Parses the command line.
fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1).peekable();
    let command = it.next().ok_or(USAGE)?;
    let target = if command == "serve" { String::new() } else { it.next().ok_or(USAGE)? };
    let mut a = Args {
        command,
        target,
        stanza: None,
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        probes: 2_000_000,
        memory: 2048,
        memo_left: 5,
        port: 8043,
        syllables: 10,
        checkpoint: None,
        seed: None,
        save: None,
        html: None,
        stl: None,
        whole: false,
        font: "Georgia".into(),
        font_file: None,
        text_size: 100,
        fit: false,
        cell: (15.0, 15.0),
    };
    while let Some(flag) = it.next() {
        if flag == "--whole" || flag == "--fit" {
            a.whole |= flag == "--whole";
            a.fit |= flag == "--fit";
            continue;
        }
        let v = it.next().ok_or(format!("{flag} needs a value"))?;
        let num = || v.parse::<u64>().map_err(|_| format!("{flag}: bad number {v}"));
        match flag.as_str() {
            "--stanza" => a.stanza = Some(num()? as usize),
            "--threads" => a.threads = num()?.max(1) as usize,
            "--probes" => a.probes = num()?,
            "--memory" => a.memory = num()? as usize,
            "--memo-left" => a.memo_left = num()? as u32,
            "--port" => a.port = num()? as u16,
            "--target" => a.syllables = num()? as usize,
            "--checkpoint" => a.checkpoint = Some(v),
            "--seed" => a.seed = Some(num()?),
            "--save" => a.save = Some(v),
            "--html" => a.html = Some(v),
            "--stl" => a.stl = Some(v),
            "--font" => a.font = v,
            "--font-file" => a.font_file = Some(v),
            "--text-size" => a.text_size = num()?,
            "--cell" => {
                let (w, h) = v.split_once('x').unwrap_or((&v, &v));
                let mm = |t: &str| t.parse::<f64>().ok().filter(|n| (1.0..=500.0).contains(n)).ok_or(format!("{flag}: bad size {v}"));
                a.cell = (mm(w)?, mm(h)?);
            }
            _ => return Err(format!("unknown option {flag}\n{USAGE}")),
        }
    }
    Ok(a)
}

// Writes the files asked for with --html and --stl for tiled stanzas.
fn write_out(a: &Args, parts: &[(&poem::Stanza, &str)]) -> Result<(), String> {
    let data = a.font_file.as_ref().map(|path| std::fs::read(path).map_err(|e| format!("{path}: {e}"))).transpose()?;
    let font = data.as_deref().map(Font::parse).transpose()?;
    let metrics = font.as_ref().map_or(render::Metrics::Rough, render::Metrics::Outlined);
    let style = render::Text { font: &a.font, scale: a.text_size as f64 / 100.0, fit: a.fit, metrics };
    if let Some(path) = &a.html {
        std::fs::write(path, render::page(&render::colour_svg(parts, a.cell.1 / a.cell.0, &style))).map_err(|e| format!("{path}: {e}"))?;
    }
    if let Some(path) = &a.stl {
        std::fs::write(path, stl::stl(parts, a.cell.0, a.cell.1, &style)?).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(())
}

// Turns the target into labelled problems: one blank board for "RxC", otherwise the selected stanzas of a poem file.
fn problems(a: &Args) -> Result<Vec<(String, Problem, Option<poem::Stanza>)>, String> {
    if let Some((r, c)) = a.target.split_once('x') {
        if let (Ok(r), Ok(c)) = (r.parse(), c.parse()) {
            return Ok(vec![(format!("blank {r}x{c}"), Problem::blank(r, c)?, None)]);
        }
    }
    let text = std::fs::read_to_string(&a.target).map_err(|e| format!("{}: {e}", a.target))?;
    let mut out = Vec::new();
    for (i, stanza) in poem::parse(&text)?.into_iter().enumerate() {
        if a.stanza.is_none_or(|n| n == i + 1) {
            let p = Problem::for_stanza(&stanza, a.seed)?;
            out.push((format!("stanza {} ({}x{})", i + 1, p.rows, p.cols), p, Some(stanza)));
        }
    }
    if out.is_empty() { Err("no matching stanza".into()) } else { Ok(out) }
}

// Prints one tiling of the poem taken as a single board and, with --html, writes its picture.
fn solve_whole(a: &Args) -> Result<(), String> {
    if a.command != "solve" {
        return Err("--whole only works with solve".into());
    }
    let text = std::fs::read_to_string(&a.target).map_err(|e| format!("{}: {e}", a.target))?;
    let poem = poem::join(&poem::parse(&text)?)?;
    let label = format!("whole poem ({}x{})", poem.rows, poem.cols);
    match Whole::new(&poem)?.first(a.seed.unwrap_or(1), None) {
        Found::Tiling(grid) => {
            println!("{label}:\n{}", pieces::grid_text(&grid));
            write_out(a, &[(&poem, &grid)])?;
        }
        _ => println!("{label}: no tiling exists\n"),
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let a = parse_args()?;
    match a.command.as_str() {
        "serve" => return serve::serve(a.port, a.threads, a.memory),
        "syllables" => {
            let text = std::fs::read_to_string(&a.target).map_err(|e| format!("{}: {e}", a.target))?;
            print!("{}", syllables::guess(&text, a.syllables));
            return Ok(());
        }
        _ => {}
    }
    if a.whole {
        return solve_whole(&a);
    }
    let problems = problems(&a)?;
    let mut solved = Vec::new();
    let mut saved = Vec::new();
    for (label, p, stanza) in &problems {
        let start = Instant::now();
        match a.command.as_str() {
            "solve" => match p.first(None) {
                Found::Tiling(grid) => {
                    println!("{label}:\n{}\n", grid.replace(' ', "\n"));
                    if let Some(st) = stanza {
                        solved.push((st, grid));
                    }
                }
                _ => println!("{label}: no tiling exists\n"),
            },
            "count" => {
                let o = CountOptions { threads: a.threads, memory_mb: a.memory, memo_left: a.memo_left, checkpoint: a.checkpoint.clone(), progress: None };
                println!("{label}: {} tilings in {:.1}s", p.count(&o)?, start.elapsed().as_secs_f64());
            }
            "list" => {
                let grids = p.collect(a.threads);
                println!("{label}: {} tilings in {:.1}s", grids.len(), start.elapsed().as_secs_f64());
                saved.extend(grids);
            }
            "estimate" => {
                let e = p.estimate(a.probes, a.threads, a.seed.unwrap_or(1));
                println!(
                    "{label}: ~{:.3e} tilings (std err {:.1e}), ~{:.3e} search nodes, {} probes in {:.1}s",
                    e.solutions, e.std_err, e.nodes, a.probes, start.elapsed().as_secs_f64()
                );
            }
            _ => return Err(USAGE.into()),
        }
    }
    if let Some(path) = &a.save {
        std::fs::write(path, saved.join("\n") + "\n").map_err(|e| format!("{path}: {e}"))?;
    }
    let parts: Vec<(&poem::Stanza, &str)> = solved.iter().map(|(s, g)| (*s, g.as_str())).collect();
    write_out(&a, &parts)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
