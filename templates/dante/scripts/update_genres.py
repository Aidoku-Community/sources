import json
import re
import sys
import urllib.request
from collections import Counter
from pathlib import Path


def fetch_genres(base_url):
    url = f"{base_url.rstrip('/')}/api/manga-list"
    # Myth Toons answers 403 to unknown clients
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(request) as response:
        series = json.load(response)
    names = Counter(label(name) for entry in series for name in entry["genres"])
    # Keep the most used spelling of names that differ only in case
    spellings = {}
    for name, _ in names.most_common():
        spellings.setdefault(name.lower(), name)
    return sorted(spellings.values(), key=str.lower)


# The same name `label` in src/helpers.rs gives a series' tags
def label(name):
    name = name.strip("\u200b ")
    return re.sub(r"(^|[ \-–])(.)", lambda match: match[1] + match[2].upper(), name)


def write(path, data):
    path.write_text(json.dumps(data, indent="\t", ensure_ascii=False) + "\n")


def update(res, base_url):
    genres = fetch_genres(base_url)
    filters = json.loads((res / "filters.json").read_text())
    for item in filters:
        if item.get("id") == "genre":
            item["options"] = genres
    write(res / "filters.json", filters)
    settings = json.loads((res / "settings.json").read_text())
    for group in settings:
        for item in group["items"]:
            if item["key"] == "excludedGenres":
                item["values"] = genres
    write(res / "settings.json", settings)
    print(f"{len(genres)} genres updated successfully.")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        print("Usage: python update_genres.py /path/to/res site_url")
        sys.exit(1)
    update(Path(sys.argv[1]), sys.argv[2])
