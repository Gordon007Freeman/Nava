//! Scans a real music folder (set `NAVA_DEMO_DIR`) and checks tags, covers and
//! incremental rescan behaviour. Ignored by default.

use std::path::PathBuf;

use nava::library::{Library, art::ArtCache, scanner};

#[test]
#[ignore]
fn scans_demo_library() {
    let Ok(dir) = std::env::var("NAVA_DEMO_DIR") else { return };
    let dir = PathBuf::from(dir);
    let mut library = Library::new();

    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let result = scanner::scan(&[dir.clone()], &[], &library.known_files(), tx);
    println!("scan: {} added, {} failed, {:?}", result.added.len(), result.failed.len(), result.elapsed);
    for (path, reason) in &result.failed {
        println!("  FAILED {} ({reason})", path.display());
    }
    assert_eq!(result.failed.len(), 0, "some files failed to parse");
    assert_eq!(result.added.len(), 50);

    library.apply_scan(&result);
    assert_eq!(library.len(), 50);
    println!("albums: {} artists: {} genres: {} years: {}", library.indexes.albums.len(), library.indexes.artists.len(), library.indexes.genres.len(), library.indexes.years.len());
    for album in &library.indexes.albums {
        println!("  [{}] {} - {} ({:?}, {} tracks, {:.1} min)", album.year.unwrap_or(0), album.artist, album.title, album.key, album.track_ids.len(), album.duration / 60.0);
    }
    assert_eq!(library.indexes.albums.len(), 15);

    let persian = library.tracks().iter().filter(|t| t.title.chars().any(|c| c > '\u{600}')).count();
    println!("persian titles: {persian}");
    assert!(persian >= 7);

    // Durations should be close to the generated lengths (within 1.5 s).
    let off = library.tracks().iter().filter(|t| (t.duration - 200.0).abs() < 500.0).all(|t| t.duration > 90.0);
    assert!(off);
    let first = library.tracks().iter().find(|t| t.title == "Neon Rain").unwrap();
    println!("track 1: {} - {} [{}] {} {}Hz {}kbps {:.2}s", first.artist, first.title, first.album, first.genre, first.sample_rate.unwrap_or(0), first.bitrate.unwrap_or(0), first.duration);
    assert_eq!(first.genre, "Synthwave");
    assert_eq!(first.year, Some(2021));
    assert_eq!(first.track_number, Some(1));
    let persian_track = library.tracks().iter().find(|t| t.title == "شبگرد").unwrap();
    println!("persian: {} - {} [{}]", persian_track.artist, persian_track.album, persian_track.genre);
    assert_eq!(persian_track.artist, "Sahar & The Dunes");
    assert_eq!(persian_track.sample_rate, Some(44_100));
    assert!((first.duration - 214.0).abs() < 1.5, "duration {}", first.duration);

    // Covers
    let cache = ArtCache::new(std::env::temp_dir().join(format!("nava-art-{}", std::process::id())));
    let with_art = library.tracks().iter().filter(|t| cache.load(&t.path).map(|a| a.is_some()).unwrap_or(false)).count();
    println!("tracks with covers: {with_art}");
    assert!(with_art >= 48, "expected covers on tagged files");
    let art = cache.load(&first.path).unwrap().unwrap();
    println!("cover {}x{} dominant {:?}", art.width, art.height, cache.dominant_color(&first.path));
    assert_eq!(art.width, 512);
    assert!(cache.dominant_color(&first.path).is_some());
    let thumb = cache.thumbnail(&first.path).unwrap();
    assert_eq!(thumb.width, 256);
    assert!(cache.thumbnail(&first.path).is_some());
    cache.clear().unwrap();

    // Incremental rescan: nothing changes, everything is skipped.
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let again = scanner::scan(&[dir], &[], &library.known_files(), tx);
    println!("rescan: {} added, {} updated, {} unchanged", again.added.len(), again.updated.len(), again.unchanged);
    assert_eq!(again.added.len(), 0);
    assert_eq!(again.updated.len(), 0);
    assert_eq!(again.unchanged, 50);
}
