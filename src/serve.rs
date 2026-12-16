use count_the_ways::api::{self, error, json};
use count_the_ways::solver::{CountOptions, Problem, Progress};
use count_the_ways::syllables;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("../docs/index.html");
const MAX_BODY: usize = 32 << 20;

// What the page shows for one stanza of the running or latest count.
struct StanzaCount {
    label: String,
    progress: Arc<Progress>,
    count: Option<u64>,
    seconds: f64,
}

#[derive(Default)]
struct CountJob {
    running: bool,
    stanzas: Vec<StanzaCount>,
    error: Option<String>,
}

struct Server {
    port: u16,
    threads: usize,
    memory_mb: usize,
    job: Mutex<CountJob>,
}

struct Request {
    method: String,
    path: String,
    query: String,
    origin: Option<String>,
    body: Vec<u8>,
}

impl Request {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

// Serves the poem page and its API on localhost until the process is stopped.
pub fn serve(port: u16, threads: usize, memory_mb: usize) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("port {port}: {e}"))?;
    let server = Arc::new(Server { port, threads, memory_mb, job: Mutex::new(CountJob::default()) });
    println!("Count the Ways is running at http://127.0.0.1:{port}/  (Ctrl+C to stop)");
    for stream in listener.incoming().flatten() {
        let server = server.clone();
        std::thread::spawn(move || {
            let _ = handle(&server, stream);
        });
    }
    Ok(())
}

// Reads one HTTP request from a connection.
fn read_request(stream: &mut TcpStream) -> Option<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    let mut data = Vec::new();
    let mut buf = [0u8; 8192];
    let head_end = loop {
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = stream.read(&mut buf).ok()?;
        if n == 0 || data.len() > MAX_BODY {
            return None;
        }
        data.extend_from_slice(&buf[..n]);
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_string(), first.next()?);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let header = |name: &str| {
        head.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    };
    let length: usize = header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if length > MAX_BODY {
        return None;
    }
    let mut body = data[head_end + 4..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&buf[..n]);
    }
    Some(Request { method, path: path.to_string(), query: query.to_string(), origin: header("origin"), body })
}

// Writes an HTTP response and closes the connection.
fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: impl AsRef<[u8]>) -> std::io::Result<()> {
    let body = body.as_ref();
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {content_type}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len())?;
    stream.write_all(body)
}

// Returns the value of a query parameter as a number, or the default.
fn param(query: &str, name: &str, default: f64) -> f64 {
    query.split('&').filter_map(|kv| kv.split_once('=')).find(|(k, _)| *k == name).and_then(|(_, v)| v.parse().ok()).unwrap_or(default)
}

// Routes one request.
fn handle(server: &Arc<Server>, mut stream: TcpStream) -> std::io::Result<()> {
    let Some(req) = read_request(&mut stream) else {
        return respond(&mut stream, "400 Bad Request", "text/plain", "bad request");
    };
    let own = [format!("http://127.0.0.1:{}", server.port), format!("http://localhost:{}", server.port)];
    if req.origin.as_ref().is_some_and(|o| !own.contains(o)) {
        return respond(&mut stream, "403 Forbidden", "text/plain", "cross-origin requests are not allowed");
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => respond(&mut stream, "200 OK", "text/html", PAGE),
        ("POST", "/api/syllables") => {
            let target = param(&req.query, "target", 10.0) as usize;
            respond(&mut stream, "200 OK", "text/plain", &syllables::guess(&req.text(), target))
        }
        ("POST", "/api/solve") => {
            let q = |name, default| param(&req.query, name, default);
            let found = api::solve(&req.text(), q("n", 1.0) as u64, q("seed", 1.0) as u64, q("whole", 0.0) != 0.0);
            respond(&mut stream, "200 OK", "application/json", &found)
        }
        ("POST", "/api/draw") => {
            let q = |name, default| param(&req.query, name, default);
            let drawn = api::draw(&req.text(), q("whole", 0.0) != 0.0, q("fit", 0.0) != 0.0, q("scale", 1.0), q("w", 15.0), q("h", 15.0));
            respond(&mut stream, "200 OK", "application/json", &drawn)
        }
        ("POST", "/api/stl") => {
            let q = |name, default| param(&req.query, name, default);
            match api::stl(&req.text(), q("whole", 0.0) != 0.0, q("fit", 0.0) != 0.0, q("scale", 1.0), q("w", 15.0), q("h", 15.0)) {
                Ok(file) => respond(&mut stream, "200 OK", "model/stl", &file),
                Err(e) => respond(&mut stream, "200 OK", "application/json", &error(&e)),
            }
        }
        ("POST", "/api/font") => respond(&mut stream, "200 OK", "application/json", &api::set_font(req.body)),
        ("GET", "/api/poems") => respond(&mut stream, "200 OK", "application/json", &api::poems()),
        ("POST", "/api/count") => respond(&mut stream, "200 OK", "application/json", &start_count(server, &req.text())),
        ("GET", "/api/count") => respond(&mut stream, "200 OK", "application/json", &count_status(server)),
        ("POST", "/api/cancel") => {
            for s in &server.job.lock().unwrap().stanzas {
                s.progress.cancel.store(true, Ordering::Relaxed);
            }
            respond(&mut stream, "200 OK", "application/json", "{}")
        }
        _ => respond(&mut stream, "404 Not Found", "text/plain", "not found"),
    }
}

// Starts counting every stanza of a poem in the background, unless a count is already running.
fn start_count(server: &Arc<Server>, body: &str) -> String {
    let stanzas = match api::stanzas(body) {
        Ok(s) => s,
        Err(e) => return error(&e),
    };
    let mut problems = Vec::new();
    for stanza in &stanzas {
        match Problem::for_stanza(stanza, None) {
            Ok(p) => problems.push(p),
            Err(e) => return error(&e),
        }
    }
    let mut job = server.job.lock().unwrap();
    if job.running {
        return error("a count is already running; cancel it first");
    }
    *job = CountJob {
        running: true,
        stanzas: problems
            .iter()
            .enumerate()
            .map(|(i, p)| StanzaCount { label: format!("stanza {} ({}x{})", i + 1, p.rows, p.cols), progress: Arc::new(Progress::default()), count: None, seconds: 0.0 })
            .collect(),
        error: None,
    };
    let server = server.clone();
    std::thread::spawn(move || {
        for (i, p) in problems.iter().enumerate() {
            let start = Instant::now();
            let progress = server.job.lock().unwrap().stanzas[i].progress.clone();
            let options = CountOptions { threads: server.threads, memory_mb: server.memory_mb, memo_left: 5, checkpoint: None, progress: Some(progress) };
            let result = p.count(&options);
            let mut job = server.job.lock().unwrap();
            job.stanzas[i].seconds = start.elapsed().as_secs_f64();
            match result {
                Ok(n) => job.stanzas[i].count = Some(n),
                Err(e) => {
                    job.error = Some(e);
                    break;
                }
            }
        }
        server.job.lock().unwrap().running = false;
    });
    "{}".into()
}

// Reports the running or latest count as JSON.
fn count_status(server: &Server) -> String {
    let job = server.job.lock().unwrap();
    let stanzas: Vec<String> = job
        .stanzas
        .iter()
        .map(|s| {
            format!(
                "{{\"label\":{},\"done\":{},\"total\":{},\"tilings\":{},\"count\":{},\"seconds\":{:.1}}}",
                json(&s.label),
                s.progress.done.load(Ordering::Relaxed),
                s.progress.total.load(Ordering::Relaxed),
                s.progress.tilings.load(Ordering::Relaxed),
                s.count.map_or("null".into(), |n| n.to_string()),
                s.seconds
            )
        })
        .collect();
    format!("{{\"running\":{},\"stanzas\":[{}],\"error\":{}}}", job.running, stanzas.join(","), job.error.as_deref().map_or("null".into(), json))
}
