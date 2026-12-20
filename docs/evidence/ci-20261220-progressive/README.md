# CI on main, 20 Dec 2026: `progressive.rs` failed on windows-latest

- Commit: 728965519a6dbe8bfffcf16fee329e6155e23fe0 (merge of PR #66), push to main.
- Run 50684879333 ("CI"), job 156398567846 (windows-latest), step "Tests (layers 1-2)". ubuntu-latest and macos-latest passed.
- Test: `arborclone-provider-windows` `tests/progressive.rs` `a_reader_gets_nothing_until_the_whole_file_is_here_and_checked` (line 201): "the copy got bytes 199 ms before the download was complete"; "download 4458 ms; the copy's first bytes 4259 ms after it began".
- The same test passed in the four Windows jobs on PR #66's head (dbc0b97), the re-run included; no earlier failure is recorded in PROGRESS.md.

Files, as downloaded on 20 Dec before the job was re-run (the run kept no artifacts):
- `windows-latest-job-156398567846-raw.log`: the job's whole log as GitHub served it (with terminal colour codes).
- `windows-latest-job-156398567846.log`: the same with the colour codes taken out; nothing else changed.
- `progressive-test-output.log`: lines 1635 to 1705 of that, the `progressive.rs` run (its output is interleaved with the other six tests', which run in parallel).
