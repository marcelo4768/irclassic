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

#[allow(dead_code)]
pub fn category_for_emoji(emoji_str: &str) -> Option<Category> {
    let e = emojis::get(emoji_str)?;
    match e.group() {
        emojis::Group::SmileysAndEmotion => Some(Category::Smileys),
        emojis::Group::PeopleAndBody => Some(Category::People),
        emojis::Group::AnimalsAndNature => Some(Category::Animals),
        emojis::Group::FoodAndDrink => Some(Category::Food),
        emojis::Group::TravelAndPlaces => Some(Category::Travel),
        emojis::Group::Activities => Some(Category::Activities),
        emojis::Group::Objects => Some(Category::Objects),
        emojis::Group::Symbols => Some(Category::Symbols),
        _ => None,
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

#[allow(dead_code)]
pub fn category_for_emoticon(emoticon: &str) -> Option<Category> {
    Category::ALL
        .into_iter()
        .find(|&cat| emoticons_by_category(cat).contains(&emoticon))
}

#[allow(dead_code)]
pub fn transform_terminal_text(text: &str, show_emoticons: bool) -> String {
    use unicode_segmentation::UnicodeSegmentation;

    let mut out = String::with_capacity(text.len());
    let mut prev_was_replaced = false;

    for grapheme in text.graphemes(true) {
        let trimmed = grapheme.trim_end_matches('\u{fe0f}');
        let matched_emoji =
            emojis::get(grapheme).or_else(|| emojis::get(trimmed));

        if let Some(emoji) = matched_emoji {
            if show_emoticons {
                if !out.is_empty()
                    && !out.ends_with(char::is_whitespace)
                    && !prev_was_replaced
                {
                    out.push(' ');
                }
                out.push_str(emoji_to_emoticon(emoji));
                prev_was_replaced = true;
            }
        } else {
            if prev_was_replaced
                && !grapheme.chars().all(char::is_whitespace)
                && !out.ends_with(char::is_whitespace)
            {
                out.push(' ');
            }
            out.push_str(grapheme);
            prev_was_replaced = false;
        }
    }

    if !show_emoticons {
        let mut all_emoticons: Vec<&'static str> = Category::ALL
            .into_iter()
            .flat_map(emoticons_by_category)
            .collect();
        all_emoticons.sort_by_key(|e| std::cmp::Reverse(e.len()));
        all_emoticons.dedup();

        let words: Vec<String> = out
            .split(' ')
            .filter_map(|token| {
                let t = token.trim();
                if t.is_empty() {
                    return Some(String::new());
                }
                if all_emoticons.contains(&t) {
                    None
                } else {
                    Some(token.to_string())
                }
            })
            .collect();
        return words.join(" ").trim().to_string();
    }

    out
}
