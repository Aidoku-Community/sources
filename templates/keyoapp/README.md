# Keyoapp Template

- `Keyoapp<T: Impl>`: catalogue at `/series/`.
- `KeyoappV2<T: ImplV2>`: catalogue at `?browse=1`. Set `"supportsTagSearch": true` in
  the consumer's `source.json`.

```rust
register_source!(KeyoappV2<Site>, Home, DeepLinkHandler);
```

## Locked Chapters

`KeyoappV2` hides coin chapters unless the `showLocked` setting is on. To offer it, add a
`res/settings.json` switch with key `showLocked`, default `false`.

## Updating Filters

Use the site's type, genre and status values in the consumer's `res/filters.json`.

For `Keyoapp`, run this in the console on `/series/`:

```js
(() => {
	const script = [...document.scripts].map(s => s.textContent).find(t => t.includes("initializeDropdownMenu"));
	for (const kind of ["type", "genre", "status"]) {
		const part = script.slice(script.indexOf(`type: "${kind}"`));
		const items = part.slice(part.indexOf("items:"), part.indexOf("]"));
		const options = [...items.matchAll(/displayName:\s*"([^"]+)"/g)].map(m => m[1]);
		const ids = [...items.matchAll(/value:\s*"([^"]+)"/g)].map(m => m[1]);
		console.log(kind, "options:", JSON.stringify(options));
		console.log(kind, "ids:", JSON.stringify(ids));
	}
})();
```

For `KeyoappV2`, run this on `?browse=1`:

```js
(() => {
	for (const [id, key] of [["fsel-sort", "sort"], ["fsel-type", "type"], ["fsel-status", "status"], ["fsel-genres", "tag[]"]]) {
		const options = [...document.querySelectorAll(`#${id} [role=option]`)];
		console.log(id, "options:", JSON.stringify(options.map(o => o.textContent.trim())));
		console.log(id, "ids:", JSON.stringify(options.map(o => new URL(o.href).searchParams.get(key) ?? "")));
	}
})();
```

Keep V2 sorts in the `SORTS` order from `src/v2.rs`. Use the site's `tag[]` values as genre IDs.

## Home

Set `Params::hidden_rows` to omit `Keyoapp` home rows by heading.

A `KeyoappV2` consumer lists its rows in `Params::home_rows`, in order. Without rows its home
is empty.

```rust
home_rows: &[
	("Trending Now", Feed::Heading, Layout::Big),
	("Recently Updated Comics", Feed::Under("Recently Updated"), Layout::Chapters),
	("Most Reviewed", Feed::Page("/?_most_reviewed=1&range=monthly"), Layout::Row),
],
```

- `Layout::Row` is a scroller, `Big` a big scroller with description, tags and authors and
  `Chapters` a latest chapters list.
- `Feed::Heading` reads the row under the home heading with that title, in any case.
- `Feed::Under` reads the row under another heading, for a row shown under a new title.
- `Feed::Page` reads the cards of another page by its path; the pages go out together.
