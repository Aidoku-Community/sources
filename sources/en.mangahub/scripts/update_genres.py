"""Writes the site's genres to filters.json and settings.json.

Cloudflare can refuse a script; then pass a file holding the site's answer to the
`genres` query, saved from the browser's network tab.
"""

import json
import sys
from pathlib import Path
from urllib.request import Request, urlopen

RES = Path(__file__).resolve().parent.parent / "res"


def fetch():
    if len(sys.argv) > 1:
        return Path(sys.argv[1]).read_text(encoding="utf-8")
    request = Request(
        "https://mangahub.io/graphql",
        data=json.dumps({"query": "{genres{slug,title}}"}).encode(),
        headers={"Accept": "application/json", "Content-Type": "application/json"},
    )
    with urlopen(request) as response:
        return response.read().decode("utf-8")


def update(name, matches, labels, values, genres):
    path = RES / name
    data = json.loads(path.read_text(encoding="utf-8"))
    items = [item for entry in data for item in [entry, *entry.get("items", [])]]
    target = next(item for item in items if matches(item))
    target[labels] = [genre["title"] for genre in genres]
    target[values] = [genre["slug"] for genre in genres]
    text = json.dumps(data, indent="\t", ensure_ascii=False)
    path.write_text(text + "\n", encoding="utf-8")


genres = json.loads(fetch())["data"]["genres"]
genres.sort(key=lambda genre: genre["title"].lower())
update("filters.json", lambda item: item.get("isGenre"), "options", "ids", genres)
update(
    "settings.json",
    lambda item: item.get("key") == "excludedGenres",
    "titles",
    "values",
    genres,
)
