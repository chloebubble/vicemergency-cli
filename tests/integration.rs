use std::fs;
use std::io::Write;
use std::time::{Duration, SystemTime};

use flate2::Compression;
use flate2::write::GzEncoder;

use vicemergency::display::format_table;
use vicemergency::feed::{
    CacheOptions, DETAIL_FIELDS, FIELDS, FeedError, SortOrder, decode_feed_bytes, load_feed_with,
    parse, parse_sorted,
};
use vicemergency::render::{Format, render};

const SAMPLE_HTML: &str = r##"<!DOCTYPE html>
<html><body>
<table>
  <thead>
    <tr><th>Type</th><th>Status</th><th>Location</th><th>Last Updated</th></tr>
  </thead>
  <tbody>
    <tr>
      <td><a href="#/events/123">Emergency Warning - Bushfire</a><span class="hidden">secret</span></td>
      <td>Going</td>
      <td>1234   Main | St \ &amp; <br> Co</td>
      <td>22 Dec 2026 15:30 <span class="lastUpdated hidden">1797990600000</span></td>
    </tr>
    <tr>
      <td>Watch and Act - Flood</td>
      <td>Responding</td>
      <td></td>
      <td>22 Dec 2026 14:00<span hidden>ignore</span><script>bad()</script><style>.x{}</style></td>
    </tr>
  </tbody>
</table>
</body></html>"##;

#[test]
fn decode_plain_and_gzip_bytes() {
    let plain = decode_feed_bytes(b"hello world".to_vec()).unwrap();
    assert_eq!(plain, "hello world");

    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(SAMPLE_HTML.as_bytes()).unwrap();
    let compressed = encoder.finish().unwrap();
    assert!(compressed.starts_with(&[0x1f, 0x8b]));

    let decoded = decode_feed_bytes(compressed).unwrap();
    assert_eq!(decoded, SAMPLE_HTML);
}

#[test]
fn parse_extracts_rows_and_details() {
    let basic = parse(SAMPLE_HTML, false).unwrap();
    assert_eq!(basic.len(), 2);
    assert_eq!(
        basic[0],
        vec![
            "Emergency Warning - Bushfire",
            "Going",
            "1234 Main | St \\ & Co",
            "22 Dec 2026 15:30",
        ]
    );
    assert_eq!(
        basic[1],
        vec![
            "Watch and Act - Flood",
            "Responding",
            "",
            "22 Dec 2026 14:00"
        ]
    );

    let detailed = parse(SAMPLE_HTML, true).unwrap();
    assert_eq!(detailed[0][4], "1797990600000");
    assert_eq!(
        detailed[0][5],
        "https://emergency.vic.gov.au/public/textonly.html#/events/123"
    );
    assert_eq!(detailed[1][4], "");
    assert_eq!(detailed[1][5], "");
}

#[test]
fn parse_rejects_invalid_feeds() {
    let err = parse("<html><body>No tables</body></html>", false).unwrap_err();
    assert_eq!(err.to_string(), "No feed table found");

    let bad_headers = "<table><thead><tr><th>Wrong</th></tr></thead><tbody></tbody></table>";
    let err = parse(bad_headers, false).unwrap_err();
    assert_eq!(err.to_string(), "Unexpected feed headers");

    let bad_row = r#"<table>
        <thead><tr><th>Type</th><th>Status</th><th>Location</th><th>Last Updated</th></tr></thead>
        <tbody><tr><td>Only one</td></tr></tbody>
    </table>"#;
    let err = parse(bad_row, false).unwrap_err();
    assert_eq!(err.to_string(), "Unexpected feed row");
}

#[test]
fn cache_hit_miss_refresh_and_disabled() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("vicemergency").join("feed.html");

    // Initial fetch populates cache.
    let mut stderr = Vec::new();
    let mut fetches = 0usize;
    let opts = CacheOptions {
        cache_path: Some(&cache),
        minutes: 10,
        refresh: false,
        now: SystemTime::now(),
        stderr_is_tty: true,
    };
    let rows = load_feed_with(false, SortOrder::Feed, &opts, &mut stderr, || {
        fetches += 1;
        Ok(SAMPLE_HTML.to_string())
    })
    .unwrap();
    assert_eq!(fetches, 1);
    assert_eq!(rows.len(), 2);
    assert!(cache.exists());
    assert!(stderr.is_empty());

    // Subsequent call within TTL uses cache and logs notice on TTY stderr.
    let mut stderr = Vec::new();
    let opts = CacheOptions {
        cache_path: Some(&cache),
        minutes: 10,
        refresh: false,
        now: SystemTime::now() + Duration::from_secs(42),
        stderr_is_tty: true,
    };
    let rows = load_feed_with(false, SortOrder::Feed, &opts, &mut stderr, || {
        fetches += 1;
        Ok(SAMPLE_HTML.to_string())
    })
    .unwrap();
    assert_eq!(fetches, 1);
    assert_eq!(rows.len(), 2);
    let notice = String::from_utf8(stderr).unwrap();
    assert!(notice.contains("Cached feed · "));
    assert!(notice.contains("s old · --refresh for live data"));

    // Non-TTY stderr suppresses cache notice.
    let mut stderr = Vec::new();
    let opts = CacheOptions {
        cache_path: Some(&cache),
        minutes: 10,
        refresh: false,
        now: SystemTime::now() + Duration::from_secs(10),
        stderr_is_tty: false,
    };
    let _ = load_feed_with(false, SortOrder::Feed, &opts, &mut stderr, || {
        fetches += 1;
        Ok(SAMPLE_HTML.to_string())
    })
    .unwrap();
    assert_eq!(fetches, 1);
    assert!(stderr.is_empty());

    // Refresh bypasses valid cache.
    let mut stderr = Vec::new();
    let opts = CacheOptions {
        cache_path: Some(&cache),
        minutes: 10,
        refresh: true,
        now: SystemTime::now() + Duration::from_secs(5),
        stderr_is_tty: true,
    };
    let _ = load_feed_with(false, SortOrder::Feed, &opts, &mut stderr, || {
        fetches += 1;
        Ok(SAMPLE_HTML.to_string())
    })
    .unwrap();
    assert_eq!(fetches, 2);

    // Expired cache triggers live fetch.
    let mut stderr = Vec::new();
    let opts = CacheOptions {
        cache_path: Some(&cache),
        minutes: 10,
        refresh: false,
        now: SystemTime::now() + Duration::from_secs(601),
        stderr_is_tty: true,
    };
    let _ = load_feed_with(false, SortOrder::Feed, &opts, &mut stderr, || {
        fetches += 1;
        Ok(SAMPLE_HTML.to_string())
    })
    .unwrap();
    assert_eq!(fetches, 3);

    // Future mtime (now < mtime) is treated as invalid and refetched.
    let mut stderr = Vec::new();
    let opts = CacheOptions {
        cache_path: Some(&cache),
        minutes: 10,
        refresh: false,
        now: SystemTime::now() - Duration::from_secs(60),
        stderr_is_tty: true,
    };
    let _ = load_feed_with(false, SortOrder::Feed, &opts, &mut stderr, || {
        fetches += 1;
        Ok(SAMPLE_HTML.to_string())
    })
    .unwrap();
    assert_eq!(fetches, 4);

    // Minutes = 0 disables cache read and write.
    let no_cache_path = dir.path().join("unused").join("feed.html");
    let mut stderr = Vec::new();
    let opts = CacheOptions {
        cache_path: Some(&no_cache_path),
        minutes: 0,
        refresh: false,
        now: SystemTime::now(),
        stderr_is_tty: true,
    };
    let _ = load_feed_with(false, SortOrder::Feed, &opts, &mut stderr, || {
        fetches += 1;
        Ok(SAMPLE_HTML.to_string())
    })
    .unwrap();
    assert_eq!(fetches, 5);
    assert!(!no_cache_path.exists());
}

#[test]
fn corrupt_cache_falls_back_and_invalid_live_feed_is_not_cached() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("vicemergency").join("feed.html");
    fs::create_dir_all(cache.parent().unwrap()).unwrap();
    fs::write(&cache, "<html>corrupt</html>").unwrap();

    let mut stderr = Vec::new();
    let opts = CacheOptions {
        cache_path: Some(&cache),
        minutes: 10,
        refresh: false,
        now: SystemTime::now() + Duration::from_secs(1),
        stderr_is_tty: true,
    };
    let rows = load_feed_with(false, SortOrder::Feed, &opts, &mut stderr, || {
        Ok(SAMPLE_HTML.to_string())
    })
    .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(fs::read_to_string(&cache).unwrap(), SAMPLE_HTML);

    // Invalid live feed must return an error and leave existing cache untouched.
    let opts = CacheOptions {
        cache_path: Some(&cache),
        minutes: 10,
        refresh: true,
        now: SystemTime::now(),
        stderr_is_tty: true,
    };
    let err = load_feed_with(false, SortOrder::Feed, &opts, &mut stderr, || {
        Ok("<html>not a feed</html>".to_string())
    })
    .unwrap_err();
    assert!(matches!(err, FeedError::Parse("No feed table found")));
    assert_eq!(fs::read_to_string(&cache).unwrap(), SAMPLE_HTML);
}

#[test]
fn unwritable_cache_warns_but_returns_rows() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("blocker");
    fs::write(&blocker, "file").unwrap();
    let cache = blocker.join("vicemergency").join("feed.html");

    let mut stderr = Vec::new();
    let opts = CacheOptions {
        cache_path: Some(&cache),
        minutes: 10,
        refresh: false,
        now: SystemTime::now(),
        stderr_is_tty: false,
    };
    let rows = load_feed_with(false, SortOrder::Feed, &opts, &mut stderr, || {
        Ok(SAMPLE_HTML.to_string())
    })
    .unwrap();
    assert_eq!(rows.len(), 2);
    let msg = String::from_utf8(stderr).unwrap();
    assert!(msg.starts_with("Could not cache feed: "));
}

#[test]
fn format_aliases_and_empty_renders() {
    assert_eq!(Format::from_name("md"), Some(Format::Markdown));
    assert_eq!(Format::from_name("yml"), Some(Format::Yaml));
    assert_eq!(Format::from_name("ndjson"), Some(Format::Jsonl));
    assert_eq!(Format::from_name("tex"), Some(Format::Latex));
    assert_eq!(Format::from_name("unknown"), None);

    let mut fields = FIELDS.to_vec();
    fields.extend_from_slice(&DETAIL_FIELDS);
    assert_eq!(render(Format::Json, &fields, &[]), "[]\n");
    assert_eq!(render(Format::Jsonl, &fields, &[]), "");
    assert_eq!(render(Format::Yaml, &fields, &[]), "[]\n");
    assert_eq!(render(Format::Xml, &fields, &[]), "<vicemergency />\n");
    assert_eq!(
        render(Format::Csv, &fields, &[]),
        "Type,Status,Location,Last Updated,Updated Ms,URL\r\n"
    );
}

#[test]
fn rich_table_rendering_handles_styles_and_bars() {
    let rows = vec![
        vec![
            "Emergency Warning - Bushfire".to_string(),
            "Going".to_string(),
            "A │ B".to_string(),
            "22 Dec 15:30".to_string(),
        ],
        vec![
            "Watch and Act - Flood".to_string(),
            "Responding".to_string(),
            "River Rd".to_string(),
            "22 Dec 14:00".to_string(),
        ],
        vec![
            "Advice - Smoke".to_string(),
            "Safe".to_string(),
            "Hill Rd".to_string(),
            "22 Dec 13:00".to_string(),
        ],
    ];

    let styled = format_table(&FIELDS, &rows, Some(100), true);
    assert!(styled.contains("VicEmergency • Incidents & Warnings (3)"));
    assert!(styled.contains("\x1b[2;36m┏"));
    assert!(styled.contains("\x1b[2;36m┃\x1b[0m"));
    assert!(styled.contains("A │ B"));
    assert!(styled.contains("\x1b[38;5;6m"));
    assert!(styled.contains("\x1b[38;5;1m"));
    assert!(styled.contains("\x1b[38;5;3m"));

    let unstyled = format_table(&FIELDS, &rows, Some(100), false);
    assert!(!unstyled.contains("\x1b["));
    assert!(unstyled.contains("VicEmergency • Incidents & Warnings (3)"));
    assert!(unstyled.contains("┃ Type"));
    assert!(unstyled.contains("A │ B"));
}

#[test]
fn cli_handles_output_files_and_errors() {
    use std::process::Command;

    let bin = env!("CARGO_BIN_EXE_vicemergency");
    let dir = tempfile::tempdir().unwrap();
    let cache = dir
        .path()
        .join("cache")
        .join("vicemergency")
        .join("feed.html");
    fs::create_dir_all(cache.parent().unwrap()).unwrap();
    fs::write(&cache, SAMPLE_HTML).unwrap();

    // Infer JSON format from .json output path.
    let out_json = dir.path().join("events.json");
    let status = Command::new(bin)
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .args(["-o", out_json.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(status.status.success());
    assert!(status.stdout.is_empty());
    let content = fs::read_to_string(&out_json).unwrap();
    assert!(content.starts_with("[\n  {\n"));

    // Negative --cache-minutes exits with code 2.
    let neg = Command::new(bin)
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .args(["--cache-minutes", "-1"])
        .output()
        .unwrap();
    assert_eq!(neg.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&neg.stderr).contains("--cache-minutes must be non-negative"));

    // Unwritable output path exits with code 1 and "vicemergency: " prefix.
    let bad_out = dir.path().join("no_such_dir").join("out.txt");
    let fail = Command::new(bin)
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .args(["-o", bad_out.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(fail.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&fail.stderr).starts_with("vicemergency: "));
}

const SORT_HTML: &str = r#"<table>
  <thead>
    <tr><th>Type</th><th>Status</th><th>Location</th><th>Last Updated</th></tr>
  </thead>
  <tbody>
    <tr><td>Middle A</td><td>Going</td><td>Loc 1</td><td>12:00<span class="lastUpdated hidden">2000</span></td></tr>
    <tr><td>No Time</td><td>Going</td><td>Loc 2</td><td>unknown</td></tr>
    <tr><td>Newest</td><td>Going</td><td>Loc 3</td><td>13:00<span class="lastUpdated hidden">3000</span></td></tr>
    <tr><td>Middle B</td><td>Going</td><td>Loc 4</td><td>12:00<span class="lastUpdated hidden">2000</span></td></tr>
    <tr><td>Oldest</td><td>Going</td><td>Loc 5</td><td>11:00<span class="lastUpdated hidden">1000</span></td></tr>
  </tbody>
</table>"#;

#[test]
fn parse_sorted_orders_by_time_and_handles_missing_timestamps() {
    let types = |order| -> Vec<String> {
        parse_sorted(SORT_HTML, false, order)
            .unwrap()
            .into_iter()
            .map(|row| row[0].clone())
            .collect()
    };

    assert_eq!(
        types(SortOrder::Feed),
        vec!["Middle A", "No Time", "Newest", "Middle B", "Oldest"]
    );
    assert_eq!(
        types(SortOrder::FeedReversed),
        vec!["Oldest", "Middle B", "Newest", "No Time", "Middle A"]
    );
    assert_eq!(
        types(SortOrder::NewestFirst),
        vec!["Newest", "Middle A", "Middle B", "Oldest", "No Time"]
    );
    assert_eq!(
        types(SortOrder::OldestFirst),
        vec!["Oldest", "Middle A", "Middle B", "Newest", "No Time"]
    );
}

#[test]
fn cli_sort_time_and_reverse_flags() {
    use std::process::Command;

    let bin = env!("CARGO_BIN_EXE_vicemergency");
    let dir = tempfile::tempdir().unwrap();
    let cache = dir
        .path()
        .join("cache")
        .join("vicemergency")
        .join("feed.html");
    fs::create_dir_all(cache.parent().unwrap()).unwrap();
    fs::write(&cache, SORT_HTML).unwrap();

    let run_types = |args: &[&str]| -> Vec<String> {
        let out = Command::new(bin)
            .env("XDG_CACHE_HOME", dir.path().join("cache"))
            .args(["-f", "json"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        let rows: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
        rows.into_iter()
            .map(|r| r["type"].as_str().unwrap().to_string())
            .collect()
    };

    assert_eq!(
        run_types(&[]),
        vec!["Middle A", "No Time", "Newest", "Middle B", "Oldest"]
    );
    assert_eq!(
        run_types(&["-r"]),
        vec!["Oldest", "Middle B", "Newest", "No Time", "Middle A"]
    );
    assert_eq!(
        run_types(&["-t"]),
        vec!["Newest", "Middle A", "Middle B", "Oldest", "No Time"]
    );
    assert_eq!(
        run_types(&["--sort-time", "--reverse"]),
        vec!["Oldest", "Middle A", "Middle B", "Newest", "No Time"]
    );
    assert_eq!(
        run_types(&["-tr"]),
        vec!["Oldest", "Middle A", "Middle B", "Newest", "No Time"]
    );
}

#[test]
fn cli_area_collects_mentions_and_keeps_exports_clean() {
    use std::process::Command;

    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("vicemergency/feed.html");
    fs::create_dir_all(cache.parent().unwrap()).unwrap();
    let html = SORT_HTML
        .replace("Loc 1", "Near NORTH-MELBOURNE, Carlton")
        .replace("No Time", "Advice for North Melbourne")
        .replace("Loc 3", "North Melbuorne")
        .replace("Loc 4", "North Melbourneside")
        .replace("Oldest", "North Melbourne")
        .replace("Loc 5", "North Melbourne");
    fs::write(cache, html).unwrap();

    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_vicemergency"))
            .env("XDG_CACHE_HOME", dir.path())
            .args(["-t", "--details", "-f", "json"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        let rows: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
        (rows, String::from_utf8(out.stderr).unwrap())
    };

    let (rows, alert) = run(&["--area", "north Melbourne"]);
    assert!(alert.contains("ALERT: 4 matches"));
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0]["location"], "North Melbuorne");
    assert_eq!(rows[1]["type"], "Middle A");
    assert_eq!(rows[2]["type"], "North Melbourne");
    assert_eq!(rows[3]["type"], "Advice for North Melbourne");

    assert!(alert.contains("Possible fuzzy matches: 1"));

    let (rows, alert) = run(&["--suburb", "north-melbourne", "--literal"]);
    assert_eq!(rows.len(), 1);
    assert!(alert.contains("ALERT: 1 match "));
    assert!(run(&["-a", "north.melbourne", "--literal"]).0.is_empty());

    let (rows, _) = run(&["-a", r"\bnorth[ -]melbourne\b", "--regex"]);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["type"], "Middle A");

    for query in ["Lot", "unknown", "3000"] {
        let (rows, alert) = run(&["-a", query]);
        assert!(rows.is_empty());
        assert!(alert.contains("No matches"));
    }
}

#[test]
fn cli_rejects_invalid_area_options() {
    for args in [
        vec!["--literal"],
        vec!["--regex"],
        vec!["-a", "[", "--regex"],
        vec!["-a", "Vic", "--literal", "--regex"],
        vec!["--area", "  "],
        vec!["-a", "!!!"],
    ] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_vicemergency"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
}

#[test]
fn interactive_defaults_and_search_keep_prompts_off_stdout() {
    use std::process::{Command, Stdio};

    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("vicemergency/feed.html");
    fs::create_dir_all(cache.parent().unwrap()).unwrap();
    fs::write(cache, SORT_HTML).unwrap();
    let run = |args: &[&str], input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_vicemergency"))
            .env("XDG_CACHE_HOME", dir.path())
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };

    let defaults = run(&[], "");
    assert!(defaults.status.success());
    assert!(defaults.stderr.is_empty());
    assert!(String::from_utf8_lossy(&defaults.stdout).contains("Middle A"));
    let guided = run(&["--interactive"], "\n\n\n\n\n");
    assert!(guided.status.success());
    assert_eq!(guided.stdout, defaults.stdout);

    let search = run(&["-i"], "[\nregex\nloc [13]\nnewest\ny\n\nbad\njson\n");
    assert!(search.status.success());
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&search.stdout).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["type"], "Newest");
    assert!(rows[0].get("url").is_some());
    let prompts = String::from_utf8(search.stderr).unwrap();
    assert!(prompts.contains("invalid variant"));
    assert!(prompts.contains("ALERT: 2 matches"));

    let path = dir.path().join("events.json");
    let partial = run(
        &[
            "-i",
            "-t",
            "--details",
            "--literal",
            "-a",
            "--cache-minutes",
            "-o",
            "-f",
        ],
        &format!("Loc 2\n-1\n10\n{}\n\n", path.display()),
    );
    assert!(partial.status.success());
    assert!(partial.stdout.is_empty());
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["type"], "No Time");

    assert_eq!(run(&["--area"], "").status.code(), Some(2));
    assert_eq!(run(&["-i", "--bogus"], "").status.code(), Some(2));
    assert_eq!(run(&["-i"], "").status.code(), Some(1));
}
