//! Local preview only. Nothing here signs in to a provider or stores credentials.
use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

pub(super) struct Approval {
    pub url: String,
    pub code: String,
    pub expires: Instant,
    pub approved: Receiver<()>,
    cancel: mpsc::Sender<()>,
}

impl Drop for Approval {
    fn drop(&mut self) {
        let _ = self.cancel.send(());
    }
}

impl Approval {
    pub fn start(name: &'static str) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let host = listener.local_addr()?.to_string();
        let path = format!("/approve/{:032x}", rand::random::<u128>());
        let url = format!("http://{host}{path}");
        let code = format!(
            "{:04}-{:04}",
            rand::random::<u32>() % 10000,
            rand::random::<u32>() % 10000
        );
        let expected = format!("code={code}");
        let expires = Instant::now() + Duration::from_secs(300);
        let (done, approved) = mpsc::channel();
        let (cancel, stop) = mpsc::channel();
        thread::Builder::new()
            .name("quel-approval".into())
            .spawn(move || {
                while Instant::now() < expires && stop.try_recv().is_err() {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            if handle(&mut stream, &host, &path, &expected, name).unwrap_or(false) {
                                if Instant::now() < expires {
                                    let _ = done.send(());
                                }
                                return;
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            if stop.recv_timeout(Duration::from_millis(80)).is_ok() {
                                return;
                            }
                        }
                        Err(_) => return,
                    }
                }
            })?;
        Ok(Self {
            url,
            code,
            expires,
            approved,
            cancel,
        })
    }
}

fn handle(
    stream: &mut TcpStream,
    host: &str,
    path: &str,
    expected: &str,
    name: &str,
) -> io::Result<bool> {
    stream.set_nonblocking(false)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut buf = [0; 8192];
    let mut used = 0;
    let (status, content, ok) = loop {
        let Some(timeout) = deadline.checked_duration_since(Instant::now()) else {
            return Ok(false);
        };
        stream.set_read_timeout(Some(timeout))?;
        let n = stream.read(&mut buf[used..])?;
        if n == 0 {
            return Ok(false);
        }
        used += n;
        let mut headers = [httparse::EMPTY_HEADER; 48];
        let mut req = httparse::Request::new(&mut headers);
        let offset = match req.parse(&buf[..used]) {
            Ok(httparse::Status::Complete(k)) => k,
            Ok(httparse::Status::Partial) => continue,
            Err(_) => return Ok(false),
        };
        let header = |key: &str| {
            req.headers
                .iter()
                .find(|h| h.name.eq_ignore_ascii_case(key))
                .and_then(|h| std::str::from_utf8(h.value).ok())
        };
        if req.path != Some(path) || header("Host") != Some(host) {
            break ("404 Not Found", "This link is unavailable.", false);
        }
        match req.method {
            Some("GET") => break ("200 OK", "", false),
            Some("POST") if header("Origin") == Some(format!("http://{host}").as_str()) => {
                let Some(len) = header("Content-Length")
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|&n| n <= 64)
                else {
                    return Ok(false);
                };
                if used < offset + len {
                    continue;
                }
                if &buf[offset..offset + len] == expected.as_bytes() {
                    break ("200 OK", "Approved", true);
                }
                break (
                    "400 Bad Request",
                    "That code didn’t match. Try the code in Quel.",
                    false,
                );
            }
            _ => break ("403 Forbidden", "Request denied.", false),
        }
    };
    let page = if ok {
        format!("<h1>{name} demo approved</h1><p>Return to Quel. You can close this tab.</p>")
    } else if status.starts_with("200") || status.starts_with("400") {
        format!(
            r#"<h1>Connect {name}</h1><p>Enter the code shown in Quel. This local demo does not access your account.</p>
        <form method="post" autocomplete="off"><label for="code">One-time code</label>
        <input id="code" name="code" required autofocus maxlength="9" pattern="[0-9]{{4}}-[0-9]{{4}}" placeholder="0000-0000">
        <div role="alert">{content}</div><button>Approve demo connection</button></form>"#
        )
    } else {
        content.to_owned()
    };
    let body = include_str!("approval.html").replace("{{body}}", &page);
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'\r\nReferrer-Policy: same-origin\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    Ok(ok)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(session: &Approval, code: Option<&str>) -> String {
        let (host, path) = session
            .url
            .strip_prefix("http://")
            .unwrap()
            .split_once('/')
            .unwrap();
        let mut socket = TcpStream::connect(host).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        if let Some(code) = code {
            let body = format!("code={code}");
            write!(socket,"POST /{path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        } else {
            write!(socket, "GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        }
        let mut response = String::new();
        socket.read_to_string(&mut response).unwrap();
        response
    }

    #[test]
    fn browser_approval_requires_the_displayed_code() {
        let session = Approval::start("GitHub").unwrap();
        let form = request(&session, None);
        assert!(form.contains("Connect GitHub"));
        assert!(!form.contains(&session.code));
        assert!(request(&session, Some("incorrect")).contains("400 Bad Request"));
        assert!(session.approved.try_recv().is_err());
        assert!(request(&session, Some(&session.code)).contains("GitHub demo approved"));
        session
            .approved
            .recv_timeout(Duration::from_secs(1))
            .unwrap();
    }
}

#[cfg(test)]
impl Approval {
    pub(super) fn sample() -> Self {
        let (cancel, _) = mpsc::channel();
        let (_, approved) = mpsc::channel();
        Self {
            url: "http://127.0.0.1:12345/approve/sample".into(),
            code: "1234-5678".into(),
            expires: Instant::now() + Duration::from_secs(204),
            approved,
            cancel,
        }
    }
}
