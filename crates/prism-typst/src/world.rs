//! Minimal in-memory `typst::World` backed by native Windows system fonts.
//!
//! Avoids bundling `typst-assets` fonts into the executable while still providing
//! full CJK, Latin, monospace, and OpenType Math (`Cambria Math`) coverage.

use std::path::{Path, PathBuf};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

/// Curated Windows system font files covering Latin UI, CJK, OpenType Math, and monospace.
const WINDOWS_FONT_FILES: &[&str] = &[
    // Latin UI sans-serif (Segoe UI)
    "segoeui.ttf",
    "segoeuib.ttf",
    "segoeuii.ttf",
    "segoeuiz.ttf",
    "segoeuisl.ttf",
    // OpenType Math & serif (Cambria + Cambria Math)
    "cambria.ttc",
    "cambriab.ttf",
    "cambriai.ttf",
    "cambriaz.ttf",
    // Monospace code (Consolas)
    "consola.ttf",
    "consolab.ttf",
    "consolai.ttf",
    "consolaz.ttf",
    // CJK sans-serif (Microsoft YaHei)
    "msyh.ttc",
    "msyhbd.ttc",
    "msyhl.ttc",
];

/// In-memory Typst compilation world with cached standard library and Windows fonts.
pub struct PrismTypstWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    main_source: Source,
    loaded_families: Vec<String>,
}

impl PrismTypstWorld {
    /// Initializes the Typst standard library and loads native Windows system fonts.
    pub fn new() -> Result<Self, String> {
        let fonts_dir = resolve_windows_fonts_dir();
        Self::from_font_dir(&fonts_dir)
    }

    /// Initializes the world by loading known system font files from `fonts_dir`.
    pub fn from_font_dir(fonts_dir: &Path) -> Result<Self, String> {
        let mut fonts = Vec::with_capacity(32);
        let mut loaded_families = Vec::new();

        for file_name in WINDOWS_FONT_FILES {
            let path = fonts_dir.join(file_name);
            let Ok(raw) = std::fs::read(&path) else {
                continue;
            };
            let bytes = Bytes::new(raw);
            for font in Font::iter(bytes) {
                let family = font.info().family.clone();
                if !loaded_families.iter().any(|f| f == &family) {
                    loaded_families.push(family);
                }
                fonts.push(font);
            }
        }

        if fonts.is_empty() {
            return Err(format!(
                "No usable system fonts found in {}",
                fonts_dir.display()
            ));
        }

        let book = FontBook::from_fonts(&fonts);
        let library = Library::default();
        let main_source = Source::detached(String::new());

        Ok(Self {
            library: LazyHash::new(library),
            book: LazyHash::new(book),
            fonts,
            main_source,
            loaded_families,
        })
    }

    /// Updates the main Typst source in-place to maximize incremental memoization.
    pub fn set_main_source(&mut self, text: &str) {
        self.main_source.replace(text);
    }

    /// Total number of loaded font faces (including weights/styles and TTC sub-faces).
    pub fn font_face_count(&self) -> usize {
        self.fonts.len()
    }

    /// Distinct font family names loaded into the font book.
    pub fn loaded_families(&self) -> &[String] {
        &self.loaded_families
    }
}

impl World for PrismTypstWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.main_source.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main_source.id() {
            Ok(self.main_source.clone())
        } else {
            Err(FileError::NotFound(PathBuf::from(format!("{id:?}"))))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main_source.id() {
            Ok(Bytes::from_string(self.main_source.text().to_owned()))
        } else {
            Err(FileError::NotFound(PathBuf::from(format!("{id:?}"))))
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        Datetime::from_ymd(2026, 1, 1)
    }
}

fn resolve_windows_fonts_dir() -> PathBuf {
    if let Ok(windir) = std::env::var("WINDIR") {
        let candidate = PathBuf::from(windir).join("Fonts");
        if candidate.is_dir() {
            return candidate;
        }
    }
    PathBuf::from(r"C:\Windows\Fonts")
}
