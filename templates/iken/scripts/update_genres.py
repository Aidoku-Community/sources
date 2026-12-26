import re
import sys
import json
import urllib.request
from concurrent.futures import ThreadPoolExecutor

ACRONYMS = {"ai", "bdsm", "bl", "gl", "ml", "ntr", "oel", "sm"}


def fetch(url):
    req = urllib.request.Request(url, headers={"User-Agent": "Aidoku"})
    with urllib.request.urlopen(req) as response:
        return json.loads(response.read().decode("utf-8"))


# Names the site gives all in lowercase or all in capitals are title cased
def title(name):
    name = " ".join(name.split())
    if name == name.lower():
        return re.sub(r"[^ /(]+", lambda word: word[0][:1].upper() + word[0][1:], name)
    if name != name.upper():
        return name[:1].upper() + name[1:]
    return re.sub(
        r"[^\W\d_]+",
        lambda word: word[0].upper() if word[0].lower() in ACRONYMS else word[0].capitalize(),
        name,
    )


def fetch_genres(api_base_url):
    # ensure no trailing slash
    api_base_url = api_base_url.rstrip("/")
    genres = [(str(g["id"]), title(g["name"])) for g in fetch(f"{api_base_url}/api/genres")]

    # sites list genres no series uses, and some names twice; keep the id with the most series
    def count(genre):
        return fetch(f"{api_base_url}/api/query?page=1&perPage=1&genreIds={genre[0]}")["totalCount"]

    with ThreadPoolExecutor(4) as pool:
        counts = list(pool.map(count, genres))
    kept = {}
    for (genre_id, name), total in zip(genres, counts):
        if total and total > kept.get(name.lower(), (0,))[0]:
            kept[name.lower()] = (total, genre_id, name)
    return sorted(((name, genre_id) for _, genre_id, name in kept.values()), key=lambda g: g[0].lower())


def update_filters(filters_path, api_base_url):
    # open filters.json
    with open(filters_path, "r") as f:
        filters = json.load(f)

    # fetch genres from api
    genres = fetch_genres(api_base_url)

    # update genre filter
    for filter in filters:
        if filter.get("isGenre"):
            filter["options"] = [name for name, _ in genres]
            filter["ids"] = [genre_id for _, genre_id in genres]

    # write back to the file
    with open(filters_path, "w") as f:
        json.dump(filters, f, indent="\t", ensure_ascii=False)
        f.write("\n")

    print(f"{len(genres)} genres updated successfully.")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        print("Usage: python update_genres.py /path/to/filters.json api_url")
        sys.exit(1)
    update_filters(sys.argv[1], sys.argv[2])
