# vicemergency

Fetch Victoria emergency incidents and warnings from the VicEmergency text-only feed.

## Install

Install the binary with Cargo:

```sh
cargo install --path .
```

Or run it directly:

```sh
cargo run -- --help
```

## Usage

`vicemergency` prints a styled table in a terminal and plain text when piped.

```sh
# Show current incidents and warnings
vicemergency

# Sort by update time (newest first, or oldest first with -r)
vicemergency -t
vicemergency -tr

# Include timestamps and event URLs
vicemergency --details

# Export to a file (format follows the file extension)
vicemergency -o incidents.json
vicemergency -o incidents.csv --details

# Print a specific format to stdout
vicemergency -f markdown

# Force a live fetch and update the cache
vicemergency --refresh
```

## Options

| Option | Description |
| --- | --- |
| `-f, --format <FORMAT>` | Set output format (`txt`, `markdown`/`md`, `html`, `rst`, `latex`/`tex`, `org`, `grid`, `csv`, `tsv`, `json`, `jsonl`/`ndjson`, `yaml`/`yml`, `xml`). Default: `txt`, or inferred from `-o`. |
| `-o, --output <OUTPUT>` | Write output to a file. |
| `--details` | Include epoch milliseconds (`Updated Ms`) and event `URL`. |
| `--plain` | Disable the styled terminal table. |
| `--cache-minutes <N>` | Reuse the cached feed for `N` minutes (`10` by default; `0` disables caching). |
| `--refresh` | Fetch live data and update the cache. |
| `-t, --sort-time` | Sort entries by update time, newest first. |
| `-r, --reverse` | Reverse entry order (oldest first with `--sort-time`). |

## Cache

`vicemergency` stores the raw feed at `$XDG_CACHE_HOME/vicemergency/feed.html` (or `~/.cache/vicemergency/feed.html`). It writes the cache file only when the feed HTML parses with no errors.

When stderr is a terminal, a cache hit prints the cache age. Pass `--refresh` to fetch live data immediately, or `--cache-minutes 0` to bypass the cache.
