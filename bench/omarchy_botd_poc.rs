use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::time::{Duration, Instant};

struct BotActor {
    id: u32,
    name: String,
    state: &'static str,
    tokens_used: u64,
    token_budget: u64,
}

fn main() {
    let start = Instant::now();
    let sock_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/omarchy-bot-poc.sock".to_string());
    let idle_secs: u64 = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);

    let _ = std::fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path).expect("bind uds");
    listener
        .set_nonblocking(true)
        .expect("set_nonblocking");

    // Simulate 10 specialist bot actors in-process
    let mut actors: Vec<BotActor> = (0..10)
        .map(|i| BotActor {
            id: i,
            name: format!("bot-{}", i),
            state: "idle",
            tokens_used: 0,
            token_budget: 50_000,
        })
        .collect();

    let ready_us = start.elapsed().as_micros();
    println!("READY_US={}", ready_us);
    println!("PID={}", std::process::id());
    let _ = std::io::stdout().flush();

    let mut last_activity = Instant::now();
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                last_activity = Instant::now();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) > 0 {
                    let cmd = line.trim();
                    if cmd == "ping" {
                        let resp = format!(
                            "{{\"ok\":true,\"actors\":{},\"ready_us\":{}}}\n",
                            actors.len(),
                            ready_us
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    } else if cmd == "status" {
                        actors[0].state = "active";
                        actors[0].tokens_used += 120;
                        let resp = format!(
                            "{{\"ok\":true,\"bot\":\"{}\",\"state\":\"{}\",\"tokens\":{}/{}}}\n",
                            actors[0].name, actors[0].state, actors[0].tokens_used, actors[0].token_budget
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    } else if cmd == "quit" {
                        let _ = stream.write_all(b"{\"ok\":true,\"bye\":true}\n");
                        break;
                    }
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if last_activity.elapsed() >= Duration::from_secs(idle_secs) {
                    // Self-hibernate to 0 MB RAM on idle!
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => break,
        }
    }
    let _ = std::fs::remove_file(&sock_path);
}
