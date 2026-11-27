//! AI-written done notifications (ADR-057): the five voices, the prompt sent
//! to the model and the cleanup of its reply. Ported from Electron
//! `src/shared/push-voice.ts`.
//!
//! - Off by default. When on, a done notification asks an OpenRouter model
//!   (GLM 5.3 Flash by default) for a cute title and body in the chosen voice.
//!   Any failure (no key, timeout, bad reply) falls back to the plain text.
//! - Two levels of context: names only, or also the last [`ANSWER_TAIL_CHARS`]
//!   characters of the screen. Only the second lets a notice say what happened.
//! - Honesty over cuteness: a stuck or failed turn must read as "needs you".
//! - The sticker voice gets its count from Ceteris, never from the model.
//! - Lengths are clamped after the reply; inline dashes become commas.
//!
//! Pure: no network, no settings reads, no clock. `push_voice_client.rs` sends.

use std::sync::LazyLock;

use pebrel_settings::ceteris::agent_notices::NoticeVoice;
use regex::Regex;

/// Characters of the screen end sent when the answer is included.
pub(crate) const ANSWER_TAIL_CHARS: usize = 600;

/// Clamp limits in characters, what a Windows toast shows.
const LIMIT_ZH: (usize, usize) = (20, 64);
const LIMIT_EN: (usize, usize) = (48, 140);
/// Limits asked of the model; tighter so a small overshoot survives.
const ASKED_ZH: (usize, usize) = (14, 48);
const ASKED_EN: (usize, usize) = (32, 110);

/// The part of the system prompt that sets a voice.
pub(crate) fn voice_prompt(voice: NoticeVoice) -> &'static str {
    match voice {
        NoticeVoice::Mascot => {
            "Voice: a tiny kawaii mascot (a round fluffy creature) who works beside the user and is proud of the agent's work. \
             Use one or two kaomoji such as (｡•̀ᴗ-)✧ (≧▽≦) ฅ^•ﻌ•^ฅ (๑•̀ㅂ•́)و✧ or a cute emoji. Soft, bouncy, affectionate, a little playful."
        },
        NoticeVoice::Nudge => {
            "Voice: a cute, warm cheerleader. The body says in plain words what is ready AND the one small thing left for the user (review, decide, commit), \
             framed as tiny and satisfying, like the last bite of dessert. One kaomoji or emoji at most."
        },
        NoticeVoice::Cat => {
            "Voice: the agent itself, speaking as a small pet cat that brought something back and waits by the door for praise. \
             Cat mannerisms (nya~, paws, tail wag) but readable. One kaomoji. Mention the real result in cat terms."
        },
        NoticeVoice::Quest => {
            "Voice: a cute RPG game. The finished turn is a quest; the result is the loot; the user's next step is to claim it. \
             Light game words (quest, loot, +XP, level) with a cute emoji. If it failed or needs a decision, it is a boss choice, not a victory."
        },
        NoticeVoice::Stickers => {
            "Voice: a cozy kawaii companion who keeps the user's sticker book for today. This turn is sticker number {sticker}; \
             use exactly that number and no other count. Clicking collects the sticker. One kaomoji. \
             If the turn failed or needs a decision, stay honest: the sticker waits for their choice."
        },
    }
}

/// Everything the model may see about one finished turn.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PushTurn {
    pub agent: String,
    /// Tab name, empty when the tab has none.
    pub tab: String,
    pub folder: String,
    /// The user's name, empty when none is set.
    pub user_name: String,
    pub minutes: f32,
    /// Turns notified today including this one; used by the sticker voice.
    pub sticker: u32,
    /// End of the agent's answer; empty when not shared.
    pub answer: String,
}

/// The system message for one notification.
pub(crate) fn system_prompt(
    voice: NoticeVoice,
    chinese: bool,
    sticker: u32,
    has_answer: bool,
) -> String {
    let (title, body) = if chinese { ASKED_ZH } else { ASKED_EN };
    // The language line comes first and last: a Chinese tab name pulled English
    // notifications into Chinese when it was said only once at the end.
    let language = if chinese {
        "Language: Simplified Chinese only (a cute internet tone is fine)."
    } else {
        "Language: English only. The tab name or folder may be Chinese; still write every word in English (you may leave a name as it is)."
    };
    let outcome = if has_answer {
        "Use the answer text: name the real result and the one thing left for the user."
    } else {
        "You are not given the answer, so you do not know the outcome: say only that the turn ended and something waits in the tab. Never say done, complete, fixed, finished, cleaned, or any result."
    };
    [
        language.to_owned(),
        "You write ONE desktop push notification for a person whose AI coding agent just finished a turn in a terminal tab.".to_owned(),
        "Goal: make them smile and WANT to click to go finish the work.".to_owned(),
        "Be truthful. Never invent results. If the agent stopped, failed, or asks a question, say it needs them; never call it done or a win.".to_owned(),
        outcome.to_owned(),
        format!("Hard limits: title at most {title} characters, body at most {body} characters. No markdown. No dashes. Do not repeat the title in the body."),
        "Call the user by name if a name is given; otherwise don't use a name.".to_owned(),
        r#"Answer with JSON only: {"title": "...", "body": "..."}"#.to_owned(),
        String::new(),
        voice_prompt(voice).replace("{sticker}", &sticker.to_string()),
        language.to_owned(),
    ]
    .join("\n")
}

/// The user message: the facts of the turn.
pub(crate) fn user_message(turn: &PushTurn) -> String {
    let or_none = |text: &str| if text.is_empty() { "(none)".to_owned() } else { text.to_owned() };
    let mut lines = vec![
        format!("Agent: {}", turn.agent),
        format!("Tab name: {}", or_none(&turn.tab)),
        format!("Folder: {}", or_none(&turn.folder)),
        format!("User's name: {}", or_none(&turn.user_name)),
        format!("Turn length: {} minutes", turn.minutes.round().max(1.0) as u32),
    ];
    lines.push(if turn.answer.is_empty() {
        "The answer text is not shared.".to_owned()
    } else {
        format!("Last part of the agent's screen:\n{}", turn.answer)
    });
    lines.join("\n")
}

/// Box drawing, block and braille characters: terminal chrome, not answer text.
static CHROME_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[\s\u{2500}-\u{259F}\u{2800}-\u{28FF}>│|─━═·•.]*$")
        .expect("chrome regex compiles")
});

/// The end of a screen as answer text: drops empty and chrome-only lines,
/// keeps the last [`ANSWER_TAIL_CHARS`] characters.
pub(crate) fn answer_tail(screen: &str) -> String {
    let text = screen
        .lines()
        .map(str::trim_end)
        .filter(|line| !CHROME_LINE.is_match(line))
        .collect::<Vec<_>>()
        .join("\n");
    let chars: Vec<char> = text.chars().collect();
    chars[chars.len().saturating_sub(ANSWER_TAIL_CHARS)..].iter().collect()
}

fn clamp(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_owned();
    }
    let kept: String = chars[..max - 1].iter().collect();
    format!("{}…", kept.trim_end())
}

static SPACED_DASH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+[—–-]+\s+").expect("dash regex compiles"));
static BARE_DASH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[—–]").expect("dash regex compiles"));
static DOUBLE_COMMA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r",\s*,").expect("comma regex compiles"));
static SPACES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+").expect("space regex compiles"));
static JSON_OBJECT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\{.*\}").expect("json regex compiles"));

/// An inline dash between words becomes a comma.
fn undash(text: &str) -> String {
    let text = SPACED_DASH.replace_all(text, ", ");
    let text = BARE_DASH.replace_all(&text, ", ");
    DOUBLE_COMMA.replace_all(&text, ",").into_owned()
}

/// The model's reply as `(title, body)`, or `None` when it is not usable.
/// Accepts JSON with or without code fences or text around it.
pub(crate) fn parse_reply(raw: &str, chinese: bool) -> Option<(String, String)> {
    let object: serde_json::Value = serde_json::from_str(JSON_OBJECT.find(raw)?.as_str()).ok()?;
    let (title_max, body_max) = if chinese { LIMIT_ZH } else { LIMIT_EN };
    let clean = |field: &str, max: usize| {
        let text = object.get(field)?.as_str()?;
        let text = clamp(&undash(SPACES.replace_all(text, " ").trim()), max);
        (!text.is_empty()).then_some(text)
    };
    Some((clean("title", title_max)?, clean("body", body_max)?))
}

#[cfg(test)]
#[path = "push_voice_tests.rs"]
mod tests;
