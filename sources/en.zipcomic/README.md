# ZipComic for Aidoku

Standalone `en.zipcomic` source for Aidoku 0.9.1 or newer. Provides latest
updates, paginated title search, creators/genres/status, issue lists, reading,
series links and a website verification option.

Website routes and selectors were researched using Karrot's
[Paperback extension](https://github.com/karrot0/KakarotExtension/tree/0.9/stable/src/ZipComic)
and checked against the normal website. The source icon is from that extension.
The Aidoku implementation uses normal WebView navigation and shared website
cookies; no external helper service is required.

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

JavaScript fixtures use synthetic content with the website's observed markup.
They exercise the exact snapshot expression evaluated by Aidoku. Device
operation and image delivery still require verification inside Aidoku.

`swift tests/webkit-smoke.swift --live` additionally tries the documented
website routes in a fresh WebKit session. V2 corrects a v1 readiness selector
error (`#main-container`, not `.main-container`) and uses the root host for
verification so Aidoku includes parent-domain cookies in its login callback.
The v2 live WebKit check returned 15 homepage cards, 20 search cards, 11 issues
and 22 reader URLs, with the genuine clearance cookie visible to the login
filter. Device operation and image rendering still need confirmation.

`swift tests/webkit-smoke.swift --live --images` additionally checks actual
image bytes and decoding. The project-level `validation/zipcomic-runner`
harness tests the compiled Wasm through AidokuRunner, including image requests.
It reproduced v2's HTTP 403 cover failure and verifies HTTP 200 decoded cover
and sample reader images with v3. The on-device blank reader still requires
confirmation after updating.
