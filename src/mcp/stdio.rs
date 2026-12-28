use crate::mcp::{Registry, protocol};
use std::io::{self, BufRead, Read, Write};

/// Bound concurrent work and apply backpressure when every worker is busy.
pub fn serve_stdio(tools: &Registry<impl Sync>) -> io::Result<()> {
    use std::sync::{Mutex, mpsc};
    const WORKERS: usize = 8;
    let (send, rx) = mpsc::sync_channel::<Vec<u8>>(WORKERS);
    let receive = Mutex::new(rx);
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                loop {
                    let next = receive.lock().unwrap().recv();
                    let Ok(line) = next else { break };
                    if let Some(reply) = protocol::respond(tools, &line) {
                        write_reply(&reply);
                    }
                }
            });
        }
        // Drop the sender before the scope joins the workers, including on read errors.
        let sender = send;
        let mut input = io::stdin().lock();
        const MAX_PAYLOAD: u64 = 1024 * 1024;
        loop {
            let mut line = Vec::new();
            let size = input
                .by_ref()
                .take(MAX_PAYLOAD + 2)
                .read_until(b'\n', &mut line)?;
            if size == 0 {
                break;
            }
            // Charge neither LF nor CRLF against the JSON payload limit.
            let payload = line
                .strip_suffix(b"\r\n")
                .or_else(|| line.strip_suffix(b"\n"));
            if payload.unwrap_or(&line).len() as u64 > MAX_PAYLOAD {
                if payload.is_none() {
                    input.skip_until(b'\n')?;
                }
                write_reply(&protocol::message_too_large().to_string());
                continue;
            }
            if !line.trim_ascii().is_empty() {
                sender.send(line).map_err(|_| io::ErrorKind::BrokenPipe)?;
            }
        }
        Ok(())
    })
}

fn write_reply(reply: &str) {
    let mut out = io::stdout().lock();
    // The stdin reader can still be blocked after the client closes its reply pipe.
    if writeln!(out, "{reply}").and_then(|()| out.flush()).is_err() {
        std::process::exit(1);
    }
}
