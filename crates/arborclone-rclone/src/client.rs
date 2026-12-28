//! HTTP client for a running `rclone rcd`.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Map, Value};

use crate::api::RcloneApi;
use crate::error::{ErrorKind, RcloneError, Result};
use crate::types::*;

/// Where an rc server listens and the login it wants.
#[derive(Clone)]
pub struct Endpoint {
    /// e.g. `http://127.0.0.1:41234`
    pub url: String,
    pub user: String,
    pub pass: String,
}

impl std::fmt::Debug for Endpoint {
    // Never print the password.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Endpoint({} as {})", self.url, self.user)
    }
}

/// Typed rc client. Long-running calls are sent with `_async=true` and
/// followed through `job/status`, so no HTTP timeout ever cuts off a
/// multi-gigabyte transfer (see Nimbus issue #180 in PLAN.md §1.6).
pub struct RcClient {
    http: reqwest::Client,
    /// For the one request that goes to a service itself (see
    /// [`crate::drime`]); the user's proxy settings apply to it.
    outside: reqwest::Client,
    endpoint: Endpoint,
    group_seq: AtomicU64,
    /// Requests by cloud sign-in; see [`CallCount`].
    counts: std::sync::Mutex<std::collections::BTreeMap<String, CallCount>>,
    /// Upper bound on how long one synchronous rc request may take.
    pub request_timeout: Duration,
    /// How long a download may get nothing at all before it is stopped and
    /// asked for again ([`FIRST_BYTE`]).
    pub first_byte: Duration,
}

/// A download that got no byte for this long gets none any more (D-132):
/// the longest of 227 small downloads in the test machine's rounds took 1.8
/// seconds. Windows gives up on a file after 60 seconds without anything,
/// so all tries together have to end before that.
pub const FIRST_BYTE: Duration = Duration::from_secs(15);
pub const FIRST_BYTE_TRIES: usize = 3;

impl RcClient {
    pub fn new(endpoint: Endpoint) -> Self {
        let http = reqwest::Client::builder()
            // The rc server is on 127.0.0.1: never route it through a proxy.
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .build()
            .expect("building an HTTP client cannot fail with these options");
        let outside = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .https_only(true)
            .build()
            .expect("building an HTTP client cannot fail with these options");
        Self {
            http,
            outside,
            endpoint,
            group_seq: AtomicU64::new(0),
            counts: Default::default(),
            request_timeout: Duration::from_secs(120),
            first_byte: FIRST_BYTE,
        }
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// The cloud sign-ins a request names ("fs", "srcFs", "dstFs":
    /// `name:` or `name:path`; a local folder is not one).
    fn remotes_of(params: &Value) -> Vec<String> {
        let mut out = Vec::new();
        for key in ["fs", "srcFs", "dstFs"] {
            if let Some(v) = params.get(key).and_then(Value::as_str) {
                if let Some((name, _)) = v.split_once(':') {
                    // "C:\..." is a disk, not a sign-in.
                    if name.len() > 1 && !name.contains(['/', '\\']) && !out.iter().any(|o| o == name) {
                        out.push(name.to_string());
                    }
                }
            }
        }
        out
    }

    fn count(&self, remotes: &[String], f: impl Fn(&mut CallCount)) {
        let mut g = self.counts.lock().unwrap();
        for r in remotes {
            f(g.entry(r.clone()).or_default());
        }
    }

    fn count_answer(&self, remotes: &[String], e: &RcloneError) {
        match e.kind {
            ErrorKind::RateLimited => self.count(remotes, |c| c.told_to_slow_down += 1),
            ErrorKind::Refused => self.count(remotes, |c| c.refused += 1),
            _ => {}
        }
    }

    /// Requests so far, by cloud sign-in.
    pub fn counts(&self) -> std::collections::BTreeMap<String, CallCount> {
        self.counts.lock().unwrap().clone()
    }

    /// One synchronous rc call.
    pub async fn call(&self, path: &str, params: Value) -> Result<Value> {
        let remotes = if path.starts_with("job/") || path.starts_with("core/") {
            Vec::new()
        } else {
            Self::remotes_of(&params)
        };
        self.count(&remotes, |c| c.calls += 1);
        let r = self.call_uncounted(path, params).await;
        if let Err(e) = &r {
            self.count_answer(&remotes, e);
        }
        r
    }

    async fn call_uncounted(&self, path: &str, params: Value) -> Result<Value> {
        let url = format!("{}/{}", self.endpoint.url.trim_end_matches('/'), path);
        let resp = self
            .http
            .post(&url)
            .basic_auth(&self.endpoint.user, Some(&self.endpoint.pass))
            .timeout(self.request_timeout)
            .json(&params)
            .send()
            .await
            .map_err(|e| RcloneError::new(ErrorKind::Network, path, e.to_string()))?;
        let status = resp.status().as_u16();
        let text = resp
            .text()
            .await
            .map_err(|e| RcloneError::new(ErrorKind::Network, path, e.to_string()))?;
        if !(200..300).contains(&status) {
            let message = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
                .unwrap_or(text);
            return Err(RcloneError::from_response(path, status, &message));
        }
        if text.trim().is_empty() {
            return Ok(Value::Object(Map::new()));
        }
        serde_json::from_str(&text).map_err(|e| RcloneError::new(ErrorKind::Other, path, format!("bad JSON: {e}")))
    }

    /// Start `path` as an async job and wait for it to finish.
    pub async fn call_async(&self, path: &str, params: Value) -> Result<Value> {
        self.call_async_watched(path, params, None).await
    }

    /// [`call_async`](Self::call_async), reading the job's bytes from
    /// `core/stats` (its own stats group) at most twice a second for
    /// `watch`. Local calls to rclone only: nothing more reaches the cloud.
    pub async fn call_async_watched(
        &self,
        path: &str,
        params: Value,
        watch: Option<&(dyn Fn(u64, u64) + Send + Sync)>,
    ) -> Result<Value> {
        let mut looked = std::time::Instant::now();
        let job = self.start_job(path, params).await?;
        let mut delay = Duration::from_millis(20);
        loop {
            if let Some(ended) = self.ended(&job).await? {
                return ended;
            }
            if let Some(w) = watch {
                if looked.elapsed() >= LOOK {
                    looked = std::time::Instant::now();
                    if let Some((done, total)) = self.job_bytes(&job).await {
                        if done > 0 || total > 0 {
                            w(done, total);
                        }
                    }
                }
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(LOOK);
        }
    }

    async fn start_job(&self, path: &str, mut params: Value) -> Result<Job> {
        let group = format!("arborclone/{}", self.group_seq.fetch_add(1, Ordering::Relaxed));
        let remotes = Self::remotes_of(&params);
        if let Value::Object(m) = &mut params {
            m.insert("_async".into(), Value::Bool(true));
            m.insert("_group".into(), Value::String(group.clone()));
        }
        let started = self.call(path, params).await?;
        let id = started
            .get("jobid")
            .and_then(|j| j.as_i64())
            .ok_or_else(|| RcloneError::new(ErrorKind::Other, path, "no jobid in async response"))?;
        Ok(Job {
            id,
            group,
            remotes,
            path: path.to_string(),
        })
    }

    /// How the job ended, once it has. The outer error: rclone didn't say.
    async fn ended(&self, job: &Job) -> Result<Option<Result<Value>>> {
        let st = self.job_status(job.id).await?;
        Ok(match (st.finished, st.success) {
            (false, _) => None,
            (true, true) => Some(Ok(st.output)),
            (true, false) => {
                // job/status carries no HTTP status; classify by message.
                let mut err = RcloneError::from_response(&job.path, 500, &st.error);
                err.status = None;
                self.count_answer(&job.remotes, &err);
                Some(Err(err))
            }
        })
    }

    /// The bytes a job has passed on and will in all, if rclone says.
    async fn job_bytes(&self, job: &Job) -> Option<(u64, u64)> {
        let v = self.call("core/stats", json!({ "group": job.group })).await.ok()?;
        let s = serde_json::from_value::<Stats>(v).ok()?;
        let (done, total) = s
            .transferring
            .iter()
            .fold((0i64, 0i64), |(b, t), x| (b + x.bytes.max(0), t + x.size.max(0)));
        Some((done as u64, total as u64))
    }

    /// Download a cloud's file to `dst_remote` in the folder `dst_fs` here.
    ///
    /// When nothing is seen of it for [`first_byte`](Self::first_byte), it is
    /// asked for once more, beside the first and under a name of its own,
    /// up to [`FIRST_BYTE_TRIES`] in all; the first that is whole becomes
    /// the file, and only then are the others stopped. They are not stopped
    /// before, because rclone says nothing of the first 32 KB until all of
    /// them are here (`ReOpen.Read` in v1.76.0): one of which nothing is
    /// seen may be a slow one. A silent one ends by rclone's own limit of 5
    /// minutes.
    async fn download(
        &self,
        src_fs: &str,
        src_remote: &str,
        dst_fs: &str,
        dst_remote: &str,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Result<()> {
        let path = "operations/copyfile";
        let name = |n: usize| match n {
            0 => dst_remote.to_string(),
            n => format!("{dst_remote}.{}", n + 1),
        };
        let file = |n: usize| Path::new(dst_fs).join(name(n));
        let ask = |n: usize| copy_params(src_fs, src_remote, dst_fs, &name(n));
        let mut tries = vec![(0, self.start_job(path, ask(0)).await?)];
        let mut asked = 1;
        let mut since = std::time::Instant::now();
        let mut looked = since;
        let mut seen = 0;
        let mut delay = Duration::from_millis(20);
        let whole = 'all: loop {
            let mut i = 0;
            while i < tries.len() {
                match self.ended(&tries[i].1).await? {
                    None => i += 1,
                    Some(Ok(_)) => break 'all tries.remove(i).0,
                    Some(Err(e)) => {
                        tries.remove(i);
                        if tries.is_empty() {
                            return Err(e);
                        }
                    }
                }
            }
            if looked.elapsed() >= LOOK {
                looked = std::time::Instant::now();
                for (_, job) in &tries {
                    if let Some((done, total)) = self.job_bytes(job).await {
                        if done > seen || (done == 0 && seen == 0 && total > 0) {
                            seen = done;
                            progress(done, total);
                        }
                    }
                }
            }
            if seen == 0 && asked < FIRST_BYTE_TRIES && since.elapsed() >= self.first_byte {
                tracing::info!("nothing of a download after {:?}: asked for once more", self.first_byte);
                // One that can't be started takes nothing from the others.
                if let Ok(job) = self.start_job(path, ask(asked)).await {
                    tries.push((asked, job));
                }
                asked += 1;
                since = std::time::Instant::now();
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(LOOK);
        };
        for (n, job) in tries {
            let _ = self.job_stop(job.id).await;
            // It may have ended well in the meantime, or be slow to end: its
            // file has a name nobody else uses.
            let t = std::time::Instant::now();
            while t.elapsed() < Duration::from_secs(5) && matches!(self.ended(&job).await, Ok(None)) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            let _ = std::fs::remove_file(file(n));
        }
        if whole != 0 {
            std::fs::rename(file(whole), file(0))
                .map_err(|e| RcloneError::new(ErrorKind::Other, path, e.to_string()))?;
        }
        Ok(())
    }

    pub async fn job_status(&self, jobid: i64) -> Result<JobStatus> {
        let v = self.call("job/status", json!({ "jobid": jobid })).await?;
        serde_json::from_value(v).map_err(|e| RcloneError::new(ErrorKind::Other, "job/status", e.to_string()))
    }

    pub async fn job_stop(&self, jobid: i64) -> Result<()> {
        self.call("job/stop", json!({ "jobid": jobid })).await.map(|_| ())
    }

    /// Ask rclone to exit.
    pub async fn quit(&self) -> Result<()> {
        self.call("core/quit", json!({})).await.map(|_| ())
    }

    /// The `--rc-serve` URL of an object: `/[fs]/path/inside`, each segment
    /// percent-encoded. `fs` must be a remote root such as `"gdrive:"`.
    pub fn serve_url(&self, fs: &str, remote: &str) -> reqwest::Url {
        let mut url = reqwest::Url::parse(&self.endpoint.url).expect("the rc endpoint is a valid URL");
        {
            let mut segs = url.path_segments_mut().expect("http URLs have path segments");
            segs.clear();
            segs.push(&format!("[{fs}]"));
            for s in remote.split('/').filter(|s| !s.is_empty()) {
                segs.push(s);
            }
        }
        url
    }

    /// Open an object for streaming from byte `offset` (an HTTP Range read
    /// through `--rc-serve`, verified in D-003). There is no overall
    /// timeout: callers read the body in chunks for as long as it takes.
    /// But one that gets no byte at all within [`first_byte`](Self::first_byte)
    /// is given up and asked for again, [`FIRST_BYTE_TRIES`] times in all.
    /// Nothing was passed on by then, so no part of a file can be.
    pub async fn open_read(&self, fs: &str, remote: &str, offset: u64) -> Result<ObjectReader> {
        for _ in 0..FIRST_BYTE_TRIES {
            let opening = self.open_once(fs, remote, offset);
            tokio::pin!(opening);
            loop {
                match tokio::time::timeout(self.first_byte, &mut opening).await {
                    Ok(r) => return r,
                    // rclone keeps the first few thousand bytes to itself
                    // until there are more.
                    Err(_) if self.gets_bytes(remote).await => continue,
                    Err(_) => break,
                }
            }
            tracing::info!("no first byte after {:?}: the read is given up", self.first_byte);
        }
        Err(self.no_first_byte("rc-serve"))
    }

    fn no_first_byte(&self, what: &str) -> RcloneError {
        RcloneError::new(
            ErrorKind::Network,
            what,
            format!(
                "the cloud sent nothing for {} seconds, {FIRST_BYTE_TRIES} times",
                self.first_byte.as_secs()
            ),
        )
    }

    /// Whether rclone has got anything of this file, which is being read.
    /// Also `true` when rclone doesn't say: a read is stopped only on a
    /// clear "nothing yet".
    async fn gets_bytes(&self, remote: &str) -> bool {
        let Ok(v) = self.call("core/stats", json!({})).await else {
            return true;
        };
        let Ok(s) = serde_json::from_value::<crate::types::Stats>(v) else {
            return true;
        };
        // A file of the same name that is read from another cloud counts too:
        // it only makes this wait one more turn.
        s.transferring.iter().any(|t| t.name == remote && t.bytes > 0)
    }

    /// The read itself, up to and with its first bytes.
    async fn open_once(&self, fs: &str, remote: &str, offset: u64) -> Result<ObjectReader> {
        let what = "rc-serve";
        let url = self.serve_url(fs, remote);
        let mut req = self
            .http
            .get(url)
            .basic_auth(&self.endpoint.user, Some(&self.endpoint.pass));
        if offset > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={offset}-"));
        }
        let mut resp = req
            .send()
            .await
            .map_err(|e| RcloneError::new(ErrorKind::Network, what, e.to_string()))?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let text = resp.text().await.unwrap_or_default();
            return Err(RcloneError::from_response(what, status, text.trim()));
        }
        let headers = resp.headers();
        let header = |name: reqwest::header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
        // A 206 says where it starts and the whole size; a 200 is the whole object.
        let (start, total) = if status == 206 {
            let cr = header(reqwest::header::CONTENT_RANGE).unwrap_or_default();
            parse_content_range(cr)
                .ok_or_else(|| RcloneError::new(ErrorKind::Other, what, format!("unexpected Content-Range {cr:?}")))?
        } else {
            (0, resp.content_length().unwrap_or(0))
        };
        if start != offset {
            return Err(RcloneError::new(
                ErrorKind::Other,
                what,
                format!("asked for bytes from {offset}, got bytes from {start}"),
            ));
        }
        let last_modified = header(reqwest::header::LAST_MODIFIED).map(str::to_string);
        let first = resp
            .chunk()
            .await
            .map_err(|e| RcloneError::new(ErrorKind::Network, what, e.to_string()))?;
        Ok(ObjectReader {
            resp,
            first,
            total,
            offset,
            last_modified,
        })
    }
}

/// An object being read through `--rc-serve`.
pub struct ObjectReader {
    resp: reqwest::Response,
    /// The first piece, already here.
    first: Option<bytes::Bytes>,
    /// Size of the whole object.
    pub total: u64,
    /// Where the next chunk starts.
    pub offset: u64,
    /// The `Last-Modified` header as sent.
    pub last_modified: Option<String>,
}

impl ObjectReader {
    /// The next piece of the body, or `None` at the end.
    pub async fn chunk(&mut self) -> Result<Option<bytes::Bytes>> {
        let c = match self.first.take() {
            Some(b) => Some(b),
            None => self
                .resp
                .chunk()
                .await
                .map_err(|e| RcloneError::new(ErrorKind::Network, "rc-serve", e.to_string()))?,
        };
        if let Some(b) = &c {
            self.offset += b.len() as u64;
        }
        Ok(c)
    }
}

/// An async job of rclone's, with a stats group of its own.
struct Job {
    id: i64,
    group: String,
    remotes: Vec<String>,
    path: String,
}

/// How often a job is looked at, at most.
const LOOK: Duration = Duration::from_millis(500);

fn copy_params(src_fs: &str, src_remote: &str, dst_fs: &str, dst_remote: &str) -> Value {
    json!({
        "srcFs": src_fs, "srcRemote": src_remote, "dstFs": dst_fs, "dstRemote": dst_remote,
        "_config": { "IgnoreTimes": true },
    })
}

/// `bytes 10-19/100000` → (10, 100000).
fn parse_content_range(s: &str) -> Option<(u64, u64)> {
    let rest = s.trim().strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let (start, _) = range.split_once('-')?;
    Some((start.trim().parse().ok()?, total.trim().parse().ok()?))
}

fn decode<T: serde::de::DeserializeOwned>(path: &str, v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|e| RcloneError::new(ErrorKind::Other, path, format!("unexpected response: {e}")))
}

#[async_trait]
impl RcloneApi for RcClient {
    fn calls_by_remote(&self) -> std::collections::BTreeMap<String, CallCount> {
        self.counts()
    }

    async fn version(&self) -> Result<VersionInfo> {
        decode("core/version", self.call("core/version", json!({})).await?)
    }

    async fn bwlimit(&self, rate: &str) -> Result<()> {
        self.call("core/bwlimit", json!({ "rate": rate })).await.map(|_| ())
    }

    async fn set_log_level(&self, level: &str) -> Result<()> {
        // `LogLevel` is in the `main` block in v1.76.0 (checked against
        // `options/get`).
        self.call("options/set", json!({ "main": { "LogLevel": level } }))
            .await
            .map(|_| ())
    }

    async fn stats(&self, group: Option<&str>) -> Result<Stats> {
        let mut p = json!({ "short": true });
        if let Some(g) = group {
            p["group"] = Value::String(g.into());
        }
        decode("core/stats", self.call("core/stats", p).await?)
    }

    async fn list_remotes(&self) -> Result<Vec<String>> {
        let v = self.call("config/listremotes", json!({})).await?;
        Ok(v.get("remotes")
            .and_then(|r| r.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default())
    }

    async fn config_get(&self, name: &str) -> Result<Map<String, Value>> {
        match self.call("config/get", json!({ "name": name })).await? {
            Value::Object(m) => Ok(m),
            _ => Ok(Map::new()),
        }
    }

    async fn config_create(
        &self,
        name: &str,
        kind: &str,
        parameters: Map<String, Value>,
        opts: &ConfigOpts,
    ) -> Result<ConfigStep> {
        let p = json!({ "name": name, "type": kind, "parameters": parameters, "opt": opts.to_json() });
        // OAuth questions block until the browser flow finishes: run async.
        decode("config/create", self.call_async("config/create", p).await?)
    }

    async fn config_update(&self, name: &str, parameters: Map<String, Value>, opts: &ConfigOpts) -> Result<ConfigStep> {
        let p = json!({ "name": name, "parameters": parameters, "opt": opts.to_json() });
        decode("config/update", self.call_async("config/update", p).await?)
    }

    async fn config_delete(&self, name: &str) -> Result<()> {
        self.call("config/delete", json!({ "name": name })).await.map(|_| ())
    }

    async fn config_providers(&self) -> Result<Vec<ProviderInfo>> {
        let v = self.call("config/providers", json!({})).await?;
        decode(
            "config/providers",
            v.get("providers").cloned().unwrap_or(Value::Array(vec![])),
        )
    }

    async fn config_paths(&self) -> Result<ConfigPaths> {
        decode("config/paths", self.call("config/paths", json!({})).await?)
    }

    async fn oauth_status(&self) -> Result<OAuthStatus> {
        decode("config/oauthstatus", self.call("config/oauthstatus", json!({})).await?)
    }

    async fn oauth_stop(&self) -> Result<()> {
        self.call("config/oauthstop", json!({})).await.map(|_| ())
    }

    async fn list(&self, fs: &str, remote: &str, opts: &ListOpts) -> Result<Vec<RemoteEntry>> {
        let p = json!({ "fs": fs, "remote": remote, "opt": opts.to_json() });
        let v = if opts.recurse {
            self.call_async("operations/list", p).await?
        } else {
            self.call("operations/list", p).await?
        };
        decode(
            "operations/list",
            v.get("list").cloned().unwrap_or(Value::Array(vec![])),
        )
    }

    async fn stat(&self, fs: &str, remote: &str, opts: &ListOpts) -> Result<Option<RemoteEntry>> {
        let p = json!({ "fs": fs, "remote": remote, "opt": opts.to_json() });
        match self.call("operations/stat", p).await {
            Ok(v) => match v.get("item") {
                Some(Value::Null) | None => Ok(None),
                Some(item) => decode("operations/stat", item.clone()).map(Some),
            },
            // stat of a path under a missing directory reports "directory not found".
            Err(e) if e.is_not_found() => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn content_tag(&self, fs: &str, id: &str) -> Result<Option<ContentTag>> {
        // Only a remote that is itself Drime: through a wrapper (crypt,
        // chunker...) an entry is not the file, and nothing is asked.
        let (name, _) = crate::api::split_remote(fs);
        let Some(name) = name.strip_suffix(':').filter(|n| !n.is_empty()) else {
            return Ok(None); // a local folder
        };
        let cfg = self.config_get(name).await?;
        if cfg.get("type").and_then(Value::as_str) != Some("drime") {
            return Ok(None);
        }
        // The token stays in rclone's configuration: it is read for this
        // one request and kept nowhere else.
        let Some(token) = cfg
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
        else {
            return Ok(None);
        };
        crate::drime::content_tag(&self.outside, crate::drime::API, token, id).await
    }

    async fn account(&self, remote: &str) -> Result<Option<crate::account::AccountName>> {
        let mut cfg = self.config_get(remote).await?;
        let kind = cfg.get("type").and_then(Value::as_str).unwrap_or("").to_string();
        let Some(urls) = crate::account::url_for(&kind, &cfg) else {
            return Ok(None);
        };
        // A token about to run out: let rclone use it first, which renews
        // it in the configuration, then read it again.
        let stale = |cfg: &serde_json::Map<String, Value>| {
            crate::account::token_of(cfg)
                .and_then(|(_, exp)| exp)
                .map(|e| e < chrono::Utc::now() + chrono::Duration::minutes(2))
                .unwrap_or(false)
        };
        if stale(&cfg) {
            let _ = self.about(&format!("{remote}:")).await;
            cfg = self.config_get(remote).await?;
        }
        let Some((token, _)) = crate::account::token_of(&cfg) else {
            return Ok(None);
        };
        crate::account::ask(&self.outside, &kind, &token, &urls).await
    }

    async fn fsinfo(&self, fs: &str) -> Result<FsInfo> {
        decode(
            "operations/fsinfo",
            self.call("operations/fsinfo", json!({ "fs": fs })).await?,
        )
    }

    async fn about(&self, fs: &str) -> Result<About> {
        decode(
            "operations/about",
            self.call("operations/about", json!({ "fs": fs })).await?,
        )
    }

    async fn hashsum_file(&self, fs: &str, remote: &str, hash_type: &str) -> Result<Option<String>> {
        let v = self
            .call_async(
                "operations/hashsumfile",
                json!({ "fs": fs, "remote": remote, "hashType": hash_type }),
            )
            .await?;
        Ok(v.get("hash")
            .and_then(|h| h.as_str())
            .filter(|h| !h.is_empty())
            .map(|h| h.to_ascii_lowercase()))
    }

    async fn copyfile(&self, src_fs: &str, src_remote: &str, dst_fs: &str, dst_remote: &str) -> Result<()> {
        // Arborclone decides what to copy; rclone must not decide again. Left
        // to itself it skips a copy when size and modification time match
        // (and by size alone where the service keeps no times, as Drime),
        // so an edit that kept the size would be reported as uploaded
        // without being sent. `IgnoreTimes` is rclone's --ignore-times.
        let p = copy_params(src_fs, src_remote, dst_fs, dst_remote);
        self.call_async("operations/copyfile", p).await.map(|_| ())
    }

    async fn copyfile_watched(
        &self,
        src_fs: &str,
        src_remote: &str,
        dst_fs: &str,
        dst_remote: &str,
        progress: &(dyn Fn(u64, u64) + Send + Sync),
    ) -> Result<()> {
        if Path::new(dst_fs).is_absolute() && !Path::new(src_fs).is_absolute() {
            return self.download(src_fs, src_remote, dst_fs, dst_remote, progress).await;
        }
        let p = copy_params(src_fs, src_remote, dst_fs, dst_remote);
        self.call_async_watched("operations/copyfile", p, Some(progress))
            .await
            .map(|_| ())
    }

    async fn movefile(&self, src_fs: &str, src_remote: &str, dst_fs: &str, dst_remote: &str) -> Result<()> {
        let p = json!({ "srcFs": src_fs, "srcRemote": src_remote, "dstFs": dst_fs, "dstRemote": dst_remote });
        self.call_async("operations/movefile", p).await.map(|_| ())
    }

    async fn deletefile(&self, fs: &str, remote: &str) -> Result<()> {
        self.call_async("operations/deletefile", json!({ "fs": fs, "remote": remote }))
            .await
            .map(|_| ())
    }

    async fn mkdir(&self, fs: &str, remote: &str) -> Result<()> {
        self.call("operations/mkdir", json!({ "fs": fs, "remote": remote }))
            .await
            .map(|_| ())
    }

    async fn rmdir(&self, fs: &str, remote: &str) -> Result<()> {
        self.call("operations/rmdir", json!({ "fs": fs, "remote": remote }))
            .await
            .map(|_| ())
    }

    async fn purge(&self, fs: &str, remote: &str) -> Result<()> {
        self.call_async("operations/purge", json!({ "fs": fs, "remote": remote }))
            .await
            .map(|_| ())
    }

    async fn movedir(&self, fs: &str, src: &str, dst: &str) -> Result<()> {
        let p = json!({
            "srcFs": crate::api::folder_root(fs, src),
            "dstFs": crate::api::folder_root(fs, dst),
            "createEmptySrcDirs": true,
            "deleteEmptySrcDirs": true,
        });
        self.call_async("sync/move", p).await.map(|_| ())
    }
}
