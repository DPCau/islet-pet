//! Bounded loopback client for the structured interaction protocol.
use islet_core::{InteractionAnswer, InteractionRequest};
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

pub fn cancel(id: &str) {
    if let Ok((port, token)) = crate::runtime() {
        Client { port, token }.cancel(&format!("/v1/interactions/{id}"));
    }
}

pub fn probe() -> bool {
    let Ok((port, token)) = crate::runtime() else {
        return false;
    };
    let client = Client { port, token };
    matches!(client.call("GET", "/v1/hook-check", None, Duration::from_millis(1200)),
        Ok((200, Some(body))) if body["ok"] == true && body["protocol"] == islet_core::PROTOCOL_VERSION)
}

pub enum Delivery {
    Unavailable,
    Delivered,
    Failed,
}

pub fn deliver(
    request: &InteractionRequest,
    source: &str,
    active: impl Fn() -> bool,
    encode: impl FnOnce(&InteractionAnswer) -> Option<Value>,
    send: impl FnOnce(&Value) -> io::Result<()>,
) -> Delivery {
    let Ok((port, token)) = crate::runtime() else {
        return Delivery::Unavailable;
    };
    let client = Client { port, token };
    let base = format!("/v1/interactions/{}", request.id);
    let deadline = Instant::now() + Duration::from_millis(request.expires_in_ms.unwrap_or(55_000));
    let body = serde_json::to_value(request).expect("interaction is serializable");
    if !active() {
        return Delivery::Failed;
    }
    let created = client.call(
        "POST",
        &format!("/v1/interactions?source={source}"),
        Some(body),
        Duration::from_millis(1500),
    );
    match created {
        Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
            return Delivery::Unavailable
        }
        // A duplicate is owned by another caller. Never cancel its record.
        Ok((200 | 409, _)) => return Delivery::Failed,
        Ok((status, _)) if (400..500).contains(&status) => return Delivery::Unavailable,
        Ok((202, Some(body)))
            if body["ok"] == true
                && body["interaction"]["state"] == "pending"
                && body["interaction"]["id"] == request.id
                && body["interaction"]["sessionId"] == request.session_id
                && body["interaction"]["host"] == request.host.as_str()
                && body["interaction"]["kind"] == json!(request.kind) => {}
        _ => {
            // A lost POST response may still have created an interaction.
            client.cancel(&base);
            return Delivery::Failed;
        }
    }
    let answer = loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if !active() || remaining.is_zero() {
            break None;
        }
        let wait_ms = remaining.as_millis().clamp(1, 17_000);
        let path = format!("{base}/wait?waitMs={wait_ms}&source={source}");
        match client.call(
            "GET",
            &path,
            None,
            Duration::from_millis(wait_ms as u64 + 1250),
        ) {
            Ok((200, Some(body))) if body["id"] == request.id && body["ok"] == true => {
                match body["status"].as_str() {
                    Some("pending") => continue,
                    Some("answered") => {
                        break serde_json::from_value::<InteractionAnswer>(body["answer"].clone())
                            .ok();
                    }
                    _ => break None,
                }
            }
            _ => break None,
        }
    };
    if deadline <= Instant::now() {
        client.cancel(&base);
        return Delivery::Failed;
    }
    let Some(answer) = answer else {
        client.cancel(&base);
        return Delivery::Failed;
    };
    let delivered = active() && encode(&answer).is_some_and(|reply| send(&reply).is_ok());
    let _ = client.call(
        "POST",
        &format!("{base}/ack"),
        Some(json!({"delivered": delivered})),
        Duration::from_millis(1000),
    );
    if delivered {
        Delivery::Delivered
    } else {
        Delivery::Failed
    }
}

struct Client {
    port: u16,
    token: String,
}

impl Client {
    fn cancel(&self, base: &str) {
        let _ = self.call(
            "POST",
            &format!("{base}/cancel"),
            None,
            Duration::from_millis(750),
        );
    }

    fn call(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        timeout: Duration,
    ) -> io::Result<(u16, Option<Value>)> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500))?;
        stream.set_write_timeout(Some(Duration::from_millis(500)))?;
        let body = body.map(|value| value.to_string()).unwrap_or_default();
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", self.token, body.len())?;
        let deadline = Instant::now() + timeout;
        let mut buf = Vec::new();
        let mut chunk = [0; 8192];
        let mut response = None;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            stream.set_read_timeout(Some(remaining))?;
            let count = stream.read(&mut chunk)?;
            if count == 0 || buf.len() + count > 512 * 1024 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            buf.extend_from_slice(&chunk[..count]);
            if response.is_none() {
                if let Some(end) = buf.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                    let headers = std::str::from_utf8(&buf[..end]).map_err(io::Error::other)?;
                    let mut lines = headers.split("\r\n");
                    let status = lines
                        .next()
                        .and_then(|line| crate::parse_status(line.as_bytes()))
                        .ok_or(io::ErrorKind::InvalidData)?;
                    let length = lines
                        .filter_map(|line| line.split_once(':'))
                        .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                        .filter(|length| *length <= 500 * 1024)
                        .ok_or(io::ErrorKind::InvalidData)?;
                    response = Some((status, end + 4, length));
                } else if buf.len() > 8192 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
            }
            if let Some((status, start, length)) = response {
                if let Some(body) = buf.get(start..start + length) {
                    return Ok((status, serde_json::from_slice(body).ok()));
                }
            }
        }
    }
}
