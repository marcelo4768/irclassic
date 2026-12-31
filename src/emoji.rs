use hashbrown::HashSet;
use strsim::jaro_winkler;

struct SearchMatch {
    emoji: &'static emojis::Emoji,
    shortcode: String,
    similarity: f64,
}

pub fn matching_emojis(query: &str) -> Vec<&'static emojis::Emoji> {
    if query.is_empty() {
        return emojis::iter().collect();
    }

    let mut seen = HashSet::new();

    search_matches(query)
        .into_iter()
        .filter_map(|matched| {
            seen.insert(matched.emoji.as_str()).then_some(matched.emoji)
        })
        .collect()
}

const SPANISH_EMOJI_TERMS: &[(&str, &[&str])] = &[
    ("amor", &["heart", "love"]),
    ("corazon", &["heart"]),
    ("feliz", &["smile", "grin", "happy", "joy"]),
    ("alegre", &["smile", "grin", "happy", "joy"]),
    ("risa", &["laugh", "joy", "grin"]),
    ("sonrisa", &["smile"]),
    ("triste", &["sad", "cry", "pensive", "disappointed"]),
    ("llorar", &["cry", "sob"]),
    ("llanto", &["cry"]),
    ("enojado", &["angry", "rage"]),
    ("enfadado", &["angry", "rage"]),
    ("sorpresa", &["surprised", "astonished"]),
    ("asustado", &["fear", "scream"]),
    ("dormir", &["sleep", "zzz"]),
    ("sueno", &["sleep", "zzz"]),
    ("beso", &["kiss"]),
    ("abrazo", &["hug"]),
    ("mano", &["hand", "wave", "thumbs"]),
    ("pulgar", &["thumbs"]),
    ("ojo", &["eye"]),
    ("fuego", &["fire", "flame"]),
    ("estrella", &["star"]),
    ("sol", &["sun"]),
    ("luna", &["moon"]),
    ("nube", &["cloud"]),
    ("lluvia", &["rain"]),
    ("nieve", &["snow", "snowflake"]),
    ("agua", &["water", "droplet"]),
    ("flor", &["flower", "rose", "blossom"]),
    ("arbol", &["tree"]),
    ("perro", &["dog"]),
    ("gato", &["cat"]),
    ("raton", &["mouse"]),
    ("oso", &["bear"]),
    ("pajaro", &["bird"]),
    ("pez", &["fish"]),
    ("caballo", &["horse"]),
    ("vaca", &["cow"]),
    ("oveja", &["sheep"]),
    ("mono", &["monkey"]),
    ("comida", &["food", "eat"]),
    ("hamburguesa", &["hamburger"]),
    ("pizza", &["pizza"]),
    ("cafe", &["coffee"]),
    ("cerveza", &["beer"]),
    ("vino", &["wine"]),
    ("fruta", &["fruit", "apple", "banana", "cherry"]),
    ("manzana", &["apple"]),
    ("platano", &["banana"]),
    ("pastel", &["cake", "birthday"]),
    ("regalo", &["gift", "present"]),
    ("dinero", &["money", "dollar"]),
    ("coche", &["car", "automobile"]),
    ("auto", &["car"]),
    ("avion", &["airplane", "plane"]),
    ("tren", &["train"]),
    ("barco", &["ship", "boat"]),
    ("casa", &["house", "home"]),
    ("edificio", &["building"]),
    ("musica", &["music", "musical"]),
    ("reloj", &["clock", "watch"]),
    ("telefono", &["phone", "telephone"]),
    ("computadora", &["computer", "laptop"]),
    ("libro", &["book"]),
    ("lapiz", &["pencil"]),
    ("correo", &["email", "envelope", "mail"]),
    ("mensaje", &["speech", "message"]),
    ("bandera", &["flag"]),
    ("check", &["check"]),
    ("equis", &["cross"]),
    ("prohibido", &["prohibited", "no entry"]),
    ("peligro", &["warning"]),
    ("basura", &["wastebasket", "trash"]),
    ("herramienta", &["tool", "wrench", "hammer"]),
    ("llave", &["key"]),
    ("candado", &["lock"]),
    ("fiesta", &["party", "celebrate"]),
    ("enfermo", &["sick", "thermometer"]),
    ("guino", &["wink"]),
    ("lengua", &["tongue"]),
    ("pensando", &["thinking"]),
    ("serio", &["neutral"]),
    ("dormido", &["sleeping"]),
    ("muerto", &["skull"]),
    ("fantasma", &["ghost"]),
    ("robot", &["robot"]),
    ("extraterrestre", &["alien"]),
    ("payaso", &["clown"]),
    ("diablo", &["imp", "devil"]),
    ("angel", &["angel"]),
    ("cara", &["face"]),
    ("persona", &["person"]),
    ("hombre", &["man"]),
    ("mujer", &["woman"]),
    ("nino", &["child", "boy", "girl"]),
    ("familia", &["family"]),
    ("pareja", &["couple", "hearts"]),
    ("animal", &["animal"]),
    ("viaje", &["travel", "airplane", "map"]),
    ("deporte", &["sport", "soccer", "ball"]),
    ("futbol", &["soccer"]),
    ("balon", &["ball"]),
    ("trofeo", &["trophy"]),
    ("medalla", &["medal"]),
    ("corona", &["crown"]),
    ("joya", &["gem"]),
    ("camara", &["camera"]),
    ("foto", &["camera", "photo"]),
    ("video", &["camera", "video"]),
    ("juego", &["game"]),
    ("carta", &["card", "playing"]),
    ("idioma", &["speech"]),
    ("simbolo", &["symbol"]),
    ("signo", &["sign"]),
    ("advertencia", &["warning"]),
    ("reciclaje", &["recycle"]),
    ("paz", &["peace"]),
    ("oracion", &["folded hands"]),
    ("gracias", &["folded hands"]),
    ("si", &["check"]),
    ("no", &["cross", "prohibited"]),
];

fn normalize_search_text(input: &str) -> String {
    input
        .trim()
        .trim_matches(':')
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

pub fn matching_emojis_bilingual(query: &str) -> Vec<&'static emojis::Emoji> {
    let normalized = normalize_search_text(query);
    if normalized.is_empty() {
        return emojis::iter().collect();
    }

    let mut seen = HashSet::new();
    let mut results = Vec::new();

    let mut add_matches = |matches: Vec<SearchMatch>| {
        for matched in matches {
            if seen.insert(matched.emoji.as_str()) {
                results.push(matched.emoji);
            }
        }
    };

    add_matches(search_matches(&normalized));

    for (spanish, english_terms) in SPANISH_EMOJI_TERMS {
        let spanish = normalize_search_text(spanish);
        let spanish_len = spanish.chars().count();
        let matches_term = normalized == spanish
            || (spanish_len > 2 && normalized.contains(&spanish))
            || (spanish_len > 2
                && normalized.chars().count() >= 2
                && spanish.starts_with(&normalized));
        if matches_term {
            for term in *english_terms {
                add_matches(search_matches(&normalize_search_text(term)));
            }
        }
    }

    results
}

pub fn matching_shortcodes(query: &str) -> Vec<String> {
    search_matches(query)
        .into_iter()
        .map(|matched| matched.shortcode)
        .collect()
}

pub fn get_by_shortcode(shortcode: &str) -> Option<&'static emojis::Emoji> {
    emojis::get_by_shortcode(shortcode).or_else(|| {
        emojis::iter().find(|e| {
            e.shortcodes().next().is_none()
                && synthetic_shortcode(e) == shortcode
        })
    })
}

/// Newer emoji have no shortcodes in the upstream crate. They get a
/// synthetic shortcode derived from their Unicode name.
fn synthetic_shortcode(emoji: &emojis::Emoji) -> String {
    emoji.name().to_lowercase().replace(' ', "_")
}

fn shortcodes_for(emoji: &emojis::Emoji) -> Vec<String> {
    let real: Vec<_> = emoji.shortcodes().map(str::to_string).collect();
    if real.is_empty() {
        vec![synthetic_shortcode(emoji)]
    } else {
        real
    }
}

fn search_matches(query: &str) -> Vec<SearchMatch> {
    let mut filtered = Vec::new();

    for emoji in emojis::iter() {
        let shortcodes = shortcodes_for(emoji);

        let mut any_matched = false;
        for shortcode in &shortcodes {
            if shortcode.contains(query) {
                filtered.push(SearchMatch {
                    similarity: jaro_winkler(query, shortcode),
                    shortcode: shortcode.clone(),
                    emoji,
                });
                any_matched = true;
            }
        }

        // Fall back to name search when no shortcode matched, using the first shortcode
        if !any_matched {
            let name = emoji.name();
            if name.to_lowercase().contains(query) {
                filtered.push(SearchMatch {
                    similarity: jaro_winkler(query, name),
                    shortcode: shortcodes[0].clone(),
                    emoji,
                });
            }
        }
    }

    filtered.sort_by(|a, b| b.similarity.total_cmp(&a.similarity));
    filtered
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Category {
    #[default]
    Recent,
    Smileys,
    People,
    Animals,
    Food,
    Travel,
    Activities,
    Objects,
    Symbols,
}

impl Category {
    pub const ALL: [Self; 8] = [
        Self::Smileys,
        Self::People,
        Self::Animals,
        Self::Food,
        Self::Travel,
        Self::Activities,
        Self::Objects,
        Self::Symbols,
    ];

    pub fn icon(self) -> &'static str {
        match self {
            Self::Recent => "🕒",
            Self::Smileys => "😀",
            Self::People => "👋",
            Self::Animals => "🐱",
            Self::Food => "🍔",
            Self::Travel => "✈️",
            Self::Activities => "⚽",
            Self::Objects => "💡",
            Self::Symbols => "❤️",
        }
    }

    pub fn group(self) -> Option<emojis::Group> {
        match self {
            Self::Recent => None,
            Self::Smileys => Some(emojis::Group::SmileysAndEmotion),
            Self::People => Some(emojis::Group::PeopleAndBody),
            Self::Animals => Some(emojis::Group::AnimalsAndNature),
            Self::Food => Some(emojis::Group::FoodAndDrink),
            Self::Travel => Some(emojis::Group::TravelAndPlaces),
            Self::Activities => Some(emojis::Group::Activities),
            Self::Objects => Some(emojis::Group::Objects),
            Self::Symbols => Some(emojis::Group::Symbols),
        }
    }
}

pub fn emojis_by_category(category: Category) -> Vec<&'static emojis::Emoji> {
    match category.group() {
        Some(group) => group.emojis().collect(),
        None => Vec::new(),
    }
}

pub fn emoji_to_emoticon(emoji: &emojis::Emoji) -> &'static str {
    let s = emoji.as_str().trim_end_matches('\u{fe0f}');
    match s {
        // Smileys & Emotion
        "😀" | "😃" | "😄" | "😁" | "🙂" | "😊" | "☺️" | "☺" => {
            ":)"
        }
        "😂" | "🤣" | "😆" => ":D",
        "😉" => ";)",
        "😍" | "🥰" | "😘" | "😗" | "😙" | "😚" => ":*",
        "😛" | "😜" | "😝" | "🤪" => ":P",
        "😎" | "🤓" => "B)",
        "😢" | "😭" | "😿" => ":'(",
        "😞" | "😔" | "😟" | "🙁" | "☹️" | "☹" | "😥" | "😓" => {
            ":("
        }
        "😠" | "😡" | "🤬" => ">:(",
        "😮" | "😯" | "😲" | "😦" | "😧" | "😱" => ":O",
        "😐" | "😑" | "😶" => ":|",
        "😕" | "🫤" | "😒" | "🙄" => ":/",
        "😇" => "O:)",
        "😈" | "👿" => ">:)",
        "😴" | "😪" | "🥱" => "(-_-)zzZ",
        "🤢" | "🤮" => ":X",
        "😷" => ":[#]",
        "🤔" | "🧐" => ":-?",
        "😳" | "🥺" => ":$",
        "😬" => ":E",
        "🤗" => "\\o/",
        // People & Gestures
        "👍" | "👍🏻" | "👍🏼" | "👍🏽" | "👍🏾" | "👍🏿" => {
            "(y)"
        }
        "👎" | "👎🏻" | "👎🏼" | "👎🏽" | "👎🏾" | "👎🏿" => {
            "(n)"
        }
        "👋" | "🙋" | "🙋‍♂️" | "🙋‍♀️" => "o/",
        "👏" => "*clap*",
        "🙏" | "🤝" => "_/\\_",
        "💪" => "ᕙ(`▿´)ᕗ",
        "✌️" | "✌" => "V",
        "👌" => "(ok)",
        "🤷" | "🤷‍♂️" | "🤷‍♀️" => "¯\\_(ツ)_/¯",
        // Animals
        "🐱" | "😺" | "😸" | "😹" | "😻" | "😼" | "😽" | "🐈" => {
            "=^.^="
        }
        "🐶" | "🐕" => ":o3",
        "🐻" => "ʕ•ᴥ•ʔ",
        "🐟" | "🐠" | "🐡" => "><>",
        "🐧" => "<(\")",
        "🐷" | "🐖" => "(^oo^)",
        // Food & Drink
        "☕" | "🍵" => "c[_]",
        "🍺" | "🍻" => "[_]D",
        "🍕" => "<|:",
        "🍰" | "🎂" => "[iii]",
        // Travel & Places
        "✈️" | "✈" => "--^--",
        "🚗" | "🚙" => "o-o",
        "🚀" => "===>",
        "☀️" | "☀" => "\\o/",
        "🌙" | "🌛" | "🌜" => "(|",
        "⭐" | "🌟" => "(*)",
        "🔥" => "(~)",
        // Activities
        "⚽" | "🏀" | "🎾" => "(o)",
        "🎵" | "🎶" => "♪♫",
        "🎮" => "[+..::]",
        "🏆" => "\\_/",
        // Objects
        "💡" => "(i)",
        "💻" | "🖥️" | "🖥" => "[_]",
        "📱" | "☎️" | "☎" => "[#]",
        "📷" | "📸" => "[o]",
        "🔒" | "🔐" => "[x]",
        "🔓" => "[ ]",
        "✉️" | "✉" | "📧" => "[@]",
        "💣" => "@~",
        // Symbols & Hearts
        "❤️" | "❤" | "🧡" | "💛" | "💚" | "💙" | "💜" | "🖤" | "🤍" | "🤎"
        | "💖" | "💗" | "💓" | "💞" | "💕" | "💘" => "<3",
        "💔" => "</3",
        "✅" | "✔️" | "✔" => "[✓]",
        "❌" | "✖️" | "✖" | "❎" => "[x]",
        "⚠️" | "⚠" => "/!\\",
        "❓" | "❔" => "(?)",
        "❗" | "❕" => "(!)",
        "💯" => "100%",
        _ => match emoji.group() {
            emojis::Group::SmileysAndEmotion => ":)",
            emojis::Group::PeopleAndBody => "\\o/",
            emojis::Group::AnimalsAndNature => "=^.^=",
            emojis::Group::FoodAndDrink => "c[_]",
            emojis::Group::TravelAndPlaces => "(*)",
            emojis::Group::Activities => "♪",
            emojis::Group::Objects => "[*]",
            emojis::Group::Symbols => "<3",
            _ => ":)",
        },
    }
}

pub fn emoticons_by_category(category: Category) -> Vec<&'static str> {
    match category {
        Category::Recent => Vec::new(),
        Category::Smileys => vec![
            ":)", ":D", ";)", ":*", ":P", "B)", ":'(", ":(", ">:(", ":O", ":|",
            ":/", "O:)", ">:)", "(-_-)zzZ", ":X", ":-?", ":$", "\\o/", "^_^",
        ],
        Category::People => vec![
            "(y)",
            "(n)",
            "o/",
            "*clap*",
            "_/\\_",
            "V",
            "(ok)",
            "¯\\_(ツ)_/¯",
            "(^_^)b",
            "<('.'<)",
            "(>'.')>",
            "(o_o)",
        ],
        Category::Animals => vec![
            "=^.^=",
            ":o3",
            "ʕ•ᴥ•ʔ",
            "><>",
            "<(\")",
            "(^oo^)",
            "/)\\",
            "(:)",
        ],
        Category::Food => {
            vec!["c[_]", "[_]D", "<|:", "[iii]", "(o)", "~(_^_)", "oOo"]
        }
        Category::Travel => {
            vec!["--^--", "o-o", "===>", "\\o/", "(|", "(*)", "(~)", "/\\"]
        }
        Category::Activities => {
            vec!["(o)", "♪♫", "[+..::]", "\\_/", "o/\\o", "(#)", "@>-->--"]
        }
        Category::Objects => vec![
            "(i)", "[_]", "[#]", "[o]", "[x]", "[ ]", "[@]", "@~", "8-)", "[=]",
        ],
        Category::Symbols => vec![
            "<3", "</3", "[✓]", "[x]", "/!\\", "(?)", "(!)", "100%", "***",
            "<->",
        ],
    }
}

pub fn matching_emoticons(query: &str) -> Vec<&'static str> {
    let q = query.trim().to_ascii_lowercase();
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    if q.is_empty() {
        for cat in Category::ALL {
            for em in emoticons_by_category(cat) {
                if seen.insert(em) {
                    out.push(em);
                }
            }
        }
        return out;
    }

    for emoji in matching_emojis(&q) {
        let em = emoji_to_emoticon(emoji);
        if seen.insert(em) {
            out.push(em);
        }
    }

    for cat in Category::ALL {
        for em in emoticons_by_category(cat) {
            if em.to_ascii_lowercase().contains(&q) && seen.insert(em) {
                out.push(em);
            }
        }
    }

    out
}


