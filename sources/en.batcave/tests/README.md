# Reader regression checks

Run from `sources/en.batcave`:

```sh
node tests/reader.cjs
rustc --test --edition 2024 src/parsing.rs -o /tmp/batcave-parsing-tests
/tmp/batcave-parsing-tests
```

The JavaScript checks exercise pending, failed, and completed reader hydration, both Vue instance layouts, and page-count truncation. The Rust checks exercise URL normalization, signed query preservation, page counts, and invalid image lists. They do not make network requests or require Aidoku's WebView runtime.
