//! Which account a sign-in is for, as the service itself names it.
//!
//! rclone v1.76.0 has no remote-control call for this: its `config
//! userinfo` command exists only on the command line, and only for a few
//! services (not Google Drive, OneDrive or Drime). So, as for Drime's
//! content name (D-048), Arborclone asks the service directly, with the token
//! the user's rclone entry already holds: one read-only request to the
//! service's own host, after rclone has used (and so refreshed) the token.
//! The token is read for that request and kept nowhere else, and never
//! logged: errors carry the status only.
//!
//! What each service answers, and so what is shown (D-061):
//! - Google Drive: `GET drive/v3/about?fields=user(...)`: the email address
//!   (the Drive scope allows it).
//! - OneDrive: `GET me?$select=...` needs the `User.Read` scope, which
//!   rclone's sign-in does not ask for; `GET me/drive?$select=owner` works
//!   with the Files scopes and names the owner (display name, and the email
//!   address where Microsoft gives one).
//! - Drime: `GET users/me`: the account's email address. (Not
//!   `cli/loggedUser`, which gives the same but refuses a token limited to
//!   some of the account's rights; seen on 26 Dec 2026, D-115.)

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::error::{ErrorKind, RcloneError, Result};

const CALL: &str = "account";

/// The account a sign-in is for. `name` is what to show (an email address
/// where there is one); `how` says where it came from, for the drive's
/// details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountName {
    pub name: String,
    /// "email" when `name` is an email address, "name" when it is a
    /// display name only.
    pub kind: &'static str,
}

/// Where to ask, per service type. `None`: the service cannot be asked.
pub fn url_for(kind: &str, cfg: &serde_json::Map<String, Value>) -> Option<Vec<String>> {
    match kind {
        "drive" => Some(vec![
            "https://www.googleapis.com/drive/v3/about?fields=user(displayName,emailAddress)".into(),
        ]),
        "onedrive" => {
            let drive = cfg.get("drive_id").and_then(Value::as_str).filter(|s| !s.is_empty());
            let mut v =
                vec!["https://graph.microsoft.com/v1.0/me?$select=mail,userPrincipalName,displayName".to_string()];
            v.push(match drive {
                Some(id) => format!("https://graph.microsoft.com/v1.0/drives/{id}?$select=owner"),
                None => "https://graph.microsoft.com/v1.0/me/drive?$select=owner".into(),
            });
            Some(v)
        }
        "drime" => Some(vec![format!("{}/users/me", crate::drime::API)]),
        _ => None,
    }
}

/// The bearer token in an rclone entry: OAuth services keep a JSON `token`
/// with `access_token`; Drime keeps `access_token` itself.
pub fn token_of(cfg: &serde_json::Map<String, Value>) -> Option<(String, Option<chrono::DateTime<chrono::Utc>>)> {
    if let Some(t) = cfg
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
    {
        return Some((t.to_string(), None));
    }
    let raw = cfg.get("token").and_then(Value::as_str)?;
    let v: Value = serde_json::from_str(raw).ok()?;
    let t = v.get("access_token")?.as_str()?.to_string();
    let expiry = v
        .get("expiry")
        .and_then(Value::as_str)
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&chrono::Utc));
    Some((t, expiry))
}

/// Read a service's answer.
pub fn parse(kind: &str, v: &Value) -> Option<AccountName> {
    let email = |s: Option<&str>| {
        s.map(str::trim).filter(|s| s.contains('@')).map(|s| AccountName {
            name: s.to_string(),
            kind: "email",
        })
    };
    let name = |s: Option<&str>| {
        s.map(str::trim).filter(|s| !s.is_empty()).map(|s| AccountName {
            name: s.to_string(),
            kind: "name",
        })
    };
    match kind {
        "drive" => {
            let u = v.get("user")?;
            email(u.get("emailAddress").and_then(Value::as_str))
                .or_else(|| name(u.get("displayName").and_then(Value::as_str)))
        }
        "onedrive" => {
            // `me`, or a drive's `owner`.
            if let Some(u) = v.get("owner").and_then(|o| o.get("user")) {
                return email(u.get("email").and_then(Value::as_str))
                    .or_else(|| name(u.get("displayName").and_then(Value::as_str)));
            }
            email(v.get("mail").and_then(Value::as_str))
                .or_else(|| email(v.get("userPrincipalName").and_then(Value::as_str)))
                .or_else(|| name(v.get("displayName").and_then(Value::as_str)))
        }
        "drime" => {
            let u = v.get("user").unwrap_or(v);
            email(u.get("email").and_then(Value::as_str))
                .or_else(|| name(u.get("display_name").and_then(Value::as_str)))
                .or_else(|| name(u.get("name").and_then(Value::as_str)))
        }
        _ => None,
    }
}

/// Ask `urls` in turn; the first answer that names the account wins.
pub async fn ask(http: &reqwest::Client, kind: &str, token: &str, urls: &[String]) -> Result<Option<AccountName>> {
    let mut last = None;
    for url in urls {
        let resp = match http
            .get(url)
            .bearer_auth(token)
            .header("Accept", "application/json")
            .timeout(Duration::from_secs(30))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last = Some(RcloneError::new(ErrorKind::Network, CALL, e.without_url().to_string()));
                continue;
            }
        };
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let mut e = RcloneError::new(ErrorKind::Other, CALL, format!("the service answered {status}"));
            e.status = Some(status);
            last = Some(e);
            continue;
        }
        let Ok(v) = resp.json::<Value>().await else { continue };
        if let Some(a) = parse(kind, &v) {
            return Ok(Some(a));
        }
    }
    match last {
        Some(e) => Err(e),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_each_services_answer() {
        assert_eq!(
            parse(
                "drive",
                &json!({"user": {"displayName": "Test User", "emailAddress": "t@example.com"}})
            ),
            Some(AccountName {
                name: "t@example.com".into(),
                kind: "email"
            })
        );
        assert_eq!(
            parse(
                "onedrive",
                &json!({"owner": {"user": {"displayName": "Test User", "id": "abc"}}})
            ),
            Some(AccountName {
                name: "Test User".into(),
                kind: "name"
            })
        );
        assert_eq!(
            parse(
                "onedrive",
                &json!({"mail": null, "userPrincipalName": "t@outlook.com", "displayName": "T"})
            ),
            Some(AccountName {
                name: "t@outlook.com".into(),
                kind: "email"
            })
        );
        assert_eq!(
            parse(
                "drime",
                &json!({"user": {"id": 1, "email": "d@example.com", "display_name": "d"}})
            ),
            Some(AccountName {
                name: "d@example.com".into(),
                kind: "email"
            })
        );
        // `users/me`, with the fields around it that Arborclone doesn't use.
        assert_eq!(
            parse(
                "drime",
                &json!({"status": "success", "user": {"id": 1, "email": "d@example.com", "display_name": "d",
                        "first_name": "D", "last_name": "E", "space_used": 5}})
            ),
            Some(AccountName {
                name: "d@example.com".into(),
                kind: "email"
            })
        );
        assert_eq!(parse("drime", &json!({"status": "error"})), None);
        assert_eq!(parse("s3", &json!({})), None);
    }

    #[test]
    fn finds_the_token_in_either_shape() {
        let mut m = serde_json::Map::new();
        m.insert(
            "token".into(),
            json!(r#"{"access_token":"abc","expiry":"2026-12-10T12:00:00Z"}"#),
        );
        let (t, exp) = token_of(&m).unwrap();
        assert_eq!(t, "abc");
        assert!(exp.is_some());
        let mut d = serde_json::Map::new();
        d.insert("access_token".into(), json!("xyz"));
        assert_eq!(token_of(&d).unwrap().0, "xyz");
        assert!(token_of(&serde_json::Map::new()).is_none());
    }

    /// A web server with Drime's two addresses, as a limited token meets
    /// them: `cli/loggedUser` refuses, `users/me` answers (or refuses too).
    /// Gives its address and what was asked of it.
    async fn stand_in_drime(answers: bool) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                let mut b = Vec::new();
                let mut part = [0u8; 2048];
                while !b.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = c.read(&mut part).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    b.extend_from_slice(&part[..n]);
                }
                let line = String::from_utf8_lossy(&b).lines().next().unwrap_or("").to_string();
                let ok = answers && line.contains("/users/me");
                log.lock().unwrap().push(line);
                let (status, body) = if ok {
                    (
                        "200 OK",
                        r#"{"status":"success","user":{"id":1,"email":"d@example.com"}}"#,
                    )
                } else {
                    (
                        "403 Forbidden",
                        r#"{"message":"This endpoint cannot be accessed with a restricted API key."}"#,
                    )
                };
                let _ = c
                    .write_all(
                        format!(
                            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                        .as_bytes(),
                    )
                    .await;
            }
        });
        (at, asked)
    }

    /// The addresses Arborclone asks Drime, on the stand-in instead.
    fn drime_urls(at: &str) -> Vec<String> {
        url_for("drime", &serde_json::Map::new())
            .unwrap()
            .into_iter()
            .map(|u| u.replace(crate::drime::API, at))
            .collect()
    }

    #[tokio::test]
    async fn a_limited_drime_token_still_names_its_account() {
        let (at, asked) = stand_in_drime(true).await;
        let http = reqwest::Client::new();
        let a = ask(&http, "drime", "limited", &drime_urls(&at)).await.unwrap();
        assert_eq!(a.unwrap().name, "d@example.com");
        assert_eq!(*asked.lock().unwrap(), ["GET /users/me HTTP/1.1"], "one question");
    }

    #[tokio::test]
    async fn a_drime_token_refused_there_too_names_nobody() {
        let (at, asked) = stand_in_drime(false).await;
        let http = reqwest::Client::new();
        let e = ask(&http, "drime", "secret-token", &drime_urls(&at)).await.unwrap_err();
        assert_eq!(e.status, Some(403));
        assert!(!e.to_string().contains("secret-token"), "{e}");
        assert_eq!(asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn asks_onedrive_for_the_connected_drive() {
        let mut m = serde_json::Map::new();
        m.insert("drive_id".into(), json!("b!123"));
        let u = url_for("onedrive", &m).unwrap();
        assert!(u[1].ends_with("/drives/b!123?$select=owner"));
        assert!(url_for("s3", &m).is_none());
    }
}
