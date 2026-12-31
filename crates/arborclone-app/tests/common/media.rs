//! What Windows is set to, as a page sees it: "Animation effects" off, or a
//! contrast theme. Asked of the browser behind the app over WebDriver, for
//! this session only; nothing of Windows itself is changed.

use std::io::{Read, Write};

/// `features`: such as `("prefers-reduced-motion", "reduce")`; none puts the
/// page back to what Windows is really set to.
pub fn emulate(port: u16, session: &str, features: &[(&str, &str)]) {
    let features: Vec<_> = features
        .iter()
        .map(|(name, value)| serde_json::json!({ "name": name, "value": value }))
        .collect();
    let body =
        serde_json::json!({ "cmd": "Emulation.setEmulatedMedia", "params": { "features": features } }).to_string();
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(20))).unwrap();
    write!(
        s,
        "POST /session/{session}/ms/cdp/execute HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    s.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
}
