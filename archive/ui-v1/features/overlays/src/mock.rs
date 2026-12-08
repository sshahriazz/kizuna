//! This crate's made-up data: the messages search looks through, the emoji
//! the picker offers, and people on the server who could be invited.
//! Fixed and invented (no real people, links or companies); people and
//! channels come from `client-core::mock`.

// ── search ──────────────────────────────────────────────────────────────────

/// Something attached to a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attachment {
    File(&'static str),
    Image(&'static str),
}

/// A message search can find.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Message {
    /// Unique, in posting order.
    pub id: u32,
    pub channel: &'static str,
    pub author: &'static str,
    /// Days before today (0: today).
    pub days_ago: u32,
    /// "09:12".
    pub time: &'static str,
    pub text: &'static str,
    pub attachment: Option<Attachment>,
}

impl Message {
    /// Whether the text holds a link.
    #[must_use]
    pub fn has_link(&self) -> bool {
        self.text.contains("https://")
    }

    #[must_use]
    pub fn has_file(&self) -> bool {
        matches!(self.attachment, Some(Attachment::File(_)))
    }

    #[must_use]
    pub fn has_image(&self) -> bool {
        matches!(self.attachment, Some(Attachment::Image(_)))
    }

    /// "Today 09:12", "Yesterday 16:40", "Monday 11:02", "Nov 20 15:00".
    #[must_use]
    pub fn when(&self) -> String {
        format!("{} {}", day_label(self.days_ago), self.time)
    }
}

/// "Today", "Yesterday", a weekday this week, else a date (today is
/// Thursday 3 December).
#[must_use]
pub fn day_label(days_ago: u32) -> String {
    const WEEK: [&str; 7] = [
        "Today",
        "Yesterday",
        "Tuesday",
        "Monday",
        "Sunday",
        "Saturday",
        "Friday",
    ];
    match days_ago {
        d if (d as usize) < WEEK.len() => WEEK[d as usize].to_owned(),
        d if d < 3 + 30 => format!("Nov {}", 33 - d),
        d => format!("Oct {}", (64_u32).saturating_sub(d).max(1)),
    }
}

const fn msg(
    id: u32,
    channel: &'static str,
    author: &'static str,
    days_ago: u32,
    time: &'static str,
    text: &'static str,
) -> Message {
    Message {
        id,
        channel,
        author,
        days_ago,
        time,
        text,
        attachment: None,
    }
}

const fn with(mut m: Message, attachment: Attachment) -> Message {
    m.attachment = Some(attachment);
    m
}

use Attachment::{File, Image};

/// Messages across channels, oldest first in each channel.
pub const MESSAGES: [Message; 62] = [
    // #announcements
    msg(
        1,
        "announcements",
        "elena",
        40,
        "09:00",
        "Security training is due by the end of the month. The link is in your inbox.",
    ),
    msg(
        2,
        "announcements",
        "ada",
        12,
        "10:30",
        "Kizuna 0.9 is out: threads, the new sidebar and faster search. Notes: https://chat.example.org/notes/0-9",
    ),
    msg(
        3,
        "announcements",
        "mei",
        5,
        "14:00",
        "The design review moves to Thursdays from next week.",
    ),
    msg(
        4,
        "announcements",
        "ada",
        1,
        "09:05",
        "Office hours today at 15:00 for anything about the release.",
    ),
    // #general
    msg(
        10,
        "general",
        "noah",
        21,
        "08:45",
        "Morning all! Support queue is quiet, nice work.",
    ),
    msg(
        11,
        "general",
        "sofia",
        21,
        "09:10",
        "Draft of the onboarding guide is ready for comments.",
    ),
    with(
        msg(
            12,
            "general",
            "sofia",
            21,
            "09:11",
            "Here it is as a PDF for anyone reading offline.",
        ),
        File("onboarding-guide.pdf"),
    ),
    msg(
        13,
        "general",
        "kwame",
        9,
        "13:20",
        "Is anyone else seeing slow search on the mobile build?",
    ),
    msg(
        14,
        "general",
        "priya",
        9,
        "13:34",
        "Yes, search is slow on mobile because the index isn't warmed. Fix is in review.",
    ),
    msg(
        15,
        "general",
        "kwame",
        9,
        "13:40",
        "Thanks, I'll test it once it lands.",
    ),
    msg(
        16,
        "general",
        "hana",
        3,
        "16:02",
        "New team illustrations are up on the wiki: https://wiki.example.org/brand/illustrations",
    ),
    with(
        msg(
            17,
            "general",
            "hana",
            3,
            "16:03",
            "A preview of the welcome screen one.",
        ),
        Image("welcome-illustration.png"),
    ),
    msg(
        18,
        "general",
        "lukas",
        0,
        "09:12",
        "Reminder: the release freeze starts Friday at noon.",
    ),
    msg(
        19,
        "general",
        "ada",
        0,
        "09:30",
        "Thanks Lukas. Anything not merged by then waits for the next release.",
    ),
    // #design
    msg(
        20,
        "design",
        "mei",
        30,
        "11:00",
        "Started a page for the new type ramp. Feedback welcome.",
    ),
    with(
        msg(
            21,
            "design",
            "mei",
            30,
            "11:02",
            "Current ramp, before and after.",
        ),
        Image("type-ramp.png"),
    ),
    msg(
        22,
        "design",
        "ada",
        30,
        "11:40",
        "The 13 px body reads much better. Ship it.",
    ),
    msg(
        23,
        "design",
        "hana",
        14,
        "15:15",
        "Empty-state illustrations are drafted. Should they follow the accent colour?",
    ),
    msg(
        24,
        "design",
        "mei",
        14,
        "15:30",
        "Neutral first, accent only for the one action.",
    ),
    msg(
        25,
        "design",
        "lukas",
        4,
        "10:05",
        "Can you look at the rail spacing? The unread dots feel cramped.",
    ),
    with(
        msg(
            26,
            "design",
            "lukas",
            4,
            "10:06",
            "Screenshot from the compact window.",
        ),
        Image("rail-spacing.png"),
    ),
    msg(
        27,
        "design",
        "mei",
        4,
        "10:20",
        "Rail spacing should be 8 px between items, 12 px around the dots.",
    ),
    msg(
        28,
        "design",
        "ada",
        2,
        "17:45",
        "Rail spacing fixed in the shell branch. Dots have room now.",
    ),
    msg(
        29,
        "design",
        "hana",
        0,
        "10:15",
        "Search overlay mock-up: results show the message before and after.",
    ),
    with(
        msg(
            30,
            "design",
            "hana",
            0,
            "10:16",
            "Figures for the filters row.",
        ),
        File("search-filters.fig"),
    ),
    msg(
        31,
        "design",
        "mei",
        0,
        "10:40",
        "Love the context lines. Highlight the matched words, not the whole line.",
    ),
    // #dev-ops
    msg(
        40,
        "dev-ops",
        "mateo",
        25,
        "02:14",
        "Paged for disk usage on the search nodes. Cleared old snapshots.",
    ),
    msg(
        41,
        "dev-ops",
        "yusuf",
        25,
        "08:30",
        "Added an alert at 80 % so we hear about it before 3 am.",
    ),
    msg(
        42,
        "dev-ops",
        "mateo",
        8,
        "16:00",
        "Deploy window for 0.9 is Tuesday 10:00 to 12:00.",
    ),
    with(
        msg(
            43,
            "dev-ops",
            "mateo",
            8,
            "16:05",
            "Rollback plan for the deploy.",
        ),
        File("rollback-plan.pdf"),
    ),
    msg(
        44,
        "dev-ops",
        "elena",
        8,
        "16:30",
        "Please rotate the deploy keys before Tuesday.",
    ),
    msg(
        45,
        "dev-ops",
        "mateo",
        6,
        "09:00",
        "Keys rotated. Deploy dashboard: https://grafana.example.net/d/deploys",
    ),
    msg(
        46,
        "dev-ops",
        "priya",
        2,
        "11:20",
        "Database migration for threads ran in 4 minutes. No locks held.",
    ),
    msg(
        47,
        "dev-ops",
        "yusuf",
        1,
        "15:45",
        "Search reindex finished. Query latency is back under 50 ms.",
    ),
    msg(
        48,
        "dev-ops",
        "mateo",
        0,
        "08:55",
        "On-call handover: nothing open, one flaky alert silenced until Monday.",
    ),
    // #deploys
    msg(
        50,
        "deploys",
        "lukas",
        6,
        "10:02",
        "Deploy 0.9.0-rc.1 to staging: started.",
    ),
    msg(
        51,
        "deploys",
        "lukas",
        6,
        "10:09",
        "Deploy 0.9.0-rc.1 to staging: done in 7 minutes.",
    ),
    msg(
        52,
        "deploys",
        "mateo",
        2,
        "10:00",
        "Deploy 0.9.0 to production: started.",
    ),
    msg(
        53,
        "deploys",
        "mateo",
        2,
        "10:14",
        "Deploy 0.9.0 to production: done. Release notes: https://chat.example.org/notes/0-9",
    ),
    msg(
        54,
        "deploys",
        "lukas",
        0,
        "11:05",
        "Deploy 0.9.1 to staging: started.",
    ),
    // #security
    msg(
        60,
        "security",
        "elena",
        18,
        "09:30",
        "Pen test report is in. Two mediums, no highs.",
    ),
    with(
        msg(
            61,
            "security",
            "elena",
            18,
            "09:31",
            "The report, internal only.",
        ),
        File("pentest-report.pdf"),
    ),
    msg(
        62,
        "security",
        "priya",
        17,
        "14:00",
        "First medium fixed: session tokens now rotate on password change.",
    ),
    msg(
        63,
        "security",
        "elena",
        7,
        "10:00",
        "Second medium fixed. I'll write it up for the changelog.",
    ),
    msg(
        64,
        "security",
        "ada",
        1,
        "12:10",
        "Thanks Elena. Let's publish the advisory with the 0.9.1 release.",
    ),
    // #music
    msg(
        70,
        "music",
        "sofia",
        35,
        "18:00",
        "Focus playlist for the release week: https://music.example.com/p/focus",
    ),
    msg(
        71,
        "music",
        "kwame",
        20,
        "19:30",
        "Adding some highlife to it, you're welcome.",
    ),
    msg(
        72,
        "music",
        "aiko",
        11,
        "21:15",
        "Anyone been to the jazz night at the library?",
    ),
    msg(
        73,
        "music",
        "omar",
        11,
        "21:40",
        "Last month. The trio was great, go if you can.",
    ),
    msg(
        74,
        "music",
        "hana",
        3,
        "20:00",
        "Made a cover for the focus playlist.",
    ),
    with(
        msg(75, "music", "hana", 3, "20:01", "Cover art, draft two."),
        Image("playlist-cover.png"),
    ),
    // #random
    msg(
        80,
        "random",
        "noah",
        28,
        "12:00",
        "Lunch and learn on Friday: keyboard shortcuts nobody knows.",
    ),
    msg(
        81,
        "random",
        "omar",
        16,
        "13:15",
        "Found a café near the office with proper filter coffee.",
    ),
    msg(
        82,
        "random",
        "lena",
        16,
        "13:30",
        "Name please, asking for the whole audit team.",
    ),
    msg(
        83,
        "random",
        "omar",
        16,
        "13:32",
        "Bean There, on the corner by the station.",
    ),
    msg(
        84,
        "random",
        "yusuf",
        5,
        "17:50",
        "Who left the plant on my desk? It's thriving.",
    ),
    msg(
        85,
        "random",
        "aiko",
        5,
        "18:05",
        "Guilty. It needs water on Mondays.",
    ),
    msg(
        86,
        "random",
        "noah",
        0,
        "11:00",
        "Release cake is in the kitchen. Thanks for a smooth deploy, everyone.",
    ),
    // #ideas
    msg(
        90,
        "ideas",
        "noah",
        10,
        "09:40",
        "Idea: let people search inside a thread from the thread panel.",
    ),
    msg(
        91,
        "ideas",
        "priya",
        10,
        "10:05",
        "Search inside threads is cheap with the new index. +1",
    ),
    msg(
        92,
        "ideas",
        "lukas",
        4,
        "14:30",
        "What about saving searches to the sidebar?",
    ),
    msg(
        93,
        "ideas",
        "mei",
        4,
        "14:45",
        "Saved searches could share the filters row from the search overlay.",
    ),
];

/// The message with `id`.
#[must_use]
pub fn message(id: u32) -> Option<&'static Message> {
    MESSAGES.iter().find(|m| m.id == id)
}

/// The messages just before and after `id` in its channel.
#[must_use]
pub fn around(id: u32) -> (Option<&'static Message>, Option<&'static Message>) {
    let Some(at) = MESSAGES.iter().position(|m| m.id == id) else {
        return (None, None);
    };
    let channel = MESSAGES[at].channel;
    let before = at
        .checked_sub(1)
        .map(|i| &MESSAGES[i])
        .filter(|m| m.channel == channel);
    let after = MESSAGES.get(at + 1).filter(|m| m.channel == channel);
    (before, after)
}

/// Searches people ran before (the empty search offers them again).
pub const RECENT_SEARCHES: [&str; 3] = ["rail spacing", "deploy", "rollback plan"];

// ── emoji ───────────────────────────────────────────────────────────────────

/// The picker's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmojiCategory {
    Recent,
    Smileys,
    People,
    Nature,
    Food,
    Activities,
    Travel,
    Objects,
    Symbols,
}

impl EmojiCategory {
    pub const ALL: [Self; 9] = [
        Self::Recent,
        Self::Smileys,
        Self::People,
        Self::Nature,
        Self::Food,
        Self::Activities,
        Self::Travel,
        Self::Objects,
        Self::Symbols,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Recent => "Recent",
            Self::Smileys => "Smileys",
            Self::People => "People",
            Self::Nature => "Nature",
            Self::Food => "Food",
            Self::Activities => "Activities",
            Self::Travel => "Travel",
            Self::Objects => "Objects",
            Self::Symbols => "Symbols",
        }
    }

    /// The emoji on its tab.
    #[must_use]
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Recent => "🕘",
            Self::Smileys => "😀",
            Self::People => "👋",
            Self::Nature => "🌿",
            Self::Food => "🍜",
            Self::Activities => "⚽",
            Self::Travel => "✈️",
            Self::Objects => "💡",
            Self::Symbols => "💟",
        }
    }
}

/// An emoji: what it looks like, its name, words that find it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Emoji {
    pub glyph: &'static str,
    pub name: &'static str,
    pub keywords: &'static [&'static str],
    pub category: EmojiCategory,
    /// Takes a skin tone.
    pub tones: bool,
}

const fn e(
    glyph: &'static str,
    name: &'static str,
    keywords: &'static [&'static str],
    category: EmojiCategory,
) -> Emoji {
    Emoji {
        glyph,
        name,
        keywords,
        category,
        tones: false,
    }
}

/// A People emoji that takes a skin tone.
const fn t(glyph: &'static str, name: &'static str, keywords: &'static [&'static str]) -> Emoji {
    Emoji {
        glyph,
        name,
        keywords,
        category: EmojiCategory::People,
        tones: true,
    }
}

use EmojiCategory::{Activities, Food, Nature, Objects, Smileys, Symbols, Travel};

/// Every emoji on offer, by category.
pub const EMOJI: [Emoji; 159] = [
    // Smileys
    e("😀", "grinning face", &["smile", "happy"], Smileys),
    e(
        "😃",
        "grinning face with big eyes",
        &["smile", "happy"],
        Smileys,
    ),
    e(
        "😄",
        "grinning face with smiling eyes",
        &["smile", "laugh"],
        Smileys,
    ),
    e("😁", "beaming face", &["grin", "teeth"], Smileys),
    e("😆", "grinning squinting face", &["laugh", "lol"], Smileys),
    e(
        "😅",
        "grinning face with sweat",
        &["phew", "relief"],
        Smileys,
    ),
    e(
        "😂",
        "face with tears of joy",
        &["laugh", "lol", "funny"],
        Smileys,
    ),
    e(
        "🤣",
        "rolling on the floor laughing",
        &["rofl", "lol"],
        Smileys,
    ),
    e("🙂", "slightly smiling face", &["smile"], Smileys),
    e("🙃", "upside-down face", &["silly", "sarcasm"], Smileys),
    e("😉", "winking face", &["wink"], Smileys),
    e(
        "😊",
        "smiling face with smiling eyes",
        &["blush", "happy"],
        Smileys,
    ),
    e(
        "😇",
        "smiling face with halo",
        &["angel", "innocent"],
        Smileys,
    ),
    e(
        "🥰",
        "smiling face with hearts",
        &["love", "adore"],
        Smileys,
    ),
    e(
        "😍",
        "smiling face with heart-eyes",
        &["love", "crush"],
        Smileys,
    ),
    e("🤩", "star-struck", &["wow", "amazing"], Smileys),
    e("😘", "face blowing a kiss", &["kiss", "love"], Smileys),
    e("😋", "face savouring food", &["yum", "tasty"], Smileys),
    e(
        "😜",
        "winking face with tongue",
        &["silly", "joke"],
        Smileys,
    ),
    e("🤔", "thinking face", &["hmm", "think", "wonder"], Smileys),
    e(
        "🤨",
        "face with raised eyebrow",
        &["sceptical", "doubt"],
        Smileys,
    ),
    e("😐", "neutral face", &["meh", "blank"], Smileys),
    e(
        "😶",
        "face without mouth",
        &["silent", "speechless"],
        Smileys,
    ),
    e(
        "🙄",
        "face with rolling eyes",
        &["eyeroll", "whatever"],
        Smileys,
    ),
    e("😬", "grimacing face", &["awkward", "yikes"], Smileys),
    e("😌", "relieved face", &["calm", "relief"], Smileys),
    e("😴", "sleeping face", &["tired", "zzz"], Smileys),
    e("🤯", "exploding head", &["mind blown", "shocked"], Smileys),
    e("🥳", "partying face", &["party", "celebrate"], Smileys),
    e("😎", "smiling face with sunglasses", &["cool"], Smileys),
    e("🤓", "nerd face", &["geek", "glasses"], Smileys),
    e("😢", "crying face", &["sad", "tear"], Smileys),
    e("😭", "loudly crying face", &["sob", "sad"], Smileys),
    e(
        "😱",
        "face screaming in fear",
        &["scared", "shock"],
        Smileys,
    ),
    e("😡", "pouting face", &["angry", "mad"], Smileys),
    e("🫡", "saluting face", &["ok", "yes", "respect"], Smileys),
    // People
    t("👋", "waving hand", &["hello", "hi", "bye"]),
    t("👍", "thumbs up", &["yes", "ok", "approve", "+1"]),
    t("👎", "thumbs down", &["no", "disapprove", "-1"]),
    t("👏", "clapping hands", &["applause", "bravo"]),
    t("🙌", "raising hands", &["hooray", "celebrate"]),
    t("🙏", "folded hands", &["please", "thanks", "pray"]),
    t("💪", "flexed biceps", &["strong", "muscle"]),
    t("👌", "OK hand", &["ok", "perfect"]),
    t("🤞", "crossed fingers", &["luck", "hope"]),
    t("✌️", "victory hand", &["peace", "two"]),
    t("🤙", "call me hand", &["shaka", "call"]),
    t("👉", "backhand index pointing right", &["point", "right"]),
    t("👈", "backhand index pointing left", &["point", "left"]),
    t("👆", "backhand index pointing up", &["point", "up"]),
    t("👇", "backhand index pointing down", &["point", "down"]),
    t("☝️", "index pointing up", &["one", "attention"]),
    t("✋", "raised hand", &["stop", "high five"]),
    t("🤌", "pinched fingers", &["what", "italian"]),
    t("🫶", "heart hands", &["love", "support"]),
    t("✍️", "writing hand", &["write", "note"]),
    e(
        "👀",
        "eyes",
        &["look", "watching", "see"],
        EmojiCategory::People,
    ),
    e("🧠", "brain", &["smart", "think"], EmojiCategory::People),
    e("🤝", "handshake", &["deal", "agree"], EmojiCategory::People),
    e(
        "🧑‍💻",
        "technologist",
        &["coder", "developer", "laptop"],
        EmojiCategory::People,
    ),
    e(
        "🧑‍🎨",
        "artist",
        &["designer", "paint"],
        EmojiCategory::People,
    ),
    // Nature
    e("🐶", "dog face", &["puppy", "pet"], Nature),
    e("🐱", "cat face", &["kitten", "pet"], Nature),
    e("🦊", "fox", &["animal"], Nature),
    e("🐻", "bear", &["animal"], Nature),
    e("🐼", "panda", &["animal"], Nature),
    e("🐸", "frog", &["animal"], Nature),
    e("🐙", "octopus", &["sea"], Nature),
    e("🦋", "butterfly", &["insect", "pretty"], Nature),
    e("🐝", "honeybee", &["bee", "busy"], Nature),
    e("🌱", "seedling", &["plant", "grow", "new"], Nature),
    e("🌿", "herb", &["leaf", "plant"], Nature),
    e("🌵", "cactus", &["desert", "plant"], Nature),
    e(
        "🌸",
        "cherry blossom",
        &["flower", "spring", "sakura"],
        Nature,
    ),
    e("🌻", "sunflower", &["flower", "summer"], Nature),
    e("🍁", "maple leaf", &["autumn", "fall"], Nature),
    e("🌈", "rainbow", &["pride", "colour"], Nature),
    e("☀️", "sun", &["sunny", "weather"], Nature),
    e("🌧️", "cloud with rain", &["rain", "weather"], Nature),
    e("❄️", "snowflake", &["snow", "winter", "cold"], Nature),
    e("🌊", "water wave", &["sea", "ocean"], Nature),
    // Food
    e("🍎", "red apple", &["fruit"], Food),
    e("🍌", "banana", &["fruit"], Food),
    e("🍓", "strawberry", &["fruit", "berry"], Food),
    e("🥑", "avocado", &["fruit", "toast"], Food),
    e("🍞", "bread", &["toast", "loaf"], Food),
    e("🧀", "cheese wedge", &["cheese"], Food),
    e("🍕", "pizza", &["slice", "lunch"], Food),
    e("🍔", "hamburger", &["burger", "lunch"], Food),
    e("🌮", "taco", &["mexican", "lunch"], Food),
    e("🍜", "steaming bowl", &["ramen", "noodles"], Food),
    e("🍣", "sushi", &["japanese", "fish"], Food),
    e("🍰", "shortcake", &["cake", "dessert"], Food),
    e("🎂", "birthday cake", &["birthday", "cake", "party"], Food),
    e("🍪", "cookie", &["biscuit", "snack"], Food),
    e("☕", "hot beverage", &["coffee", "tea", "break"], Food),
    e("🍵", "teacup without handle", &["tea", "matcha"], Food),
    e("🍺", "beer mug", &["beer", "pub"], Food),
    e("🥂", "clinking glasses", &["cheers", "celebrate"], Food),
    // Activities
    e("⚽", "soccer ball", &["football", "sport"], Activities),
    e("🏀", "basketball", &["sport", "hoop"], Activities),
    e("🎾", "tennis", &["sport", "ball"], Activities),
    e("🏓", "ping pong", &["table tennis", "sport"], Activities),
    e("🎯", "bullseye", &["target", "goal", "dart"], Activities),
    e("🎮", "video game", &["game", "controller"], Activities),
    e("🧩", "puzzle piece", &["jigsaw", "fit"], Activities),
    e("🎲", "game die", &["dice", "chance"], Activities),
    e(
        "🎨",
        "artist palette",
        &["art", "design", "paint"],
        Activities,
    ),
    e("🎸", "guitar", &["music", "rock"], Activities),
    e("🎧", "headphone", &["music", "focus"], Activities),
    e(
        "🎉",
        "party popper",
        &["party", "tada", "celebrate"],
        Activities,
    ),
    e("🎊", "confetti ball", &["party", "celebrate"], Activities),
    e("🏆", "trophy", &["win", "prize", "champion"], Activities),
    e(
        "🥇",
        "1st place medal",
        &["gold", "first", "win"],
        Activities,
    ),
    // Travel
    e("🚀", "rocket", &["launch", "ship", "deploy"], Travel),
    e("✈️", "aeroplane", &["plane", "flight", "travel"], Travel),
    e("🚆", "train", &["rail", "commute"], Travel),
    e("🚌", "bus", &["commute"], Travel),
    e("🚲", "bicycle", &["bike", "cycle"], Travel),
    e("🚗", "automobile", &["car", "drive"], Travel),
    e("⛵", "sailboat", &["boat", "sea"], Travel),
    e("🗺️", "world map", &["map", "travel"], Travel),
    e("🏔️", "snow-capped mountain", &["mountain", "hike"], Travel),
    e("🏖️", "beach with umbrella", &["beach", "holiday"], Travel),
    e("🏙️", "cityscape", &["city", "buildings"], Travel),
    e("🏠", "house", &["home"], Travel),
    e("🏢", "office building", &["office", "work"], Travel),
    e(
        "🌍",
        "globe showing Europe-Africa",
        &["world", "earth"],
        Travel,
    ),
    e("🌙", "crescent moon", &["night", "moon"], Travel),
    // Objects
    e("💡", "light bulb", &["idea", "tip"], Objects),
    e("💻", "laptop", &["computer", "work"], Objects),
    e("⌨️", "keyboard", &["typing", "shortcut"], Objects),
    e("📱", "mobile phone", &["phone", "mobile"], Objects),
    e("📷", "camera", &["photo", "picture"], Objects),
    e("📚", "books", &["read", "library", "docs"], Objects),
    e("📝", "memo", &["note", "write", "draft"], Objects),
    e("📌", "pushpin", &["pin", "important"], Objects),
    e("📎", "paperclip", &["attach", "file"], Objects),
    e("📅", "calendar", &["date", "meeting", "schedule"], Objects),
    e("🔒", "locked", &["lock", "private", "secure"], Objects),
    e("🔑", "key", &["password", "access"], Objects),
    e("🔧", "wrench", &["fix", "tool"], Objects),
    e("🐛", "bug", &["issue", "insect"], Objects),
    e("🎁", "wrapped gift", &["present", "birthday"], Objects),
    // Symbols
    e("❤️", "red heart", &["love", "like"], Symbols),
    e("💜", "purple heart", &["love"], Symbols),
    e("💔", "broken heart", &["sad"], Symbols),
    e("✨", "sparkles", &["shiny", "new", "magic"], Symbols),
    e("🔥", "fire", &["hot", "lit", "flame"], Symbols),
    e("⭐", "star", &["favourite"], Symbols),
    e("💯", "hundred points", &["100", "perfect"], Symbols),
    e("✅", "check mark button", &["done", "yes", "ok"], Symbols),
    e("❌", "cross mark", &["no", "wrong"], Symbols),
    e("⚠️", "warning", &["caution", "alert"], Symbols),
    e("❓", "red question mark", &["question", "what"], Symbols),
    e(
        "❗",
        "red exclamation mark",
        &["important", "alert"],
        Symbols,
    ),
    e("➕", "plus", &["add", "+1"], Symbols),
    e("🔁", "repeat button", &["again", "loop", "retry"], Symbols),
    e("🆕", "NEW button", &["new", "fresh"], Symbols),
];

/// Emoji used lately, newest first (before any picked in this run).
pub const RECENT_EMOJI: [&str; 8] = ["👍", "❤️", "😂", "🎉", "🙏", "👀", "🔥", "✅"];

/// The emoji drawn as `glyph`.
#[must_use]
pub fn emoji(glyph: &str) -> Option<&'static Emoji> {
    EMOJI.iter().find(|e| e.glyph == glyph)
}

/// A skin tone for hands and people.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkinTone {
    #[default]
    Default,
    Light,
    MediumLight,
    Medium,
    MediumDark,
    Dark,
}

impl SkinTone {
    pub const ALL: [Self; 6] = [
        Self::Default,
        Self::Light,
        Self::MediumLight,
        Self::Medium,
        Self::MediumDark,
        Self::Dark,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Light => "Light",
            Self::MediumLight => "Medium-light",
            Self::Medium => "Medium",
            Self::MediumDark => "Medium-dark",
            Self::Dark => "Dark",
        }
    }

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Light => "light",
            Self::MediumLight => "medium-light",
            Self::Medium => "medium",
            Self::MediumDark => "medium-dark",
            Self::Dark => "dark",
        }
    }

    fn modifier(self) -> Option<char> {
        match self {
            Self::Default => None,
            Self::Light => Some('\u{1F3FB}'),
            Self::MediumLight => Some('\u{1F3FC}'),
            Self::Medium => Some('\u{1F3FD}'),
            Self::MediumDark => Some('\u{1F3FE}'),
            Self::Dark => Some('\u{1F3FF}'),
        }
    }

    /// `glyph` in this tone: the modifier follows the first character (a
    /// variation selector goes).
    #[must_use]
    pub fn apply(self, glyph: &str) -> String {
        let Some(modifier) = self.modifier() else {
            return glyph.to_owned();
        };
        let mut chars = glyph.chars().filter(|c| *c != '\u{FE0F}');
        let mut out = String::new();
        if let Some(first) = chars.next() {
            out.push(first);
            out.push(modifier);
        }
        out.extend(chars);
        out
    }
}

// ── invites ─────────────────────────────────────────────────────────────────

/// Someone on the server who isn't in the workspace yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub username: &'static str,
    pub name: &'static str,
}

const fn c(username: &'static str, name: &'static str) -> Candidate {
    Candidate { username, name }
}

/// People who could be invited by username.
pub const CANDIDATES: [Candidate; 10] = [
    c("rafa.costa", "Rafael Costa"),
    c("ines.m", "Inès Moreau"),
    c("tomas", "Tomás Novák"),
    c("zara.ali", "Zara Ali"),
    c("felix.w", "Felix Wagner"),
    c("amara", "Amara Nwosu"),
    c("jun.park", "Jun Park"),
    c("leila", "Leila Haddadi"),
    c("mikko", "Mikko Virtanen"),
    c("chiara", "Chiara Bianchi"),
];

/// The candidate with `username`.
#[must_use]
pub fn candidate(username: &str) -> Option<&'static Candidate> {
    CANDIDATES.iter().find(|c| c.username == username)
}

/// The workspace's current invite link (an example address).
pub const INVITE_LINK: &str = "https://chat.example.org/invite/K7Q2-M4XP";
