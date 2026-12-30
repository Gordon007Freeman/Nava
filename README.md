# Nava · نوا

<div align="center">

**A minimalist desktop music player for Windows, written in Rust.**

Beautiful, fast and local: your library, your playlists, nothing else.

[فارسی](#فارسی) · [English](#english)

<img src="docs/screenshots/home.png" alt="Home" width="49%"> <img src="docs/screenshots/album.png" alt="Album" width="49%">
<img src="docs/screenshots/queue.png" alt="Queue" width="49%"> <img src="docs/screenshots/light.png" alt="Light theme" width="49%">

</div>

---

## فارسی

**نوا** یک موزیک‌پلیر مدرن و مینیمال برای ویندوز است که کاملاً روی سیستم شما اجرا می‌شود؛
بدون حساب کاربری، بدون اینترنت، بدون تبلیغ. کل برنامه با زبان راست و رابط کاربری
[iced](https://iced.rs) نوشته شده و صدای آن با symphonia و cpal دقیق و بدون وقفه پخش می‌شود.

### شروع کار

۱. `nava.exe` را اجرا کنید. در اولین اجرا، پوشه‌ی موسیقی‌های خود را انتخاب کنید (می‌توانید
چند پوشه انتخاب کنید).
۲. نوا کل کتابخانه را می‌خواند و ایندکس‌ها را می‌سازد. اسکن‌های بعدی فقط فایل‌های تغییرکرده را
بازخوانی می‌کنند و خیلی سریع‌اند.
۳. همه‌چیز آماده است.

### امکانات

- **کتابخانه‌ی هوشمند** — خواندن برچسب‌ها (عنوان، خواننده، آلبوم، ژانر، سال، شماره‌ی قطعه)،
کاور آلبوم‌های جاسازی‌شده، اسکن موازی و افزایشی پوشه‌ها، مرتب‌سازی و جست‌وجوی لحظه‌ای.
- **مرور از هر زاویه** — تمام آهنگ‌ها، آلبوم‌ها، خواننده‌ها، ژانرها (راک، متال، کلاسیک و…)،
سال‌ها، علاقه‌مندی‌ها، تازه‌ها و اخیراً پخش‌شده‌ها، هرکدام با صفحه‌ی اختصاصی خود.
- **پلی‌لیست‌ها** — ساختن، تغییر نام، حذف، اضافه/حذف آهنگ، جابه‌جایی ترتیب، افزودن گروهی از
طریق منوی راست‌کلیک.
- **پخش حرفه‌ای** — پخش بدون وقفه (gapless) بین قطعه‌ها، شیافل، تکرار (همه / یک قطعه)،
الگوی درخواست دقیق (sample-accurate)، کنترل صف پخش (پخش بعدی، افزودن به صف، حذف، پاک کردن).
- **اکولایزر ده‌باند** با ده پریست (راک، پاپ، کلاسیک، جز، الکترونیک و…) و ذخیره‌ی تنظیمات.
- **تایمر خواب** (۱۵ تا ۹۰ دقیقه) و **بازیابی نشست** — دفعه‌ی بعد همان‌جا که بودید ادامه می‌دهید.
- **ظاهر قابل تنظیم** — تم تیره و روشن، هفت رنگ تأکید یا رنگ دلخواه، و «رنگ تطبیقی» که
رنگ برنامه را از کاور آهنگ در حال پخش می‌گیرد.
- **یکپارچگی با ویندوز** — کلیدهای رسانه‌ی کیبورد و پنل صدا، نمایش عنوان، خواننده و کاور در
ویندوز (System Media Transport Controls).
- منوی راست‌کلیک همه‌جا، «نمایش در پوشه»، کشیدن و رها کردن فایل‌ها، اعلان‌های کوچک و
میان‌برهای کیبورد.

### میان‌برها

| کلید | کار |
| --- | --- |
| `Space` | پخش / توقف |
| `←` / `→` | ۵ ثانیه عقب / جلو |
| `↑` / `↓` | حجم صدا |
| `Ctrl + ←` / `Ctrl + →` | قطعه‌ی قبلی / بعدی |
| `L` | افزودن به علاقه‌مندی‌ها |
| `Q` | صف پخش |
| `E` | اکولایزر |
| `/` | جست‌وجو |
| `Esc` | بستن پنل‌ها و منوها |

### فرمت‌های پشتیبانی‌شده

MP3، MP2، MP1، FLAC، WAV (۸ تا ۳۲ بیت و ۳۲ بیت float، شامل RF64)، Ogg Vorbis،
AAC در M4A/M4B/MP4 یا ADTS، ALAC و AIFF.

Opus، WMA، APE، WavPack و DSD پشتیبانی نمی‌شوند.

### محل داده‌ها

تنظیمات، کتابخانه و کش کاورها در `%LOCALAPPDATA%\Nava` نگه‌داری می‌شوند. برای حالت
**قابل‌حمل** (portable) یک فایل خالی با نام `portable` کنار `nava.exe` بسازید؛ همه‌چیز در
پوشه‌ی `data` در همان محل ذخیره می‌شود. متغیر محیطی `NAVA_DATA_DIR` هم مسیر داده‌ها را
مستقیماً تعیین می‌کند.

### ویندوزهای پشتیبانی‌شده

ویندوز ۱۰ و ۱۱ (۶۴ بیتی).

### ساخت از سورس

به Rust نسخه‌ی ۱٫۸۸ یا جدیدتر و ابزار MSVC (Build Tools برای Visual Studio با
«Desktop development with C++») نیاز دارید:

```powershell
git clone <this repository>
cd nava
cargo build --release
# خروجی: target\release\nava.exe
```

---

## English

**Nava** is a modern, minimalist music player for Windows that runs entirely on your
machine: no account, no network, no ads. It is written in Rust on top of the
[iced](https://iced.rs) toolkit; audio is decoded with symphonia and played through cpal
with sample-accurate, gapless playback.

### Getting started

1. Run `nava.exe`. On first launch, pick the folder (or folders) that contain your music.
2. Nava scans the library and builds its indexes. Later scans only re-read files that
   changed, so they finish in a blink.
3. Press play.

### Features

- **A smart library** — tag reading (title, artist, album, genre, year, track/disc),
  embedded cover art, parallel incremental folder scans, sorting and instant search.
- **Browse from every angle** — songs, albums, artists, genres (rock, metal, classical…),
  years, favorites, recently added and recently played, each with its own page.
- **Playlists** — create, rename, delete, add/remove tracks, reorder, and bulk-add from
  the context menu.
- **Serious playback** — gapless transitions, shuffle, repeat (all / one), sample-accurate
  seeking and full control over the play queue (play next, add to queue, remove, clear).
- **Ten-band equalizer** with ten presets (rock, pop, classical, jazz, electronic…) and
  persistent settings.
- **Sleep timer** (15–90 minutes) and **session restore** — the next launch continues
  exactly where you left off.
- **A look of its own** — dark and light themes, seven accent colours or a custom one, and
  an "adaptive colour" option that tints the interface from the current album's cover.
- **Windows integration** — media keys and the volume fly-out control playback, and the
  track's title, artist and cover appear in the System Media Transport Controls.
- Context menus everywhere, "show in folder", drag & drop, toasts and keyboard shortcuts.

### Keyboard shortcuts

| Key | Action |
| --- | --- |
| `Space` | Play / pause |
| `←` / `→` | Seek 5 s back / forward |
| `↑` / `↓` | Volume |
| `Ctrl + ←` / `Ctrl + →` | Previous / next track |
| `L` | Toggle favorite |
| `Q` | Queue panel |
| `E` | Equalizer |
| `/` | Focus search |
| `Esc` | Close panels and menus |

### Supported formats

MP3, MP2, MP1, FLAC, WAV (8–32 bit and 32-bit float, including RF64), Ogg Vorbis, AAC in
M4A/M4B/MP4 or ADTS, ALAC and AIFF.

Opus, WMA, APE, WavPack and DSD are not supported.

### Where data lives

Settings, the library and the cover cache are stored in `%LOCALAPPDATA%\Nava`. For a
**portable** setup, create an empty file named `portable` next to `nava.exe`; everything is
then stored in a `data` folder beside it. The `NAVA_DATA_DIR` environment variable also
sets the data directory directly.

### Supported systems

Windows 10 and 11, 64-bit.

### Building from source

You need Rust 1.88 or newer and the MSVC build tools (Visual Studio Build Tools with
"Desktop development with C++"):

```powershell
git clone <this repository>
cd nava
cargo build --release
# output: target\release\nava.exe
```

On Linux, install the usual GUI dependencies (`libxkbcommon-x11-0`, `libasound2-dev`,
`pkg-config`) and build with `cargo build --release`.

### Development tools

| Tool | Purpose |
| --- | --- |
| `scripts/make_demo_library.sh` | Generates a 50-track demo library with tags and covers (needs ffmpeg) |
| `NAVA_SCREENSHOT_DIR=<dir>` | Starts a guided tour that saves a screenshot of every screen and exits |
| `NAVA_PACE_OUTPUT=1` | Paces the audio callback for clockless devices (used by engine tests on a null device) |
| `NAVA_DEMO_DIR=<dir>` | Enables the ignored `library_scan` integration test |
| `NAVA_FORMATS_DIR=<dir>` | Enables the ignored `formats` test that decodes every sample in a folder |
| `scripts/make_icon.py` | Re-renders the application icon (needs Pillow) |

The Windows build embeds an application manifest (Common Controls v6, per-monitor DPI
awareness, long-path support) and the icon through `build.rs`; the manifest is what
lets the file dialogs use `TaskDialogIndirect`, so a build without it will not start.

```bash
cargo test --no-default-features --lib
NAVA_PACE_OUTPUT=1 cargo test --no-default-features --test engine
```

### Project layout

```
src/audio/      decoder (symphonia + rubato), 10-band EQ, engine with a lock-free ring buffer
src/library/    tag reading, parallel scanner, indexes (albums, artists, genres, years), art cache
src/platform/   OS media controls (Windows SMTC)
src/config/     settings, session and data paths
src/ui/         iced application: views, widgets, theme and player state
```

### Licences

Nava is released under the MIT licence. It bundles the
[Inter](https://github.com/rsms/inter) typeface (SIL Open Font License 1.1) and
[Lucide](https://lucide.dev) icons (ISC licence); see `assets/fonts/LICENSE-Inter.txt`
and `assets/icons/LICENSE-Lucide.txt`.

