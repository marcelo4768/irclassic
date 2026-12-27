use data::appearance::theme::FontStyle;
use data::config;
use hashbrown::HashMap;
use iced::font;
use iced::widget::text::LineHeight;
use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::{LazyLock, RwLock};

pub static PRIMARY: Font = Font::new(false, false);
pub static PRIMARY_BOLD: Font = Font::new(true, false);
pub static PRIMARY_ITALICS: Font = Font::new(false, true);
pub static PRIMARY_BOLD_ITALICS: Font = Font::new(true, true);
pub static CODE: Font = Font::new(false, false);
pub static CODE_BOLD: Font = Font::new(true, false);
pub static CODE_ITALICS: Font = Font::new(false, true);
pub static CODE_BOLD_ITALICS: Font = Font::new(true, true);
pub static ICON: LazyLock<iced::Font> =
    LazyLock::new(|| iced::Font::with_family("halloy-icons"));
pub const MESSAGE_MARKER_FONT_SCALE: f32 = 1.33;

const WIDTH_CACHE_CAPACITY: usize = 4096;

thread_local! {
    static WIDTHS: RefCell<HashMap<u32, HashMap<String, f32>>> =
        RefCell::new(HashMap::new());
    static MESSAGE_MARKER_WIDTHS: RefCell<HashMap<u32, f32>> =
        RefCell::new(HashMap::new());
}

#[derive(Debug)]
pub struct Font {
    bold: bool,
    italics: bool,
    inner: RwLock<Option<iced::Font>>,
}

impl Clone for Font {
    fn clone(&self) -> Self {
        Self {
            bold: self.bold,
            italics: self.italics,
            inner: RwLock::new(*self.inner.read().unwrap()),
        }
    }
}

impl Font {
    const fn new(bold: bool, italics: bool) -> Self {
        Self {
            bold,
            italics,
            inner: RwLock::new(None),
        }
    }

    fn set(
        &self,
        font: iced::Font,
        stretch: font::Stretch,
        weight: font::Weight,
        bold_weight: font::Weight,
    ) {
        let weight = if self.bold { bold_weight } else { weight };
        let style = if self.italics {
            font::Style::Italic
        } else {
            font::Style::Normal
        };

        *self.inner.write().unwrap() = Some(iced::Font {
            stretch,
            weight,
            style,
            ..font
        });
    }
}

impl From<Font> for iced::Font {
    fn from(value: Font) -> Self {
        value.inner.read().unwrap().expect("font is set on startup")
    }
}

pub fn line_height(config: &config::Font) -> LineHeight {
    config
        .line_height
        .map(LineHeight::Relative)
        .unwrap_or_default()
}

fn default_font() -> iced::Font {
    if crate::screen::dashboard::terminal_skin_enabled() {
        iced::Font::with_family("Courier New")
    } else {
        iced::Font::with_family("Cantarell")
    }
}

pub fn set(config: &config::Font) {
    let font = config.family.as_ref().map_or_else(default_font, |family| {
        let leaked: &'static str =
            Box::leak(family.trim().to_string().into_boxed_str());
        iced::Font::with_family(leaked)
    });
    let code_font = config.code.as_ref().map_or(font, |family| {
        let leaked: &'static str =
            Box::leak(family.trim().to_string().into_boxed_str());
        iced::Font::with_family(leaked)
    });

    let bold_weight = config.bold_weight.unwrap_or(match config.weight {
        font::Weight::Thin => font::Weight::Normal,
        font::Weight::ExtraLight => font::Weight::Medium,
        font::Weight::Light => font::Weight::Semibold,
        font::Weight::Normal => font::Weight::Bold,
        font::Weight::Medium => font::Weight::ExtraBold,
        font::Weight::Semibold
        | font::Weight::Bold
        | font::Weight::ExtraBold
        | font::Weight::Black => font::Weight::Black,
    });

    PRIMARY.set(font, config.stretch, config.weight, bold_weight);
    PRIMARY_BOLD.set(font, config.stretch, config.weight, bold_weight);
    PRIMARY_ITALICS.set(font, config.stretch, config.weight, bold_weight);
    PRIMARY_BOLD_ITALICS.set(font, config.stretch, config.weight, bold_weight);
    CODE.set(code_font, config.stretch, config.weight, bold_weight);
    CODE_BOLD.set(code_font, config.stretch, config.weight, bold_weight);
    CODE_ITALICS.set(code_font, config.stretch, config.weight, bold_weight);
    CODE_BOLD_ITALICS.set(
        code_font,
        config.stretch,
        config.weight,
        bold_weight,
    );
    WIDTHS.with_borrow_mut(|w| w.clear());
}

/// Force every text role to the platform monospace family. Used by the
/// terminal skin; restore the configured font with [`set`] afterwards.
#[allow(dead_code)]
pub fn set_monospace() {
    let mono = font::Font::MONOSPACE;

    PRIMARY.set(
        mono,
        font::Stretch::Normal,
        font::Weight::Normal,
        font::Weight::Bold,
    );
    PRIMARY_BOLD.set(
        mono,
        font::Stretch::Normal,
        font::Weight::Normal,
        font::Weight::Bold,
    );
    PRIMARY_ITALICS.set(
        mono,
        font::Stretch::Normal,
        font::Weight::Normal,
        font::Weight::Bold,
    );
    PRIMARY_BOLD_ITALICS.set(
        mono,
        font::Stretch::Normal,
        font::Weight::Normal,
        font::Weight::Bold,
    );
    CODE.set(
        mono,
        font::Stretch::Normal,
        font::Weight::Normal,
        font::Weight::Bold,
    );
    CODE_BOLD.set(
        mono,
        font::Stretch::Normal,
        font::Weight::Normal,
        font::Weight::Bold,
    );
    CODE_ITALICS.set(
        mono,
        font::Stretch::Normal,
        font::Weight::Normal,
        font::Weight::Bold,
    );
    CODE_BOLD_ITALICS.set(
        mono,
        font::Stretch::Normal,
        font::Weight::Normal,
        font::Weight::Bold,
    );
    WIDTHS.with_borrow_mut(|w| w.clear());
}

pub fn load() -> Vec<Cow<'static, [u8]>> {
    vec![
        include_bytes!("../fonts/Cantarell-Regular.ttf")
            .as_slice()
            .into(),
        include_bytes!("../fonts/Cantarell-Bold.ttf")
            .as_slice()
            .into(),
        include_bytes!("../fonts/CourierNew-Regular.ttf")
            .as_slice()
            .into(),
        include_bytes!("../fonts/CourierNew-Bold.ttf")
            .as_slice()
            .into(),
        #[cfg(feature = "iosevka-font")]
        include_bytes!("../fonts/iosevka-term-regular.ttf")
            .as_slice()
            .into(),
        #[cfg(feature = "iosevka-font")]
        include_bytes!("../fonts/iosevka-term-bold.ttf")
            .as_slice()
            .into(),
        #[cfg(feature = "iosevka-font")]
        include_bytes!("../fonts/iosevka-term-italic.ttf")
            .as_slice()
            .into(),
        #[cfg(feature = "iosevka-font")]
        include_bytes!("../fonts/iosevka-term-light.ttf")
            .as_slice()
            .into(),
        #[cfg(feature = "iosevka-font")]
        include_bytes!("../fonts/iosevka-term-semibold.ttf")
            .as_slice()
            .into(),
        #[cfg(feature = "iosevka-font")]
        include_bytes!("../fonts/iosevka-term-lightitalic.ttf")
            .as_slice()
            .into(),
        include_bytes!("../fonts/halloy-icons.ttf")
            .as_slice()
            .into(),
    ]
}

pub fn width_from_str(text: &str, config: &config::Font) -> f32 {
    let size = config.size.map_or(crate::theme::TEXT_SIZE, f32::from);

    WIDTHS.with_borrow_mut(|widths| {
        let widths = widths.entry(size.to_bits()).or_default();

        if let Some(width) = widths.get(text) {
            return *width;
        }

        if widths.len() >= WIDTH_CACHE_CAPACITY {
            widths.clear();
        }

        let width = measure_width(text, size);
        widths.insert(text.to_owned(), width);
        width
    })
}

fn measure_width(text: &str, size: f32) -> f32 {
    use iced::advanced::graphics::text::Paragraph;
    use iced::advanced::text::{self, Paragraph as _, Text};
    use iced::{Size, alignment};

    Paragraph::with_text(Text {
        content: text,
        bounds: Size::INFINITE,
        size: size.into(),
        line_height: LineHeight::default(),
        font: PRIMARY.clone().into(),
        align_x: text::Alignment::Right,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::default(),
        ellipsis: text::Ellipsis::default(),
        hint_factor: None,
    })
    .min_bounds()
    .width
}

pub fn width_of_message_marker(config: &config::Font) -> f32 {
    let font_size = config.size.map_or(crate::theme::TEXT_SIZE, f32::from)
        * MESSAGE_MARKER_FONT_SCALE;

    MESSAGE_MARKER_WIDTHS.with_borrow_mut(|widths| {
        *widths
            .entry(font_size.to_bits())
            .or_insert_with(|| measure_message_marker(font_size))
    })
}

fn measure_message_marker(font_size: f32) -> f32 {
    use iced::advanced::graphics::text::Paragraph;
    use iced::advanced::text::{self, Paragraph as _, Text};
    use iced::{Size, alignment};

    Paragraph::with_text(Text {
        content: "\u{E000}",
        bounds: Size::INFINITE,
        size: font_size.into(),
        line_height: LineHeight::default(),
        font: *ICON,
        align_x: text::Alignment::Right,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Basic,
        wrapping: text::Wrapping::default(),
        ellipsis: text::Ellipsis::default(),
        hint_factor: None,
    })
    .min_bounds()
    .width
}

pub fn get(font_style: FontStyle) -> Font {
    match font_style {
        FontStyle::Normal => PRIMARY.clone(),
        FontStyle::Bold => PRIMARY_BOLD.clone(),
        FontStyle::Italic => PRIMARY_ITALICS.clone(),
        FontStyle::ItalicBold => PRIMARY_BOLD_ITALICS.clone(),
    }
}

pub fn get_code(font_style: FontStyle) -> Font {
    match font_style {
        FontStyle::Normal => CODE.clone(),
        FontStyle::Bold => CODE_BOLD.clone(),
        FontStyle::Italic => CODE_ITALICS.clone(),
        FontStyle::ItalicBold => CODE_BOLD_ITALICS.clone(),
    }
}

pub fn available_system_families(limit: usize) -> Vec<String> {
    let mut db = iced::advanced::graphics::text::font_system()
        .write()
        .expect("font system lock");
    let raw = db.raw();

    let excluded = [
        "icon",
        "cursor",
        "emoji",
        "awesome",
        "math",
        "symbol",
        "dingbat",
        "webdings",
        "wingdings",
        "braille",
        "syriac",
        "estrangelo",
        "arabic",
        "cjk",
        "noto serif",
        "noto sans cjk",
        "noto sans jp",
        "noto sans kr",
        "noto sans sc",
        "noto sans tc",
        "noto sans hk",
        "noto color",
        "noto music",
        "noto nastaliq",
        "noto kufi",
        "noto naskh",
        "noto sans display",
        "noto sans ui",
        "noto sans armenian",
        "noto sans bengali",
        "noto sans devanagari",
        "noto sans ethiopic",
        "noto sans georgian",
        "noto sans gujarati",
        "noto sans gurmukhi",
        "noto sans hebrew",
        "noto sans kannada",
        "noto sans khmer",
        "noto sans lao",
        "noto sans malayalam",
        "noto sans myanmar",
        "noto sans oriya",
        "noto sans sinhala",
        "noto sans tamil",
        "noto sans telugu",
        "noto sans thai",
        "noto sans tibetan",
        "lohit",
        "padauk",
        "abyssinica",
        "kacst",
        "khmer",
        "lao",
        "tibetan",
        "nakula",
        "sahadeva",
        "samyak",
        "sarai",
        "chandas",
        "gargi",
        "kalimati",
        "mukti",
        "pothana",
        "rachana",
        "raghu",
        "saab",
        "suruma",
        "utkal",
        "vemana",
        "c059",
        "d050000l",
        "n019",
        "n021",
        "n022",
        "p052",
        "z003",
        "urw",
        "nimbus",
        "century schoolbook",
        "condensed",
        "narrow",
        "extended",
        "light",
        "thin",
        "black",
        "heavy",
        "extralight",
        "semibold",
        "extrabold",
        "medium",
        "bold",
        "italic",
        "oblique",
        "book",
        "demi",
        "powerline",
        "nerd font",
        "icomoon",
        "goha-",
        "fallback",
        ".pcf",
        ".bdf",
    ];

    let mut families: Vec<String> = raw
        .db()
        .faces()
        .filter(|face| {
            face.weight.0 == 400 && format!("{:?}", face.style) == "Normal"
        })
        .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
        .filter(|name| {
            let trimmed = name.trim();
            let lower = trimmed.to_ascii_lowercase();
            !trimmed.is_empty()
                && !trimmed.starts_with('.')
                && trimmed.chars().all(|c| c.is_ascii_graphic() || c == ' ')
                && !excluded.iter().any(|bad| lower.contains(bad))
        })
        .collect();

    let preferred = [
        "Comic Sans MS",
        "Inter",
        "Cantarell",
        "Adwaita Sans",
        "Noto Sans",
        "Roboto",
        "Segoe UI",
        "Ubuntu",
        "DejaVu Sans",
        "Liberation Sans",
        "IBM Plex Sans",
        "Fira Sans",
        "Source Sans 3",
        "Open Sans",
        "Lato",
        "Montserrat",
        "Poppins",
        "Nunito",
        "Quicksand",
        "Rubik",
        "Work Sans",
        "JetBrains Mono",
        "Fira Code",
        "Cascadia Code",
        "Hack",
        "Ubuntu Mono",
        "Iosevka Term",
    ];

    families.sort_by(|a, b| {
        let pa = preferred.iter().position(|p| p.eq_ignore_ascii_case(a));
        let pb = preferred.iter().position(|p| p.eq_ignore_ascii_case(b));
        match (pa, pb) {
            (Some(ia), Some(ib)) => ia.cmp(&ib),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()),
        }
    });
    families.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    families.truncate(limit);
    families
}
