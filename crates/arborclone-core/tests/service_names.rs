//! The names the service gives each rclone type (SERVICE-BATCH.md 2.6).

use arborclone_core::engine::drives::service_name;

#[test]
fn each_offered_service_has_its_own_name() {
    for (kind, name) in [
        ("drive", "Google Drive"),
        ("onedrive", "OneDrive"),
        ("drime", "Drime"),
        ("dropbox", "Dropbox"),
        ("box", "Box"),
        ("pcloud", "pCloud"),
        ("mega", "MEGA"),
        ("protondrive", "Proton Drive"),
        ("koofr", "Koofr"),
        ("b2", "Backblaze B2"),
        ("s3", "S3"),
        ("sftp", "SFTP"),
        ("webdav", "WebDAV"),
        ("local", "A folder on this computer"),
    ] {
        assert_eq!(service_name(kind), name, "{kind}");
    }
    // A type without a name of its own is shown as rclone calls it.
    assert_eq!(service_name("seafile"), "seafile");
}
