//! Decodes every file in `NAVA_FORMATS_DIR` end to end and reports what the
//! engine can actually play. Run with:
//!
//! ```text
//! NAVA_FORMATS_DIR=/path/to/samples cargo test --no-default-features --test formats -- --ignored --nocapture
//! ```

use std::path::Path;
use std::time::Instant;

use nava::audio;
use nava::library::tag;

#[test]
#[ignore]
fn decode_every_sample() {
    let Ok(dir) = std::env::var("NAVA_FORMATS_DIR") else {
        eprintln!("NAVA_FORMATS_DIR not set, nothing to do");
        return;
    };
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .expect("read formats dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    paths.sort();

    for path in paths {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let tag_result = tag::read(&path);
        let probed = audio::probe_duration(&path);
        let decoded = decode(&path);
        println!(
            "{:>14}  tag: {:<32} probe: {:<34} decode: {}",
            name,
            summarize(tag_result.as_ref().map(|t| (t.duration, t.sample_rate)).map_err(|e| e.as_str())),
            summarize(probed.as_ref().map(|(d, r, c)| (d.as_secs_f64(), Some(*r), Some(u64::from(*c)))).map_err(|e| e.as_str())),
            decoded
        );
    }
}

fn decode(path: &Path) -> String {
    let started = Instant::now();
    match audio::decode_fully(path, 48_000, 2) {
        Ok(frames) => format!("{:.3}s in {:?}", frames as f64 / 48_000.0, started.elapsed()),
        Err(err) => format!("ERR ({err})"),
    }
}

fn summarize<T: std::fmt::Debug>(result: Result<T, &str>) -> String {
    match result {
        Ok(value) => format!("{value:?}"),
        Err(err) => format!("ERR ({err})"),
    }
}
