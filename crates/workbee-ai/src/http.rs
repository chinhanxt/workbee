//! Máy khách HTTP/1.1 tối giản cho máy chủ AI cục bộ (`127.0.0.1`): gửi JSON, đọc trả lời thường hoặc
//! luồng SSE (`stream: true`), giải mã `Transfer-Encoding: chunked`. WHY tự viết: chỉ nói chuyện với
//! localhost qua HTTP thường, không cần TLS hay thư viện mạng lớn.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use workbee_office::error::{OfficeError, Result};

fn invalid(message: impl Into<String>) -> OfficeError {
    OfficeError::Invalid(message.into())
}

/// Thân trả lời: đọc theo chunked hoặc tới hết kết nối.
struct Body<R: BufRead> {
    inner: R,
    chunked: bool,
    /// Byte còn lại của chunk hiện tại.
    left: usize,
    done: bool,
}

impl<R: BufRead> Read for Body<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.done {
            return Ok(0);
        }
        if !self.chunked {
            return self.inner.read(buf);
        }
        if self.left == 0 {
            let mut line = String::new();
            self.inner.read_line(&mut line)?;
            if line.trim().is_empty() {
                // Dòng trống sau chunk trước.
                line.clear();
                self.inner.read_line(&mut line)?;
            }
            let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or("0"), 16)
                .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "chunk hỏng"))?;
            if size == 0 {
                self.done = true;
                return Ok(0);
            }
            self.left = size;
        }
        let want = buf.len().min(self.left);
        let n = self.inner.read(&mut buf[..want])?;
        if n == 0 {
            self.done = true;
        }
        self.left -= n;
        Ok(n)
    }
}

/// Trả lời đã đọc phần đầu; thân đọc dần.
pub struct Response {
    pub status: u16,
    body: BufReader<Body<BufReader<TcpStream>>>,
}

impl Response {
    pub fn text(mut self) -> Result<String> {
        let mut text = String::new();
        self.body
            .read_to_string(&mut text)
            .map_err(|e| invalid(format!("Máy chủ AI trả lời dở dang: {e}")))?;
        Ok(text)
    }

    /// Đọc từng dòng (cho luồng SSE). `f` trả `false` để dừng sớm (đóng kết nối = máy chủ dừng sinh chữ).
    pub fn lines(mut self, mut f: impl FnMut(&str) -> Result<bool>) -> Result<()> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = self
                .body
                .read_line(&mut line)
                .map_err(|e| invalid(format!("Mất kết nối với máy chủ AI: {e}")))?;
            if n == 0 || !f(line.trim_end())? {
                return Ok(());
            }
        }
    }
}

/// Gửi `method path` kèm JSON tới `127.0.0.1:port`.
pub fn request(port: u16, method: &str, path: &str, body: Option<&str>, timeout: Duration) -> Result<Response> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|e| invalid(format!("Không kết nối được máy chủ AI: {e}")))?;
    stream.set_read_timeout(Some(timeout)).ok();
    stream.set_write_timeout(Some(Duration::from_secs(60))).ok();
    let payload = body.unwrap_or("");
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept: */*\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        payload.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(payload.as_bytes()))
        .map_err(|e| invalid(format!("Không gửi được yêu cầu tới máy chủ AI: {e}")))?;
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .map_err(|e| invalid(format!("Máy chủ AI không trả lời: {e}")))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| invalid("Máy chủ AI trả lời sai định dạng."))?;
    let mut chunked = false;
    loop {
        let mut header = String::new();
        reader
            .read_line(&mut header)
            .map_err(|e| invalid(format!("Máy chủ AI trả lời dở dang: {e}")))?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("transfer-encoding") && value.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
        }
    }
    Ok(Response {
        status,
        body: BufReader::new(Body {
            inner: reader,
            chunked,
            left: 0,
            done: false,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn serve_once(reply: &'static [u8]) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = socket.read(&mut buf);
            socket.write_all(reply).unwrap();
        });
        port
    }

    #[test]
    fn reads_chunked_stream_line_by_line() {
        let port = serve_once(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n8\r\ndata: a\n\r\n9\r\ndata: bc\n\r\n0\r\n\r\n",
        );
        let response = request(port, "POST", "/x", Some("{}"), Duration::from_secs(5)).unwrap();
        assert_eq!(response.status, 200);
        let mut lines = Vec::new();
        response
            .lines(|l| {
                lines.push(l.to_string());
                Ok(true)
            })
            .unwrap();
        assert_eq!(lines, ["data: a", "data: bc"]);
    }

    #[test]
    fn reads_plain_body() {
        let port = serve_once(b"HTTP/1.1 503 Busy\r\nContent-Length: 4\r\n\r\nwait");
        let response = request(port, "GET", "/health", None, Duration::from_secs(5)).unwrap();
        assert_eq!(response.status, 503);
        assert_eq!(response.text().unwrap(), "wait");
    }
}
