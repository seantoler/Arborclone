//! Open on the web (SERVICE-BATCH.md 1.1): a drive's page on its service's
//! website. Built from one table and, for a one-folder drive, the folder's
//! ID; never a share link (nothing is made public, `operations/publiclink`
//! is never called).
//!
//! The forms (checked 21 Dec against the test accounts by reading the APIs
//! only, D-091): Google Drive `drive/folders/<id>`; OneDrive personal is
//! Graph's own `webUrl`, `https://onedrive.live.com?cid=<drive id>&id=<item
//! id>`, where rclone writes the ID as `<drive id>#<item id>`; Drime gives
//! no address for a folder (its `url` and `web_url` are empty), so a
//! one-folder Drime drive opens Drime's drive page.

use anyhow::Result;
use arborclone_rclone::ListOpts;
use serde_json::{Map, Value};

use super::Engine;
use crate::types::DriveId;

/// Settings key for a drive's page, once known.
fn key(id: DriveId) -> String {
    format!("web_url:{id}")
}

/// The page of a whole cloud, by service.
pub fn whole_page(kind: &str, cfg: &Map<String, Value>) -> Option<&'static str> {
    Some(match kind {
        "drive" => "https://drive.google.com/drive/my-drive",
        "onedrive" => {
            // Work or school accounts live on each organization's own
            // SharePoint address, which no table can hold.
            if cfg
                .get("drive_type")
                .and_then(Value::as_str)
                .is_some_and(|t| t != "personal")
            {
                return None;
            }
            "https://onedrive.live.com/"
        }
        "drime" => "https://app.drime.cloud/drive",
        "dropbox" => "https://www.dropbox.com/home",
        "box" => "https://app.box.com/folder/0",
        "pcloud" => "https://my.pcloud.com/",
        "mega" => "https://mega.nz/fm",
        "koofr" => "https://app.koofr.net/app/storage",
        "protondrive" => "https://drive.proton.me/",
        "b2" => "https://secure.backblaze.com/b2_buckets.htm",
        "yandex" => "https://disk.yandex.com/client/disk",
        _ => return None,
    })
}

/// An ID fit to go in an address: only these characters, so nothing in it
/// can change what the address means.
fn clean(id: &str, also: &str) -> Option<String> {
    (!id.is_empty() && id.len() <= 200 && id.chars().all(|c| c.is_ascii_alphanumeric() || also.contains(c)))
        .then(|| id.to_string())
}

/// Services with a page for each folder, from its ID.
const FOLDER_PAGES: &[&str] = &["drive", "onedrive", "box"];

/// The page of a folder, from its ID, where the service has one.
pub fn folder_page(kind: &str, id: &str, cfg: &Map<String, Value>) -> Option<String> {
    match kind {
        "drive" => clean(id, "_-").map(|id| format!("https://drive.google.com/drive/folders/{id}")),
        "onedrive" => {
            whole_page(kind, cfg)?;
            let (drive, item) = match id.split_once('#') {
                Some((d, i)) => (d.to_string(), i),
                None => (cfg.get("drive_id").and_then(Value::as_str)?.to_string(), id),
            };
            let drive = clean(&drive.to_lowercase(), "")?;
            let item = clean(item, "!_-")?;
            Some(format!("https://onedrive.live.com?cid={drive}&id={item}"))
        }
        "box" => clean(id, "").map(|id| format!("https://app.box.com/folder/{id}")),
        "drime" => whole_page(kind, cfg).map(str::to_string),
        _ => None,
    }
}

/// The page of a file or folder inside a drive, from its ID, where the
/// service has one. Drime has none for either, so there it is left out
/// (not its whole drive's page, which is not what the entry says).
pub fn item_page(kind: &str, id: &str, is_dir: bool, cfg: &Map<String, Value>) -> Option<String> {
    match kind {
        "drime" => None,
        "drive" if !is_dir => clean(id, "_-").map(|id| format!("https://drive.google.com/file/d/{id}/view")),
        // The same form for a file as for a folder.
        "onedrive" => folder_page(kind, id, cfg),
        _ if is_dir => folder_page(kind, id, cfg),
        _ => None,
    }
}

impl Engine {
    /// A drive's page on the web, if it is known without asking the cloud
    /// (for the drive list, which is asked every few seconds).
    pub fn web_url_known(&self, id: DriveId) -> Result<Option<String>> {
        Ok(self.db.setting(&key(id))?.filter(|s| !s.is_empty()))
    }

    /// A drive's page on the web: for a whole cloud from the table, for a
    /// folder from its ID, read once by listing the folder around it and
    /// kept. `None` where the service has no known page.
    pub async fn web_url(&self, id: DriveId) -> Result<Option<String>> {
        if let Some(u) = self.db.setting(&key(id))? {
            return Ok(Some(u).filter(|s| !s.is_empty()));
        }
        let d = self.drive(id)?;
        let u = self.underlying(&d.remote_name, &d.root_path).await;
        if u.storage == "local:" {
            return Ok(None);
        }
        let cfg = self
            .api
            .config_get(u.storage.trim_end_matches(':'))
            .await
            .unwrap_or_default();
        let kind = cfg.get("type").and_then(Value::as_str).unwrap_or("").to_string();
        let path = u.path.trim_matches('/');
        let url = if path.is_empty() {
            whole_page(&kind, &cfg).map(str::to_string)
        } else if kind == "drime" {
            // Its drive page: no ID needed.
            folder_page(&kind, "", &cfg)
        } else if !FOLDER_PAGES.contains(&kind.as_str()) || whole_page(&kind, &cfg).is_none() {
            // No folder page for this service: nothing to ask.
            None
        } else {
            let (parent, name) = match path.rsplit_once('/') {
                Some((p, n)) => (p, n),
                None => ("", path),
            };
            let opts = ListOpts {
                dirs_only: true,
                ..Default::default()
            };
            let listed = self.api.list(&u.storage, parent, &opts).await?;
            listed
                .iter()
                .find(|e| e.is_dir && e.name == name)
                .and_then(|e| e.id.as_deref())
                .and_then(|i| folder_page(&kind, i, &cfg))
        };
        // Kept, "" for none, so the cloud is asked once.
        self.db.set_setting(&key(id), url.as_deref().unwrap_or(""))?;
        Ok(url)
    }

    /// Forget a drive's page (removed, or its folder changed).
    pub(crate) fn forget_web_url(&self, id: DriveId) -> Result<()> {
        self.db.delete_setting(&key(id))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cfg(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn a_file_has_a_page_where_the_service_has_one() {
        let one = cfg(json!({"type": "onedrive", "drive_id": "ABC", "drive_type": "personal"}));
        let work = cfg(json!({"type": "onedrive", "drive_id": "b!x", "drive_type": "business"}));
        let none = Map::new();
        assert_eq!(
            item_page("drive", "1a_B-c", false, &none).as_deref(),
            Some("https://drive.google.com/file/d/1a_B-c/view")
        );
        assert_eq!(
            item_page("drive", "1a_B-c", true, &none).as_deref(),
            Some("https://drive.google.com/drive/folders/1a_B-c")
        );
        for is_dir in [false, true] {
            assert_eq!(
                item_page("onedrive", "ABC#ABC!123", is_dir, &one).as_deref(),
                Some("https://onedrive.live.com?cid=abc&id=ABC!123")
            );
            assert_eq!(item_page("onedrive", "b!x#01AB", is_dir, &work), None);
            assert_eq!(item_page("drime", "123", is_dir, &none), None, "no page for an item");
            assert_eq!(item_page("s3", "123", is_dir, &none), None);
        }
        assert_eq!(item_page("box", "77", false, &none), None);
        assert_eq!(
            item_page("box", "77", true, &none).as_deref(),
            Some("https://app.box.com/folder/77")
        );
        for bad in ["", "a/b", "a?b", "a&id=c", "https://x", "a b", "<b>"] {
            assert_eq!(item_page("drive", bad, false, &none), None, "{bad}");
        }
    }

    #[test]
    fn nothing_but_the_table_and_an_id_goes_into_an_address() {
        let od = cfg(json!({"drive_id": "a5b84c99c87c9e84", "drive_type": "personal"}));
        // What the VERIFY read (21 Dec): Graph's own webUrl for the folder.
        assert_eq!(
            folder_page(
                "onedrive",
                "a5b84c99c87c9e84#A5B84C99C87C9E84!saf7e806efd40437ebc3a99e0668fccb3",
                &od
            )
            .as_deref(),
            Some(
                "https://onedrive.live.com?cid=a5b84c99c87c9e84&id=A5B84C99C87C9E84!saf7e806efd40437ebc3a99e0668fccb3"
            )
        );
        assert_eq!(
            folder_page("drive", "1NoCFLBX1SJwCjNDRSvobqrebeh0y89Gk", &Map::new()).as_deref(),
            Some("https://drive.google.com/drive/folders/1NoCFLBX1SJwCjNDRSvobqrebeh0y89Gk")
        );
        // Anything that could change what the address means is refused.
        for bad in ["a/b", "a?b", "a&x=1", "a b", "a#b#c", "..", "a%2F", "<x>", ""] {
            assert_eq!(folder_page("drive", bad, &Map::new()), None, "{bad}");
            assert_eq!(folder_page("box", bad, &Map::new()), None, "{bad}");
        }
        for bad in ["a5b84c99c87c9e84#A!b/../x", "a5b?c#A!b", "x#a&cid=evil"] {
            assert_eq!(folder_page("onedrive", bad, &od), None, "{bad}");
        }
        // Every address starts with a page of the table.
        let pages: Vec<&str> = [
            "drive",
            "onedrive",
            "drime",
            "dropbox",
            "box",
            "pcloud",
            "mega",
            "koofr",
            "protondrive",
            "b2",
            "yandex",
        ]
        .iter()
        .filter_map(|k| whole_page(k, &od))
        .collect();
        assert!(pages.iter().all(|p| p.starts_with("https://")));
        assert_eq!(whole_page("local", &Map::new()), None);
        assert_eq!(whole_page("sftp", &Map::new()), None);
    }
}
