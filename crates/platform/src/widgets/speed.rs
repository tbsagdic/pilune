//! Speed of the internet connection, measured against one server. Runs only when asked for.

use crate::http::{Redirects, Session, stream_checked};
use pilune_core::msg::{Emit, Event};
use pilune_core::widget::Data as WidgetData;
use pilune_core::widget::machine::{Data, speed::{News, Stage}};
use pilune_core::tf;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::thread;
use std::time::{Duration, Instant};

const SERVER: &str = "https://speed.cloudflare.com";
/// Each way ends after this long, or after this many bytes.
const LONGEST: Duration = Duration::from_secs(8);
const MOST: u64 = 100_000_000;
/// The first moments only show how fast the connection wakes up.
const WARM_UP: Duration = Duration::from_millis(1_000);
/// Connections at the same time. One alone often stays below what the line can do.
const LANES: usize = 4;
const LOOK: Duration = Duration::from_millis(250);

/// Dropping it ends the test.
pub(super) struct Test(Arc<AtomicBool>);

impl Drop for Test {
    fn drop(&mut self) { self.0.store(true, Relaxed); }
}

pub(super) fn start(emit: Emit) -> Test {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    crate::worker::aside(move || {
        let say = |news| if !flag.load(Relaxed) { emit(Event::Widget(WidgetData::Machine(Data::Speed(news)))); };
        say(match run(SERVER, LONGEST, MOST, &flag, &say) {
            Ok(news) => news,
            Err(why) => News::Failed(why),
        });
    });
    Test(stop)
}

fn run(server: &str, longest: Duration, most: u64, stop: &AtomicBool, say: &dyn Fn(News)) -> Result<News, String> {
    say(News::Live(Stage::Ping, 0));
    let ping = ping(server, stop)?;
    let down = measure(longest, most, stop, |speed| say(News::Live(Stage::Down, speed)), |halt, count| download(server, halt, count))?;
    let up = measure(longest, most, stop, |speed| say(News::Live(Stage::Up, speed)), |halt, count| upload(server, halt, count))?;
    Ok(News::Done { ping, down, up })
}

fn unreachable(server: &str) -> String {
    let host = server.split("://").nth(1).unwrap_or(server);
    tf!("Không kết nối được tới {host}", "Cannot reach {host}")
}

/// The quickest of several empty answers. The first one also opens the connection, so it does not count.
fn ping(server: &str, stop: &AtomicBool) -> Result<u32, String> {
    let fail = |_| unreachable(server);
    let mut session = Session::open().map_err(fail)?;
    let url = format!("{server}/__down?bytes=0");
    let mut best = u32::MAX;
    for turn in 0..7 {
        if stop.load(Relaxed) { break; }
        let begun = Instant::now();
        let reply = stream_checked(&mut session, "GET", &url, &[], None, 1_024, Duration::from_secs(5), Redirects::Never, None, |_, _| Ok(())).map_err(fail)?;
        if reply.status != 200 { return Err(refused(reply.status)); }
        if turn > 0 { best = best.min(begun.elapsed().as_millis() as u32); }
    }
    Ok(best.max(1))
}

fn refused(status: u16) -> String {
    tf!("Máy chủ từ chối đo lúc này (mã {status})", "The server refused the test for now ({status})")
}

type Lane<'a> = &'a (dyn Fn(&AtomicBool, &AtomicU64) -> Result<(), String> + Sync);

/// Kilobits per second over all lanes, without the warm-up when the test lasted longer than that.
fn measure(
    longest: Duration, most: u64, stop: &AtomicBool, live: impl Fn(u32),
    lane: impl Fn(&AtomicBool, &AtomicU64) -> Result<(), String> + Sync,
) -> Result<u32, String> {
    let (halt, count) = (AtomicBool::new(false), AtomicU64::new(0));
    let lane: Lane = &lane;
    let begun = Instant::now();
    let speed = |bytes: u64, time: Duration| (bytes as f64 * 8. / 1_000. / time.as_secs_f64().max(0.001)).min(f64::from(u32::MAX)) as u32;
    thread::scope(|all| {
        let lanes: Vec<_> = (0..LANES).map(|_| all.spawn(|| lane(&halt, &count))).collect();
        let mut warm: Option<(u64, Duration)> = None;
        let result = loop {
            thread::sleep(LOOK);
            let (bytes, time) = (count.load(Relaxed), begun.elapsed());
            let now = warm.map_or_else(|| speed(bytes, time), |(from, at)| speed(bytes - from, time - at));
            if stop.load(Relaxed) || time >= longest || bytes >= most || lanes.iter().all(|l| l.is_finished()) { break now; }
            live(now);
            if warm.is_none() && time >= WARM_UP { warm = Some((bytes, time)); }
        };
        halt.store(true, Relaxed);
        // One lane that got through is enough. The reason of the first counts when none did.
        let ends: Vec<_> = lanes.into_iter().map(|l| l.join().unwrap_or_else(|_| Err(String::new()))).collect();
        match ends.into_iter().collect::<Result<Vec<_>, _>>() {
            Err(why) if count.load(Relaxed) == 0 => Err(why),
            _ => Ok(result),
        }
    })
}

fn send(session: &mut Session, server: &str, halt: &AtomicBool, body: Option<&[u8]>, path: &str, count: &AtomicU64) -> Result<(), String> {
    let method = if body.is_some() { "POST" } else { "GET" };
    let reply = stream_checked(session, method, &format!("{server}{path}"), &[], body, usize::MAX, Duration::from_secs(12), Redirects::Never, None, |status, bytes| {
        if halt.load(Relaxed) { return Err(io::ErrorKind::Interrupted.into()); }
        if status == 200 && body.is_none() { count.fetch_add(bytes.len() as u64, Relaxed); }
        Ok(())
    });
    match reply {
        Ok(reply) if reply.status == 200 => Ok(()),
        Ok(reply) => Err(refused(reply.status)),
        Err(_) if halt.load(Relaxed) => Ok(()),
        Err(_) => Err(unreachable(server)),
    }
}

fn download(server: &str, halt: &AtomicBool, count: &AtomicU64) -> Result<(), String> {
    let mut session = Session::open().map_err(|_| unreachable(server))?.discarding();
    while !halt.load(Relaxed) {
        send(&mut session, server, halt, None, "/__down?bytes=25000000", count)?;
    }
    Ok(())
}

/// Sends small pieces first and larger ones once the line proves quick, so that slow lines still show progress.
fn upload(server: &str, halt: &AtomicBool, count: &AtomicU64) -> Result<(), String> {
    let mut session = Session::open().map_err(|_| unreachable(server))?;
    let mut piece = vec![b'0'; 64 * 1024];
    while !halt.load(Relaxed) {
        let begun = Instant::now();
        send(&mut session, server, halt, Some(&piece), "/__up", count)?;
        count.fetch_add(piece.len() as u64, Relaxed);
        if begun.elapsed() < LOOK && piece.len() < 4 * 1024 * 1024 { piece.resize(piece.len() * 2, b'0'); }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    /// Answers like the real server, on this PC only.
    fn serve(refuse: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                thread::spawn(move || {
                    let mut out = stream.try_clone().unwrap();
                    let mut input = BufReader::new(stream);
                    loop {
                        let (mut first, mut length) = (String::new(), 0);
                        if input.read_line(&mut first).unwrap_or(0) == 0 { return; }
                        loop {
                            let mut line = String::new();
                            if input.read_line(&mut line).unwrap_or(0) < 3 { break; }
                            if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") { length = n.trim().parse().unwrap(); }
                        }
                        if io::copy(&mut (&mut input).take(length), &mut io::sink()).is_err() { return; }
                        let size = first.split("bytes=").nth(1).and_then(|s| s.split(' ').next()).map_or(0, |n| n.parse::<usize>().unwrap());
                        let status = if refuse { "429 Too Many Requests" } else { "200 OK" };
                        let size = if refuse { 0 } else { size };
                        if write!(out, "HTTP/1.1 {status}\r\nContent-Length: {size}\r\n\r\n").is_err() { return; }
                        let block = [0u8; 65_536];
                        let mut left = size;
                        while left > 0 {
                            let n = left.min(block.len());
                            if out.write_all(&block[..n]).is_err() { return; }
                            left -= n;
                        }
                    }
                });
            }
        });
        server
    }

    #[test]
    fn both_ways_are_measured_and_reported_while_they_run() {
        let heard = Mutex::new(vec![]);
        let say = |news| heard.lock().unwrap().push(news);
        let done = run(&serve(false), Duration::from_millis(900), u64::MAX, &AtomicBool::new(false), &say).unwrap();
        let News::Done { ping, down, up } = done else { panic!("{done:?}") };
        assert!(ping < 200 && down > 1_000 && up > 1_000, "{ping} {down} {up}");
        let heard = heard.into_inner().unwrap();
        for stage in [Stage::Ping, Stage::Down, Stage::Up] {
            assert!(heard.iter().any(|n| matches!(n, News::Live(s, _) if *s == stage)), "{stage:?}");
        }
    }

    #[test]
    fn it_stops_early_and_says_why_it_failed() {
        let server = serve(false);
        let (stop, count) = (AtomicBool::new(false), AtomicU64::new(0));
        let begun = Instant::now();
        measure(Duration::from_secs(30), 5_000_000, &stop, |_| (), |halt, n| {
            let end = download(&server, halt, n);
            count.fetch_add(n.load(Relaxed), Relaxed);
            end
        }).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(10), "the amount of data ends it too");
        stop.store(true, Relaxed);
        let begun = Instant::now();
        measure(Duration::from_secs(30), u64::MAX, &stop, |_| (), |halt, n| upload(&server, halt, n)).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(5));
        let quiet = |_| ();
        assert!(run(&serve(true), LONGEST, MOST, &AtomicBool::new(false), &quiet).unwrap_err().contains("429"));
        // Nothing listens on this port.
        let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(run(&format!("http://{gone}"), LONGEST, MOST, &AtomicBool::new(false), &quiet).is_err());
    }
}
