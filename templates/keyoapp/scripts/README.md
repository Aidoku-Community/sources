## Updating Source Genres

For fetching/updating a keyoapp source's genres, use the following python script:
```sh
python update_genres.py /path/to/filters.json base_url
```

For example, for updating Genz Toon from this directory;
```sh
python update_genres.py ../../../sources/en.genztoons/res/filters.json https://genztoons.net
```

It reads the browse page of a KeyoappV2 site, or the search form of a KeyoappLivewire site.
