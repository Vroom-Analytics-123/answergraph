//! A local HTTP/1.1 fixture server for the story 2.1 retriever contracts.
//!
//! It is deliberately tiny: one request per connection, exact path routes and no
//! redirect following, so the retriever's own guard logic is what the tests exercise.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub struct Route {
    pub path: String,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub chunk_delay: Option<Duration>,
}

impl Route {
    pub fn ok(path: impl Into<String>, content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            path: path.into(),
            status: 200,
            headers: vec![("Content-Type".into(), content_type.into())],
            body: body.into(),
            chunk_delay: None,
        }
    }

    pub fn redirect(path: impl Into<String>, location: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            status: 302,
            headers: vec![("Location".into(), location.into())],
            body: Vec::new(),
            chunk_delay: None,
        }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn slow(mut self, delay: Duration) -> Self {
        self.chunk_delay = Some(delay);
        self
    }
}

pub struct FixtureServer {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FixtureServer {
    pub fn start(routes: Vec<Route>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("fixture listener");
        listener
            .set_nonblocking(true)
            .expect("nonblocking listener");
        let addr = listener.local_addr().expect("fixture address");
        let routes = Arc::new(routes);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let (ready, started) = std::sync::mpsc::channel();
        let thread = thread::spawn(move || {
            let _ = ready.send(());
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let routes = routes.clone();
                        // A handler that blocks on a client must not delay fixture shutdown.
                        thread::spawn(move || {
                            let _ = handle_connection(stream, &routes);
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        started
            .recv_timeout(Duration::from_secs(2))
            .expect("fixture server started");
        Self {
            addr,
            stop,
            thread: Some(thread),
        }
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn handle_connection(mut stream: TcpStream, routes: &[Route]) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .split('?')
        .next()
        .unwrap_or("/")
        .to_string();
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header == "\r\n" {
            break;
        }
    }

    let route = routes.iter().find(|route| route.path == path);
    let (status, headers, body) = match route {
        Some(route) => (route.status, route.headers.clone(), route.body.clone()),
        None => (
            404,
            vec![("Content-Type".to_string(), "text/plain".to_string())],
            b"not found".to_vec(),
        ),
    };

    write!(stream, "HTTP/1.1 {} {}\r\n", status, reason(status))?;
    for (name, value) in &headers {
        write!(stream, "{name}: {value}\r\n")?;
    }
    write!(
        stream,
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    if let Some(delay) = route.and_then(|route| route.chunk_delay) {
        for chunk in body.chunks(16 * 1024) {
            thread::sleep(delay);
            if stream.write_all(chunk).is_err() {
                break;
            }
            let _ = stream.flush();
        }
    } else {
        let _ = stream.write_all(&body);
    }
    let _ = stream.flush();
    Ok(())
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        302 => "Found",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Status",
    }
}
