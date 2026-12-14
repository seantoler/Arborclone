//! The product's name, defined once (D-078). Every crate takes it from here,
//! through `arborclone_core` or directly (the rclone crate sits below core).
//! `crates/arborclone-app/tauri.conf.json` has to repeat it (productName and
//! identifier); a test there checks that the two agree.

/// The product name as a literal, for `concat!` in constant text.
#[macro_export]
macro_rules! app_name {
    () => {
        "Arborclone"
    };
}

/// The lower-case identifier stem as a literal (file, folder and pipe names).
#[macro_export]
macro_rules! app_id {
    () => {
        "arborclone"
    };
}

/// The product name, as people see it.
pub const APP_NAME: &str = app_name!();
/// Lower-case identifier used for file, directory, socket and pipe names.
pub const APP_ID: &str = app_id!();

/// The name this product had up to 0.1.0-alpha.2. Used only to find and
/// take over what that version left on a computer (D-078); never shown as
/// this product's name.
pub const PREVIOUS_APP_NAME: &str = "Synclone";

/// The provider part of the Windows sync root id (`<this>!<SID>!<account>`).
/// Frozen forever at the name the first versions used (D-067, D-078): a
/// different id would mean unregistering the folder people already have,
/// which must never happen. Not shown anywhere; the display name is
/// [`APP_NAME`].
pub const SYNC_ROOT_PROVIDER: &str = "Synclone";

/// `text` with the product's own name taken out, in any case. The name
/// "Arborclone" holds the letters "rclone": checks that user-facing text
/// never uses rclone's words look at what is left, so they keep catching
/// "rclone" itself.
pub fn without_app_name(text: &str) -> String {
    let lower = text.to_lowercase();
    let name = APP_NAME.to_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while let Some(at) = lower[i..].find(&name) {
        out.push_str(&text[i..i + at]);
        i += at + name.len();
    }
    out.push_str(&text[i..]);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_name_is_left_out_and_rclone_is_not() {
        let t = super::without_app_name("Arborclone runs rclone; ARBORCLONE too.");
        assert_eq!(t, " runs rclone;  too.");
        assert!(t.contains("rclone"));
        assert!(!super::without_app_name("Arborclone could not reach Drime.").contains("rclone"));
    }

    #[test]
    fn the_identifier_is_the_name_in_lower_case() {
        assert_eq!(super::APP_ID, super::APP_NAME.to_lowercase());
    }

    #[test]
    fn the_sync_root_id_never_follows_a_rename() {
        assert_eq!(super::SYNC_ROOT_PROVIDER, "Synclone");
    }
}
