use crate::mcp::{Registry, protocol::respond};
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
                    if let Some(reply) = respond(tools, &line) {
                        let mut out = io::stdout().lock();
                        let _ = writeln!(out, "{reply}").and_then(|()| out.flush());
                    }
                }
            });
        }
        // Drop the sender before the scope joins the workers, including on read errors.
        let sender = send;
        let mut input = io::stdin().lock();
        const MAX_LINE: u64 = 1024 * 1024;
        loop {
            let mut line = Vec::new();
            let size = input
                .by_ref()
                .take(MAX_LINE + 1)
                .read_until(b'\n', &mut line)?;
            if size == 0 {
                break;
            }
            if size as u64 > MAX_LINE {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "MCP message exceeds 1 MiB",
                ));
            }
            if !line.trim_ascii().is_empty() {
                sender.send(line).map_err(|_| io::ErrorKind::BrokenPipe)?;
            }
        }
        Ok(())
    })
}
