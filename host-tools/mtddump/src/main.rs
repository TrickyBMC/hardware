//! mtddump: read a device/file (default /dev/mtd0) and stream it to a TCP listener,
//! printing bytes sent and an FNV-1a-64 hash so the receiver can verify end to end.
//!
//!   mtddump <host:port> [path]
use std::io::{Read, Write};
use std::net::TcpStream;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 2 {
        eprintln!("usage: mtddump <host:port> [path=/dev/mtd0]");
        std::process::exit(1);
    }
    let dst = &a[1];
    let path = a.get(2).map(|s| s.as_str()).unwrap_or("/dev/mtd0");
    let mut f = std::fs::File::open(path).unwrap_or_else(|e| {
        eprintln!("open {path}: {e}");
        std::process::exit(1)
    });
    let mut sock = TcpStream::connect(dst).unwrap_or_else(|e| {
        eprintln!("connect {dst}: {e}");
        std::process::exit(1)
    });
    let mut buf = vec![0u8; 65536];
    let mut total: u64 = 0;
    let mut hash: u64 = 0xcbf29ce484222325;
    loop {
        let n = match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                eprintln!("read at {total}: {e}");
                std::process::exit(2)
            }
        };
        if sock.write_all(&buf[..n]).is_err() {
            eprintln!("write to socket failed at {total}");
            std::process::exit(3)
        }
        for &b in &buf[..n] {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        total += n as u64;
    }
    let _ = sock.flush();
    drop(sock);
    println!("sent {total} bytes from {path}, fnv1a64={hash:016x}");
}
