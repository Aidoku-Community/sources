import argparse
import json
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(request) as response:
        return json.load(response)


# Some sites leave most tags out of their own list
def series_tags(api_url):
    slugs = []
    page = last_page = 1
    while page <= last_page:
        result = fetch(f"{api_url}/query?page={page}&perPage=100")
        slugs += [series["series_slug"] for series in result["data"]]
        last_page = result["meta"]["last_page"]
        page += 1
    with ThreadPoolExecutor(8) as pool:
        for series in pool.map(lambda slug: fetch(f"{api_url}/series/{slug}"), slugs):
            yield from series["tags"]


def count(tag):
    return int(tag.get("meta", {}).get("series_count", 0))


def update(path, tags, min_series):
    filters = json.loads(path.read_text())
    lists = {item["id"]: item for item in filters if item.get("isGenre")}
    for name, item in lists.items():
        chosen = [
            tag for tag in tags if "tags" not in lists or (tag["type"] == "Tag") == (name == "tags")
        ]
        if name == "tags":
            chosen = [tag for tag in chosen if count(tag) >= min_series]
        # Of tags with one name, the last has the most series
        ids = {tag["name"].strip(): str(tag["id"]) for tag in sorted(chosen, key=count)}
        item["options"] = sorted(ids, key=str.lower)
        item["ids"] = [ids[option] for option in item["options"]]
        print(f"{len(ids)} {name} updated successfully.")
    path.write_text(json.dumps(filters, indent="\t", ensure_ascii=False) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("res", type=Path, help="the source's res folder")
    parser.add_argument("api_url")
    parser.add_argument("--series", action="store_true", help="also read every series' tags")
    parser.add_argument("--saved", type=Path, help="a saved answer of /tags, for a site that blocks scripts")
    parser.add_argument("--min-series", type=int, default=4, help="leaves out rarer tags (not genres)")
    args = parser.parse_args()
    tags = json.loads(args.saved.read_text()) if args.saved else fetch(f"{args.api_url}/tags")
    if args.series:
        tags += series_tags(args.api_url)
    update(args.res / "filters.json", tags, args.min_series)
