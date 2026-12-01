//! What the voice cards of the AI-written notifications (ADR-057) show: each
//! voice's letter, name, blurb and two example notifications, and the
//! "send a real one in this voice" sample. Ported from Electron
//! `src/shared/push-voice.ts` (`PUSH_VOICES`, `voiceExamples`, `sampleTurn`)
//! and `PushVoiceSettings.tsx`.
//!
//! - The examples are real model outputs from the 2026-11-22 test, kept in
//!   the i18n catalog (`ceteris.notices.example_*`) with `{name}` for the
//!   user's name. One finished turn and one turn that stopped for a decision.
//! - The sample asks the model about a made up "login tests fixed" turn. The
//!   request and the delivery are passed in, so tests fake both and never
//!   call OpenRouter. A failed request sends the plain test instead and says
//!   why, as Electron does.
//!
//! No GPUI and no network here; the settings rows live in
//! `gpui_shell/ceteris/agent_notices_settings.rs`.

use pebrel_settings::ceteris::agent_notices::NoticeVoice;

use super::push_voice::PushTurn;
use super::push_voice_client::VoiceRequest;
use crate::i18n::{Message, UiLanguage};

/// Letter on the card, A to E, as on the options page the user picked from.
pub(crate) fn letter(voice: NoticeVoice) -> char {
    match voice {
        NoticeVoice::Mascot => 'A',
        NoticeVoice::Nudge => 'B',
        NoticeVoice::Cat => 'C',
        NoticeVoice::Quest => 'D',
        NoticeVoice::Stickers => 'E',
    }
}

pub(crate) fn name(voice: NoticeVoice) -> Message {
    match voice {
        NoticeVoice::Mascot => Message::CeterisNoticesVoiceMascot,
        NoticeVoice::Nudge => Message::CeterisNoticesVoiceNudge,
        NoticeVoice::Cat => Message::CeterisNoticesVoiceCat,
        NoticeVoice::Quest => Message::CeterisNoticesVoiceQuest,
        NoticeVoice::Stickers => Message::CeterisNoticesVoiceStickers,
    }
}

pub(crate) fn blurb(voice: NoticeVoice) -> Message {
    match voice {
        NoticeVoice::Mascot => Message::CeterisNoticesVoiceBlurbMascot,
        NoticeVoice::Nudge => Message::CeterisNoticesVoiceBlurbNudge,
        NoticeVoice::Cat => Message::CeterisNoticesVoiceBlurbCat,
        NoticeVoice::Quest => Message::CeterisNoticesVoiceBlurbQuest,
        NoticeVoice::Stickers => Message::CeterisNoticesVoiceBlurbStickers,
    }
}

/// A voice's two examples, done then waiting. Each message is the title, a
/// line break and the body: one key keeps `{name}` in the same message in
/// both languages, which the catalog check requires.
fn example_messages(voice: NoticeVoice) -> [Message; 2] {
    use Message::*;
    match voice {
        NoticeVoice::Mascot => [CeterisNoticesExampleMascotDone, CeterisNoticesExampleMascotWait],
        NoticeVoice::Nudge => [CeterisNoticesExampleNudgeDone, CeterisNoticesExampleNudgeWait],
        NoticeVoice::Cat => [CeterisNoticesExampleCatDone, CeterisNoticesExampleCatWait],
        NoticeVoice::Quest => [CeterisNoticesExampleQuestDone, CeterisNoticesExampleQuestWait],
        NoticeVoice::Stickers => {
            [CeterisNoticesExampleStickersDone, CeterisNoticesExampleStickersWait]
        },
    }
}

/// One example notification as shown on the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Example {
    pub title: String,
    pub body: String,
    /// The turn stopped for a decision (the second example).
    pub waiting: bool,
}

/// A voice's two examples in `language` with the user's name filled in;
/// without a name they use a friendly stand in ("friend", 小可爱).
pub(crate) fn examples(voice: NoticeVoice, language: UiLanguage, user_name: &str) -> [Example; 2] {
    let name = if user_name.trim().is_empty() {
        language.text(Message::CeterisNoticesExampleName)
    } else {
        user_name.trim()
    };
    let example = |message, waiting| {
        let text = language.format(message, &[("name", name)]);
        let (title, body) = text.split_once('\n').unwrap_or_else(|| {
            panic!("voice example {message:?} needs a title line and a body line in the catalog")
        });
        Example { title: title.to_owned(), body: body.to_owned(), waiting }
    };
    let [done, wait] = example_messages(voice);
    [example(done, false), example(wait, true)]
}

/// The made up turn of the sample: the user's real name, sample work.
pub(crate) fn sample_turn(user_name: &str, language: UiLanguage, sticker: u32) -> PushTurn {
    PushTurn {
        agent: "Claude Code".to_owned(),
        tab: language.text(Message::CeterisNoticesSampleTab).to_owned(),
        folder: "webapp".to_owned(),
        user_name: user_name.to_owned(),
        minutes: 7.0,
        sticker,
        answer: "All 42 tests pass now. The login test failed because the mock clock was never \
                 reset between tests; I added a beforeEach that resets it. Want me to commit this?"
            .to_owned(),
    }
}

/// What the sample button reports under itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SampleOutcome {
    /// The model wrote the notification and it was sent.
    Written,
    /// The model wrote nothing usable; the plain test went out. Carries the reason.
    Plain(String),
}

/// Asks `request` for a notification in the request's voice and hands the
/// result to `deliver`; on failure delivers `plain` (title, body) instead.
/// Blocking: `request` is `push_voice_client::request` in the app.
pub(crate) fn send_sample(
    voice_request: &VoiceRequest,
    request: impl FnOnce(&VoiceRequest) -> Result<(String, String), String>,
    plain: (String, String),
    deliver: impl FnOnce(String, String),
) -> SampleOutcome {
    match request(voice_request) {
        Ok((title, body)) => {
            deliver(title, body);
            SampleOutcome::Written
        },
        Err(error) => {
            log::warn!(
                "ceteris voice sample: model {} wrote nothing, plain test instead: {error}",
                voice_request.model
            );
            deliver(plain.0, plain.1);
            SampleOutcome::Plain(error)
        },
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn every_voice_has_two_examples_in_both_languages_with_the_name_filled() {
        for voice in NoticeVoice::ALL {
            for language in [UiLanguage::EnUs, UiLanguage::ZhCn] {
                let [done, wait] = examples(voice, language, "Ana");
                assert!(!done.waiting && wait.waiting);
                for example in [&done, &wait] {
                    assert!(!example.title.is_empty() && !example.body.is_empty());
                    assert!(!example.title.contains("{name}") && !example.body.contains("{name}"));
                }
                let both = format!("{}{}{}{}", done.title, done.body, wait.title, wait.body);
                assert!(both.contains("Ana"), "{voice:?} {language:?} never names the user");
            }
        }
    }

    #[test]
    fn examples_without_a_name_use_the_friendly_stand_in() {
        let [done, _] = examples(NoticeVoice::Mascot, UiLanguage::ZhCn, "  ");
        assert_eq!(done.title, "小可爱！42个测试全绿啦");
        let [done, _] = examples(NoticeVoice::Mascot, UiLanguage::EnUs, "");
        assert!(done.title.starts_with("friend, sec 2"));
    }

    #[test]
    fn letters_run_a_to_e_in_voice_order() {
        let letters: String = NoticeVoice::ALL.into_iter().map(letter).collect();
        assert_eq!(letters, "ABCDE");
    }

    fn request_for(language: UiLanguage) -> VoiceRequest {
        VoiceRequest {
            voice: NoticeVoice::Quest,
            chinese: language == UiLanguage::ZhCn,
            model: "z-ai/glm-5.3-flash".into(),
            turn: sample_turn("Ana", language, 3),
        }
    }

    #[test]
    fn the_sample_sends_what_the_model_wrote() {
        let sent = RefCell::new(Vec::new());
        let seen = RefCell::new(None);
        let outcome = send_sample(
            &request_for(UiLanguage::EnUs),
            |request| {
                *seen.borrow_mut() = Some(request.turn.clone());
                Ok(("Loot!".into(), "42 tests pass.".into()))
            },
            ("plain".into(), "text".into()),
            |title, body| sent.borrow_mut().push((title, body)),
        );
        assert_eq!(outcome, SampleOutcome::Written);
        assert_eq!(sent.into_inner(), vec![("Loot!".to_owned(), "42 tests pass.".to_owned())]);
        let turn = seen.into_inner().unwrap();
        assert_eq!((turn.tab.as_str(), turn.sticker), ("Fix login tests", 3));
        assert!(turn.answer.contains("42 tests pass"));
    }

    #[test]
    fn a_failed_sample_sends_the_plain_test_and_says_why() {
        let sent = RefCell::new(Vec::new());
        let outcome = send_sample(
            &request_for(UiLanguage::ZhCn),
            |_| Err("no OpenRouter key".into()),
            ("plain".into(), "text".into()),
            |title, body| sent.borrow_mut().push((title, body)),
        );
        assert_eq!(outcome, SampleOutcome::Plain("no OpenRouter key".into()));
        assert_eq!(sent.into_inner(), vec![("plain".to_owned(), "text".to_owned())]);
    }
}
