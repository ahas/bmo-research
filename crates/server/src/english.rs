//! A text put into English before a model reads it (`docs/api.md`, 「Calls this unit makes」, the gate): a text
//! holding a letter outside the Latin script is read by the gate's translations route into English. Nothing is
//! refused for its language: where the gate is not named, does not answer within the ceiling or answers anything
//! but a reading, the text goes on as written, and each outcome is told once in the journal. The text as written
//! stays what decides the language a result is written in.

use crate::peers::Peers;

/// What a model is handed for a text: the text as written where every letter of it is Latin, else the gate's
/// English reading of it, or the text as written where the gate gave none. `what` names the text in the journal.
pub async fn english(peers: &Peers, text: &str, what: &str) -> String {
  if latin(text) {
    return text.to_owned();
  }

  match peers.english_reading(text).await {
    Ok((reading, true)) => {
      eprintln!("research: {what} was put into English by the gate");
      reading
    }
    Ok((reading, false)) => {
      eprintln!("research: {what} was put into English only in part by the gate");
      reading
    }
    Err(why) => {
      eprintln!("research: {what} goes as written: {why}");
      text.to_owned()
    }
  }
}

/// What a run's model is handed for its question: its English, followed, where the run's language is not
/// English or the question's script was read into English from another, by the language it was asked in,
/// which the result is written in.
pub async fn question(peers: &Peers, question: &str, what: &str, language: &str) -> String {
  let english = english(peers, question, what).await;
  if language == "ko" {
    return format!("{english}\n\n(The question was asked in Korean.)");
  }

  match written_in(question) {
    Some(asked) if english != question => {
      format!("{english}\n\n(The question was asked in {asked}.)")
    }
    _ => english,
  }
}

/// Whether every letter of a text is Latin, so no model is handed it in another script.
pub fn latin(text: &str) -> bool {
  text.chars().filter(|letter| letter.is_alphabetic()).all(
    |letter| matches!(letter, 'a'..='z' | 'A'..='Z' | '\u{00c0}'..='\u{024f}' | '\u{1e00}'..='\u{1eff}'),
  )
}

/// The language a text is written in, by the script of its letters: Hangul for Korean, kana for Japanese, Han
/// characters alone for Chinese; none for any other.
pub fn written_in(text: &str) -> Option<&'static str> {
  let count = |within: fn(char) -> bool| text.chars().filter(|letter| within(*letter)).count();
  let hangul = count(
    |letter| matches!(letter, '\u{ac00}'..='\u{d7a3}' | '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}'),
  );
  let kana = count(|letter| matches!(letter, '\u{3040}'..='\u{30ff}'));
  let han = count(|letter| matches!(letter, '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}'));

  if hangul > 0 && hangul >= kana {
    Some("Korean")
  } else if kana > 0 {
    Some("Japanese")
  } else if han > 0 {
    Some("Chinese")
  } else {
    None
  }
}
