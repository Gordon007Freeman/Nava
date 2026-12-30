//! Album art extraction, caching and colour extraction.
//!
//! Covers are extracted from tags with `lofty`, downscaled once and stored as PNG
//! files on disk. Thumbnails are additionally kept in memory (as renderer handles)
//! with a simple least-recently-used eviction.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use lofty::picture::PictureType;
use lofty::prelude::TaggedFileExt;
use lofty::probe::Probe;

/// Edge length of the full-size cover (pixels).
pub const LARGE_SIZE: u32 = 512;
/// Edge length of grid thumbnails (pixels).
pub const THUMB_SIZE: u32 = 256;
/// Maximum number of thumbnails kept in memory.
const MEMORY_LIMIT: usize = 160;

/// Decoded cover art ready for the renderer.
#[derive(Clone, Debug)]
pub struct ArtImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Cache of cover art keyed by track path.
pub struct ArtCache {
    dir: PathBuf,
    thumbs: Mutex<HashMap<String, (ArtImage, Instant)>>,
    colors: Mutex<HashMap<String, [u8; 3]>>,
    /// Tracks whose covers were already looked up (found or not), keyed by track path.
    checked: Mutex<HashSet<std::path::PathBuf>>,
}

fn fnv1a(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Disk cache key of a track's cover.
pub fn art_key(path: &Path) -> String {
    format!("{:016x}", fnv1a(&path.to_string_lossy()))
}

/// Pick the best picture from a file's tags.
fn extract_picture(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let options = lofty::config::ParseOptions::new()
        .read_properties(false)
        .read_tags(true)
        .read_cover_art(true)
        .parsing_mode(lofty::config::ParsingMode::Relaxed);
    let tagged = Probe::open(path)
        .map_err(|e| e.to_string())?
        .options(options)
        .read()
        .map_err(|e| e.to_string())?;

    let mut fallback: Option<Vec<u8>> = None;
    for tag in tagged.tags() {
        for picture in tag.pictures() {
            if picture.data().is_empty() {
                continue;
            }
            if picture.pic_type() == PictureType::CoverFront {
                return Ok(Some(picture.data().to_vec()));
            }
            if fallback.is_none() && picture.pic_type() != PictureType::Other {
                fallback = Some(picture.data().to_vec());
            }
        }
    }
    Ok(fallback.or_else(|| {
        tagged
            .tags()
            .iter()
            .flat_map(|tag| tag.pictures().iter())
            .find(|p| !p.data().is_empty())
            .map(|p| p.data().to_vec())
    }))
}

fn decode_scaled(bytes: &[u8], size: u32) -> Result<image::DynamicImage, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("cover image: {e}"))?;
    let (w, h) = (img.width(), img.height());
    let scale = f64::from(size) / f64::from(w.max(h));
    let (tw, th) = if scale < 1.0 {
        (((f64::from(w) * scale).round() as u32).max(1), ((f64::from(h) * scale).round() as u32).max(1))
    } else {
        (w, h)
    };
    Ok(img.resize_exact(tw, th, image::imageops::FilterType::Triangle))
}

fn to_rgba(img: &image::DynamicImage) -> ArtImage {
    let rgba = img.to_rgba8();
    ArtImage { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() }
}

impl ArtCache {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        Self {
            dir,
            thumbs: Mutex::new(HashMap::new()),
            colors: Mutex::new(HashMap::new()),
            checked: Mutex::new(HashSet::new()),
        }
    }

    /// Whether the track's cover was already looked up.
    pub fn is_checked(&self, track_path: &Path) -> bool {
        self.checked.lock().map(|set| set.contains(track_path)).unwrap_or(true)
    }

    /// Remember that the track's cover was looked up.
    pub fn mark_checked(&self, track_path: &Path) {
        if let Ok(mut set) = self.checked.lock() {
            set.insert(track_path.to_path_buf());
        }
    }

    /// Forget lookups (after a rescan).
    pub fn forget_checked(&self) {
        if let Ok(mut set) = self.checked.lock() {
            set.clear();
        }
    }

    /// Load the full-size cover for a track, extracting and caching it if needed.
    /// This does disk IO and image decoding; call it from a worker thread.
    pub fn load(&self, track_path: &Path) -> Result<Option<ArtImage>, String> {
        let key = art_key(track_path);
        let cached = self.dir.join(format!("{key}.png"));

        if let Ok(bytes) = std::fs::read(&cached) {
            if let Ok(img) = decode_scaled(&bytes, LARGE_SIZE) {
                let art = to_rgba(&img);
                self.remember_color(&key, &art);
                return Ok(Some(art));
            }
        }

        let Some(bytes) = extract_picture(track_path)? else {
            return Ok(None);
        };
        let img = decode_scaled(&bytes, LARGE_SIZE)?;
        let _ = img.save(&cached);
        let art = to_rgba(&img);
        self.remember_color(&key, &art);
        Ok(Some(art))
    }

    /// Whether a cover exists for the track (checks the disk cache first).
    pub fn exists(&self, track_path: &Path) -> bool {
        self.dir.join(format!("{}.png", art_key(track_path))).exists()
    }

    /// Thumbnail for grid views, loading it on first use.
    pub fn thumbnail(&self, track_path: &Path) -> Option<ArtImage> {
        let key = art_key(track_path);
        if let Some((image, _)) = self.thumbs.lock().ok()?.get(&key) {
            return Some(image.clone());
        }
        let large = self.load(track_path).ok()??;
        let source = image::RgbaImage::from_raw(large.width, large.height, large.rgba)?;
        let small = image::DynamicImage::ImageRgba8(source)
            .resize_exact(THUMB_SIZE, THUMB_SIZE, image::imageops::FilterType::Triangle);
        let rgba = small.to_rgba8();
        let thumb = ArtImage { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() };

        if let Ok(mut thumbs) = self.thumbs.lock() {
            while thumbs.len() >= MEMORY_LIMIT {
                let oldest = thumbs
                    .iter()
                    .min_by_key(|(_, (_, at))| *at)
                    .map(|(k, _)| k.clone());
                match oldest {
                    Some(key) => {
                        thumbs.remove(&key);
                    }
                    None => break,
                }
            }
            thumbs.insert(key, (thumb.clone(), Instant::now()));
        }
        Some(thumb)
    }

    /// Dominant colour of the cover in RGB8, if known.
    pub fn dominant_color(&self, track_path: &Path) -> Option<[u8; 3]> {
        self.colors.lock().ok()?.get(&art_key(track_path)).copied()
    }

    fn remember_color(&self, key: &str, art: &ArtImage) {
        if let Some(color) = dominant_color(art) {
            if let Ok(mut colors) = self.colors.lock() {
                colors.insert(key.to_string(), color);
            }
        }
    }

    /// Remove every cached cover.
    pub fn clear(&self) -> std::io::Result<()> {
        if self.dir.exists() {
            std::fs::remove_dir_all(&self.dir)?;
        }
        std::fs::create_dir_all(&self.dir)?;
        if let Ok(mut thumbs) = self.thumbs.lock() {
            thumbs.clear();
        }
        if let Ok(mut colors) = self.colors.lock() {
            colors.clear();
        }
        Ok(())
    }

    /// Bytes used by the disk cache.
    pub fn disk_usage(&self) -> u64 {
        std::fs::read_dir(&self.dir)
            .map(|entries| entries.flatten().map(|e| e.metadata().map(|m| m.len()).unwrap_or(0)).sum())
            .unwrap_or(0)
    }
}

/// Find a representative, saturated colour of an image.
pub fn dominant_color(art: &ArtImage) -> Option<[u8; 3]> {
    let stride = (art.width as usize * art.height as usize / 4096).max(1);
    let mut buckets: HashMap<u16, (u32, u32, u32, u32)> = HashMap::new();

    for (index, pixel) in art.rgba.chunks_exact(4).enumerate() {
        if index % stride != 0 {
            continue;
        }
        let [r, g, b, a] = [pixel[0], pixel[1], pixel[2], pixel[3]];
        if a < 128 {
            continue;
        }
        let key = u16::from(r >> 4) << 8 | u16::from(g >> 4) << 4 | u16::from(b >> 4);
        let entry = buckets.entry(key).or_insert((0, 0, 0, 0));
        entry.0 += 1;
        entry.1 += u32::from(r);
        entry.2 += u32::from(g);
        entry.3 += u32::from(b);
    }

    let score = |count: u32, r: u32, g: u32, b: u32| -> f32 {
        let (r, g, b) = (r as f32 / count as f32, g as f32 / count as f32, b as f32 / count as f32);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        let brightness = max / 255.0;
        // Prefer saturated, medium-bright colours over black, white and grey.
        let weight = saturation * 2.0 - (brightness - 0.6).abs();
        count as f32 * (0.2 + weight.max(0.0))
    };

    buckets
        .into_values()
        .filter(|(count, _, _, _)| *count > 0)
        .max_by(|a, b| {
            score(a.0, a.1, a.2, a.3)
                .partial_cmp(&score(b.0, b.1, b.2, b.3))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(count, r, g, b)| [(r / count) as u8, (g / count) as u8, (b / count) as u8])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dominant_color_prefers_saturated_region() {
        // Mostly grey with a strong red block.
        let mut rgba = vec![128u8, 128, 128, 255].repeat(4096);
        for _ in 0..1500 {
            rgba.extend_from_slice(&[220, 30, 40, 255]);
        }
        let art = ArtImage { width: 100, height: 100, rgba };
        let color = dominant_color(&art).unwrap();
        assert!(color[0] > 150 && color[1] < 100, "{color:?}");
    }

    #[test]
    fn keys_are_stable() {
        assert_eq!(art_key(Path::new("/a/b.mp3")), art_key(Path::new("/a/b.mp3")));
        assert_ne!(art_key(Path::new("/a/b.mp3")), art_key(Path::new("/a/c.mp3")));
    }
}
