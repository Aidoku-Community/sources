# ZipComic for Aidoku

Standalone `en.zipcomic` source for Aidoku 0.9.1 or newer. Provides latest
updates, configurable genre rails and paginated genre browsing, paginated
title search, creators/genres/status, issue lists, reading,
series links and a website verification option.

Website routes and selectors were researched using Karrot's
[Paperback extension](https://github.com/karrot0/KakarotExtension/tree/0.9/stable/src/ZipComic)
and checked against the normal website. The source icon is from that extension.
The Aidoku implementation uses normal WebView navigation and shared website
cookies; no external helper service is required.

V5 extracts the website synopsis and adds a labelled artist credit to the
visible description. Artists remain in their separate metadata field; writer
names are unchanged. Empty or `N/a` website synopses remain absent. After
updating, pull down to refresh an existing comic's details.

V4 adds **Home Genres** in source settings. Eight popular genres appear by
default; choose any of the 50 observed website genres, or deselect all for
Latest Updates alone. Tap a rail heading for its paginated comic list. The
source publishes Latest Updates first, then fetches genre previews in batches
of up to four requests. More selected genres increase loading time.

V3 synchronizes the verified browser session with native cover/image requests.
Only ZipComic requests receive ZipComic cookies. Series and reader requests
use authenticated server HTML when available, with normal WebView fallback,
so a hidden browser need not load the entire comic before Aidoku reads it.

In source settings, open **Verify ZipComic Access** if requested. Wait for the
homepage, then close verification and retry. Background loads have a bounded
25-poll wait. The site provides relative update labels, so exact issue dates
are omitted. Named issues such as annuals and TPBs retain their titles.

Build and check from this directory:

```sh
cargo fmt --check
cargo clippy --release --locked -- -D warnings
aidoku package
aidoku verify package.aix
cd tests
npm ci
npm test
```

Pure Rust link checks (from the source directory):

```sh
rustc --test --edition 2024 src/parsing.rs -o /tmp/zipcomic-parsing-tests
/tmp/zipcomic-parsing-tests
rustc --test --edition 2024 src/request_policy.rs -o /tmp/zipcomic-request-tests
/tmp/zipcomic-request-tests
swift tests/webkit-smoke.swift
```

JavaScript fixtures exercise the exact snapshot expression evaluated by Aidoku.
Genre fixtures contain reduced markup from observed website responses; other
fixtures use synthetic content with the observed website structure.

`swift tests/webkit-smoke.swift --live` additionally tries the documented
website routes in a fresh WebKit session. V2 corrects a v1 readiness selector
error (`#main-container`, not `.main-container`) and uses the root host for
verification so Aidoku includes parent-domain cookies in its login callback.
The v2 live WebKit check returned 15 homepage cards, 20 search cards, 11 issues
and 22 reader URLs, with the genuine clearance cookie visible to the login
filter. These WebKit checks validate extraction and cookie visibility.

`swift tests/webkit-smoke.swift --live --images` additionally checks actual
image bytes and decoding. The project-level `validation/zipcomic-runner`
harness tests the compiled Wasm through AidokuRunner, including image requests.
It reproduced v2's HTTP 403 cover failure and verifies HTTP 200 decoded cover
and sample reader images with v3.

V4 packaged-Wasm checks returned eight default genre rails with 20 comics
each, distinct Adventure pages 1 and 2, and a final Teen page with two comics.
Selecting only Teen or no genres produced the expected home layouts. Cover
and sampled reader images still decoded successfully. The user confirmed v4
works on device.

V5 packaged-Wasm checks confirmed matching native HTML and WebView metadata
for both Hickman collections and Fairy Tale Team Up. Seven Rust checks and
15 JavaScript checks pass. The user confirmed the v5 metadata fix works on
device.
