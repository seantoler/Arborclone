//! Settings > Notifications (UI batch 2): what the app's own settings say
//! about a notification. Only Windows' sound or none (an app installed
//! without a package cannot play its own file, docs/design/INVENTORY.md
//! section 7); "Something needs attention" on by default; each item
//! once.

use arborclone_app::notify::{kept_notice, sound_for, AttentionWatch};
use serde_json::json;

#[test]
fn windows_sound_unless_the_person_chose_none() {
    assert_eq!(sound_for(&json!({})), Some("Default"), "Windows sound by default");
    assert_eq!(sound_for(&json!({"sound": "windows"})), Some("Default"));
    assert_eq!(sound_for(&json!({"sound": "none"})), None);
    // A choice this version does not know (the chime, later): Windows'.
    assert_eq!(sound_for(&json!({"sound": "chime"})), Some("Default"));
}

#[test]
fn a_new_attention_item_is_told_once_and_not_at_start() {
    let mut w = AttentionWatch::default();
    let items = json!({"items": [{"key": "failed:1", "title": "Could not upload a.txt"}]});
    assert_eq!(
        w.new_items(&items, &json!({})),
        Vec::<String>::new(),
        "what is open at start is not new"
    );
    assert_eq!(w.new_items(&items, &json!({})), Vec::<String>::new());
    let more = json!({"items": [
        {"key": "failed:1", "title": "Could not upload a.txt"},
        {"key": "sign_in:od", "title": "Sign in to OneDrive again"},
    ]});
    assert_eq!(
        w.new_items(&more, &json!({})),
        vec!["Sign in to OneDrive again".to_string()]
    );
    assert_eq!(w.new_items(&more, &json!({})), Vec::<String>::new(), "once");
    // Turned off: nothing is told, and what came meanwhile is not told later.
    let third = json!({"items": [{"key": "conflicts", "title": "1 file changed in two places"}]});
    assert_eq!(
        w.new_items(&third, &json!({"notify_attention": false})),
        Vec::<String>::new()
    );
    assert_eq!(w.new_items(&third, &json!({})), Vec::<String>::new());
    // An item that went and came back is new again.
    let none = json!({"items": []});
    w.new_items(&none, &json!({}));
    assert_eq!(
        w.new_items(&third, &json!({})),
        vec!["1 file changed in two places".to_string()]
    );
}

/// A drive's main folder that was kept (D-117): told once each, and what
/// happened before the app started isn't.
#[test]
fn a_kept_main_folder_is_told_once() {
    let kept = |at: i64| json!({"at": at, "text": "To take Books off this computer, choose Remove."});
    let mut seen = None;
    assert_eq!(kept_notice(&kept(5), &mut seen), None, "from before the start");
    assert_eq!(kept_notice(&kept(5), &mut seen), None);
    assert!(kept_notice(&kept(9), &mut seen).unwrap().contains("Books"));
    assert_eq!(kept_notice(&kept(9), &mut seen), None);
    // The service started again and has nothing to say, then has.
    assert_eq!(kept_notice(&serde_json::Value::Null, &mut seen), None);
    assert!(kept_notice(&kept(20), &mut seen).is_some());
    let mut seen = None;
    assert_eq!(kept_notice(&serde_json::Value::Null, &mut seen), None);
    assert!(kept_notice(&kept(1), &mut seen).is_some());
}
