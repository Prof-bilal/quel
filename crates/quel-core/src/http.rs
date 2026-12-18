use std::sync::LazyLock;
use std::time::Duration;

/// Process-wide shared `reqwest::Client` with connection pooling and TLS session reuse.
/// Callers apply per-request `.timeout(...)` rather than constructing a new client per call.
static SHARED_HTTP_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .pool_idle_timeout(Duration::from_secs(90))
        .build()
        .expect("shared reqwest client")
});

/// Return a reference to the process-wide shared `reqwest::Client`.
pub fn shared_http_client() -> &'static reqwest::Client {
    &SHARED_HTTP_CLIENT
}

/// Send an HTTP request with up to 2 short exponential-backoff retries on transient
/// `429 Too Many Requests`, `502 Bad Gateway`, and `503 Service Unavailable` responses.
pub async fn send_with_transient_retry(
    build_req: impl Fn() -> reqwest::RequestBuilder,
) -> Result<reqwest::Response, reqwest::Error> {
    const BACKOFF_MS: [u64; 2] = [250, 750];
    let mut attempt = 0usize;
    loop {
        let resp = build_req().send().await?;
        let code = resp.status().as_u16();
        if matches!(code, 429 | 502 | 503) && attempt < BACKOFF_MS.len() {
            tokio::time::sleep(Duration::from_millis(BACKOFF_MS[attempt])).await;
            attempt += 1;
            continue;
        }
        return Ok(resp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn shared_client_returns_same_singleton_instance() {
        let a = shared_http_client() as *const reqwest::Client;
        let b = shared_http_client() as *const reqwest::Client;
        assert_eq!(a, b);
    }

    #[tokio::test]
    async fn transient_retry_recovers_from_503_and_429() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_srv = hits.clone();
        let server = tokio::spawn(async move {
            for status_line in [
                "HTTP/1.1 503 Service Unavailable",
                "HTTP/1.1 429 Too Many Requests",
                "HTTP/1.1 200 OK",
            ] {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 1024];
                let _ = sock.read(&mut buf).await;
                hits_srv.fetch_add(1, Ordering::SeqCst);
                let resp = format!(
                    "{status_line}\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let url = format!("http://{addr}/ping");
        let resp = send_with_transient_retry(|| {
            shared_http_client()
                .get(&url)
                .timeout(Duration::from_secs(5))
        })
        .await
        .unwrap();
        server.await.unwrap();

        assert_eq!(resp.status().as_u16(), 200);
        assert_eq!(hits.load(Ordering::SeqCst), 3);
    }
}
