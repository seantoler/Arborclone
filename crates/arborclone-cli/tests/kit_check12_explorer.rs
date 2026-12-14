//! The retest kit's check 12, copying a cloud-only file back with File
//! Explorer's own copy (D-069). Explorer's copy dialog sits at 0 % until
//! a cloud-only file is here and cannot be made to move meanwhile (the
//! benchmark and probes of 12 Dec), so the check demands what can be
//! achieved: the copy's SHA-256 matches (compared apart); Arborclone's own
//! progress for the download is shown, rises (a reading strictly between
//! 0 and 100 %), never goes back and reaches 100 %; and Explorer finishes
//! the copy within 30 s of the download being complete. The dialog's
//! "Items remaining" readings ("1 (8.00 GB)") are still read and kept in
//! the report.
//!
//! Loads the two functions out of scripts/retest/retest.ps1 by parsing it
//! (the script itself runs a whole round when started) and runs them in
//! Windows PowerShell 5.1, as the kit does. No dialog and no cloud: the
//! figures are those of the 11 and 12 Dec rounds.

#![cfg(windows)]

use std::path::PathBuf;
use std::process::Command;

fn kit() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("scripts")
        .join("retest")
        .join("retest.ps1")
}

/// Run `body` with the two functions defined; its output and whether it
/// threw (with the message).
fn ps(body: &str) -> (Vec<String>, Option<String>) {
    let script = format!(
        "$ErrorActionPreference = 'Stop'
$ast = [System.Management.Automation.Language.Parser]::ParseFile('{}', [ref]$null, [ref]$null)
foreach ($n in 'ConvertFrom-ItemsRemaining', 'Assert-CopyBack') {{
    $f = $ast.Find({{ param($a) $a -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $a.Name -eq $n }}, $true)
    if (-not $f) {{ throw \"no function $n in retest.ps1\" }}
    . ([scriptblock]::Create($f.Extent.Text))
}}
try {{ {} }} catch {{ 'THREW: ' + $_.Exception.Message }}",
        kit().display().to_string().replace('\'', "''"),
        body
    );
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .output()
        .expect("powershell.exe");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "powershell failed: {}\n{}",
        text,
        String::from_utf8_lossy(&out.stderr)
    );
    let mut lines: Vec<String> = text.lines().map(|l| l.trim_end().to_string()).collect();
    let threw = lines
        .iter()
        .position(|l| l.starts_with("THREW: "))
        .map(|i| lines.remove(i)["THREW: ".len()..].to_string());
    (lines, threw)
}

#[test]
fn the_items_remaining_line_is_read_as_a_count_and_a_size() {
    let (out, threw) = ps("foreach ($t in '1 (8.00 GB)', '1 (485 MB)', '2 (1,50 GB)', ' 1 ( 120 MB ) ', 'Items remaining:', '45% complete', 'Time remaining: About 1 minute') {
            $r = ConvertFrom-ItemsRemaining $t
            if ($r) { '{0}|{1}|{2}' -f $r.Items, $r.Bytes, $r.Text } else { 'none' }
        }");
    assert_eq!(threw, None);
    assert_eq!(
        out,
        vec![
            format!("1|{}|1 (8.00 GB)", 8u64 << 30),
            format!("1|{}|1 (485 MB)", 485u64 << 20),
            format!("2|{}|2 (1,50 GB)", 3u64 << 29),
            format!("1|{}|1 (120 MB)", 120u64 << 20),
            "none".into(),
            "none".into(),
            "none".into(),
        ]
    );
}

/// `Assert-CopyBack` with Arborclone's percentages, when it reached 100 %
/// and when the copy finished (seconds since the copy began); "passed" or
/// the message.
fn copy_back(percents: &str, ended_at: &str, copied_at: &str) -> Option<String> {
    let (out, threw) = ps(&format!(
        "Assert-CopyBack @({percents}) {ended_at} {copied_at}; 'passed'"
    ));
    if threw.is_none() {
        assert_eq!(out, vec!["passed".to_string()]);
    }
    threw
}

#[test]
fn progress_to_100_then_a_prompt_copy_passes() {
    assert_eq!(copy_back("0, 12, 37, 74, 98, 100", "40", "43"), None);
}

/// The 12 Dec round, Google Drive, 4097 MB: the dialog sat at "1 (8.00 GB)"
/// until Arborclone reached 100 % at 120 s, and the copy ended 2 s later.
#[test]
fn the_12_dec_round_passes() {
    assert_eq!(copy_back("1, 9, 23, 51, 77, 96, 100", "120", "122.4"), None);
}

#[test]
fn a_copy_long_after_the_download_fails() {
    let m = copy_back("0, 50, 100", "60", "95").expect("35 s after must fail");
    assert!(
        m.contains("35 s after the download was complete") && m.contains("at most 30 s"),
        "{m}"
    );
}

#[test]
fn progress_that_stops_short_of_100_fails() {
    let m = copy_back("0, 40, 98", "$null", "60").expect("98 % must fail");
    assert!(m.contains("stopped at 98%"), "{m}");
}

#[test]
fn no_progress_shown_fails() {
    let m = copy_back("", "$null", "60").expect("nothing shown must fail");
    assert!(m.contains("showed no progress"), "{m}");
}

/// 0 % then 100 %: nothing showed the download moving.
#[test]
fn progress_that_does_not_rise_fails() {
    let m = copy_back("0, 100", "30", "31").expect("no rise must fail");
    assert!(m.contains("did not rise"), "{m}");
}

#[test]
fn progress_that_goes_back_fails() {
    let m = copy_back("0, 40, 30, 100", "30", "31").expect("going back must fail");
    assert!(m.contains("went backwards"), "{m}");
}

#[test]
fn progress_past_100_fails() {
    let m = copy_back("0, 40, 101", "30", "31").expect("past 100 must fail");
    assert!(m.contains("passed 100"), "{m}");
}

#[test]
fn a_download_end_not_seen_fails() {
    let m = copy_back("0, 40, 100", "$null", "31").expect("no end must fail");
    assert!(m.contains("was not seen"), "{m}");
}
