import json
import re
import sys
import urllib.parse
import urllib.request
from html.parser import HTMLParser


class GenreHTMLParser(HTMLParser):
    def __init__(self):
        super().__init__()
        self.in_tag_link = False
        self.in_genre_select = False
        self.current_id = None
        self.current_name = ""
        self.genres = []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "a" and "fsel-opt" in attrs.get("class", ""):
            query = urllib.parse.parse_qs(urllib.parse.urlparse(attrs.get("href", "")).query)
            if "tag[]" in query:
                self.in_tag_link = True
                self.current_id = query["tag[]"][0]
        elif tag == "select" and attrs.get("wire:model.live") == "genre":
            self.in_genre_select = True
        elif tag == "option" and self.in_genre_select:
            self.current_id = attrs.get("value", "")

    def handle_endtag(self, tag):
        if (tag == "a" and self.in_tag_link) or (tag == "option" and self.in_genre_select):
            self.genres.append((" ".join(self.current_name.split()), self.current_id))
            self.in_tag_link = False
            self.current_id = None
            self.current_name = ""
        elif tag == "select":
            self.in_genre_select = False

    def handle_data(self, data):
        if self.current_id is not None:
            self.current_name += data


# Matches the template's tag casing: only names the site gives in lowercase change
ACRONYMS = {"fl", "jk", "mc", "ml", "sf"}


def title_word(word):
    core = re.match(r"[^\W_]*", word).group(0)
    if core in ACRONYMS:
        return core.upper() + word[len(core):]
    return word[:1].upper() + word[1:]


def title(name):
    if name != name.lower():
        return name
    return re.sub(r"[^ /(]+", lambda m: title_word(m.group(0)), name)


def fetch_genres(base_url):
    base_url = base_url.rstrip("/")
    # The second generation lists tags on its browse page, the third in its search form
    for path in ("/?browse=1", "/search"):
        req = urllib.request.Request(
            base_url + path,
            headers={"Referer": base_url + "/", "User-Agent": "Aidoku"},
        )
        with urllib.request.urlopen(req) as response:
            parser = GenreHTMLParser()
            parser.feed(response.read().decode("utf-8"))
        genres = list(dict((genre_id, name) for name, genre_id in parser.genres).items())
        if genres:
            return [title(name) for _, name in genres], [genre_id for genre_id, _ in genres]
    raise SystemExit(f"no genres found on {base_url}")


def update_filters(filters_path, base_url):
    with open(filters_path, "r") as f:
        filters = json.load(f)
    genre_names, genre_ids = fetch_genres(base_url)
    for filter in filters:
        # main_genres is a genre filter too, but comes from another list
        if filter.get("id") == "genre":
            filter["options"] = genre_names
            filter["ids"] = genre_ids
    with open(filters_path, "w") as f:
        json.dump(filters, f, indent="\t", ensure_ascii=False)
        f.write("\n")
    print(f"Updated {len(genre_names)} genres.")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        print("Usage: python update_genres.py /path/to/filters.json base_url")
        sys.exit(1)
    update_filters(sys.argv[1], sys.argv[2])
