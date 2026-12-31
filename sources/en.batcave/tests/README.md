# Reader regression checks

Run from `sources/en.batcave`:

```sh
node tests/reader.cjs
rustc --test --edition 2024 src/parsing.rs -o /tmp/batcave-parsing-tests
/tmp/batcave-parsing-tests
```

The JavaScript checks exercise pending, failed, and completed reader hydration, both Vue instance layouts, and page-count truncation. The Rust checks exercise URL normalization, signed query preservation, page counts, and invalid image lists. They do not make network requests or require Aidoku's WebView runtime.

## Discovery checks through packaged Wasm

A local AidokuRunner harness, not part of this repository, loads the packaged
Wasm and serves the HTML in `tests/fixtures/discovery` through the request
handler. It covers Home order and request counts, the sorted tabs, filters,
characters, guides (including very large ones), genre chips and collection
links. Fixtures are reduced samples of live markup observed on 2026-12-31, not
full page captures. Fixture transport proves neither live site access nor reader
rendering on a device.
