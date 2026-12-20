# CI on main, 20 Dec 2026: `progressive.rs` failed on windows-latest

- Commit: 728965519a6dbe8bfffcf16fee329e6155e23fe0 (merge of PR #66), push to main.
- Run 50684879333 ("CI"), job 156398567846 (windows-latest), step "Tests (layers 1-2)". ubuntu-latest and macos-latest passed.
- Test: `arborclone-provider-windows` `tests/progressive.rs` `a_reader_gets_nothing_until_the_whole_file_is_here_and_checked` (line 201): "the copy got bytes 199 ms before the download was complete"; "download 4458 ms; the copy's first bytes 4259 ms after it began".
- The same test passed in the four Windows jobs on PR #66's head (dbc0b97), the re-run included; no earlier failure is recorded in PROGRESS.md.

Files, as downloaded on 20 Dec before the job was re-run (the run kept no artifacts):
- `windows-latest-job-156398567846-raw.log`: the job's whole log as GitHub served it (with terminal colour codes).
- `windows-latest-job-156398567846.log`: the same with the colour codes taken out; nothing else changed.
- `progressive-test-output.log`: lines 1635 to 1705 of that, the `progressive.rs` run (its output is interleaved with the other six tests', which run in parallel).

## Investigation on the development PC, 20 Dec (VM off)

- `loop-100-quiet.json`, `loop-100-under-load.json`: the test alone, 100 times each, quiet and with every logical CPU (24) busy plus a disk writer. Fields: `span` (download start to the test's "complete"), `first` (download start to the copy's first bytes), `margin` = first - span (negative: the copy's first bytes came before the test's "complete"). Quiet: 0 failed, margin -3 to -13 ms (median -7). Under load: 0 failed, margin -1 to -33 ms (median -11). Every run had a negative margin.
- A temporary build (not committed) stamped, inside `Filter::transfer`, the moment all bytes were in (`all`), the content check passed (`checked`), the last `write_at` returned (`handed`), `report_progress` returned (`reported`) and the tray's record was updated (`recorded`), against the copy's first bytes (`first`). 20 runs quiet, 20 under load: first - checked +1 to +13 ms; first - handed +0 to +7 ms; first - recorded -9 to +1 ms; first - the test's "complete" -2 to -24 ms. The copy never got bytes before the check passed or before the last hand-over; the test's "complete" is stamped after `report_progress` and the tray record, then up to 10 ms later by the watcher's poll.
- Re-run of the failed job (attempt 2 of run 50684879333, all three jobs re-run): passed; there the margin was -35 ms.
