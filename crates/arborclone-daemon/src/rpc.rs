//! JSON-RPC 2.0 over a local stream: one JSON object per line.
//!
//! Unix: a socket in the state directory (mode 0600). Windows: a named pipe
//! `\\.\pipe\arborclone-<user>`. A long call may send notifications
//! (`{"jsonrpc":"2.0","method":"event","params":...}`) before its result,
//! e.g. the sign-in URL while a drive is being added.

use arborclone_core::{APP_ID, APP_NAME};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

/// A line from the server: either a notification or the response.
#[derive(Debug, Clone, Deserialize)]
pub struct ServerLine {
    #[serde(default)]
    pub id: Option<Value>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub params: Option<Value>,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<RpcError>,
}

/// Send one request and read lines until its response arrives; each
/// notification on the way is passed to `on_event`.
pub async fn call_on<S>(
    stream: S,
    method: &str,
    params: Value,
    on_event: &mut (dyn FnMut(&Value) + Send),
) -> anyhow::Result<Value>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (r, mut w) = tokio::io::split(stream);
    let req = Request {
        jsonrpc: "2.0".into(),
        id: Value::from(1),
        method: method.into(),
        params,
    };
    let mut line = serde_json::to_string(&req)?;
    line.push('\n');
    w.write_all(line.as_bytes()).await?;
    w.flush().await?;
    let mut lines = BufReader::new(r).lines();
    while let Some(l) = lines.next_line().await? {
        let msg: ServerLine = serde_json::from_str(&l)?;
        if msg.method.as_deref() == Some("event") {
            if let Some(p) = &msg.params {
                on_event(p);
            }
            continue;
        }
        if let Some(e) = msg.error {
            anyhow::bail!("{}", e.message);
        }
        return Ok(msg.result.unwrap_or(Value::Null));
    }
    anyhow::bail!("the {APP_NAME} service closed the connection")
}

pub fn default_pipe_name() -> String {
    pipe_name_for(arborclone_core::APP_ID)
}

/// The pipe a service named `app_id` listens on for this user (also the
/// previous name's, to ask it to stop: D-078).
pub fn pipe_name_for(app_id: &str) -> String {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "user".into());
    let user: String = user
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    format!(r"\\.\pipe\{app_id}-{user}")
}

/// The service does not answer at all (not started, or stopping). Its
/// text is for the CLI and logs; windows show [`NOT_RUNNING_TEXT`].
#[derive(Debug)]
pub struct NotRunning(pub String);

impl std::fmt::Display for NotRunning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{APP_NAME} is not running ({}). Start it with `{APP_ID}ctl daemon`.",
            self.0
        )
    }
}

impl std::error::Error for NotRunning {}

/// What a window says when the service does not answer (PLAN §6.4: no
/// pipe names, log paths or commands in the default UI).
pub const NOT_RUNNING_TEXT: &str = concat!(
    arborclone_core::app_name!(),
    "'s background service is not running right now. Try again in a moment."
);

/// Whether `e` is (or wraps) a [`NotRunning`].
pub fn is_not_running(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.downcast_ref::<NotRunning>().is_some())
}

/// Connect to the daemon at `addr` (socket path or pipe name) and call.
pub async fn call(
    addr: &str,
    method: &str,
    params: Value,
    on_event: &mut (dyn FnMut(&Value) + Send),
) -> anyhow::Result<Value> {
    crate::installed::check_socket(addr)?;
    #[cfg(unix)]
    {
        let s = tokio::net::UnixStream::connect(addr)
            .await
            .map_err(|e| anyhow::Error::new(NotRunning(format!("cannot reach {addr}: {e}"))))?;
        call_on(s, method, params, on_event).await
    }
    #[cfg(windows)]
    {
        use tokio::net::windows::named_pipe::ClientOptions;
        // ERROR_PIPE_BUSY (231): every instance is taken for a moment; retry.
        let mut tries = 0;
        let s = loop {
            match ClientOptions::new().open(addr) {
                Ok(s) => break s,
                Err(e) if e.raw_os_error() == Some(231) && tries < 50 => {
                    tries += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
                Err(e) => return Err(anyhow::Error::new(NotRunning(format!("cannot reach {addr}: {e}")))),
            }
        };
        call_on(s, method, params, on_event).await
    }
}
