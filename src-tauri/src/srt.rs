use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Segment {
    pub start_seconds: f32,
    pub end_seconds: f32,
    pub text: String,
    #[serde(default)]
    pub tokens: Vec<Token>,
}

#[derive(Debug, Deserialize)]
pub struct Token {
    pub start_seconds: f32,
    pub end_seconds: f32,
    pub text: String,
}

pub fn split_srt_from_segments(
    segments: &[Segment],
    max_words: usize,
    script: &str,
) -> Result<String, String> {
    let max_words = max_words.max(1);
    let mut output = Vec::new();
    let mut index = 1;

    for segment in segments {
        let chunks = if !segment.tokens.is_empty() {
            split_token_words(segment, max_words)
        } else {
            split_segment_words(segment, max_words)
        };

        for (start_ms, end_ms, text) in chunks {
            let text = caption_text(&text, script);
            if text.is_empty() {
                continue;
            }
            output.push(index.to_string());
            output.push(format!("{} --> {}", from_ms(start_ms), from_ms(end_ms)));
            output.push(text);
            output.push(String::new());
            index += 1;
        }
    }

    if index == 1 {
        return Err("No subtitle segments were produced".to_string());
    }

    Ok(output.join("\n"))
}

pub fn plain_transcript(segments: &[Segment], script: &str) -> String {
    segments
        .iter()
        .map(|segment| caption_text(&segment.text, script))
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn transcript_from_srt(srt: &str) -> String {
    srt.trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .split("\n\n")
        .filter_map(|cue| {
            let mut lines = cue.trim().lines();
            lines.next()?.trim().parse::<usize>().ok()?;
            let (_, _) = lines.next()?.split_once(" --> ")?;
            Some(clean_text(&lines.collect::<Vec<_>>().join(" ")))
        })
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn caption_text(text: &str, script: &str) -> String {
    let text = clean_text(text);
    if script == "latin" {
        cyrillic_to_latin(&text)
    } else {
        text
    }
}

fn split_token_words(segment: &Segment, max_words: usize) -> Vec<(i64, i64, String)> {
    let words = segment
        .tokens
        .iter()
        .filter_map(|token| {
            let text = clean_text(&token.text);
            if text.is_empty() || text.starts_with("[_") {
                return None;
            }
            Some((
                seconds_to_ms(token.start_seconds),
                seconds_to_ms(token.end_seconds),
                text,
            ))
        })
        .collect::<Vec<_>>();

    if words.is_empty() {
        return split_segment_words(segment, max_words);
    }

    let mut chunks = Vec::new();
    for chunk in words.chunks(max_words) {
        let start = chunk
            .iter()
            .map(|(start, _, _)| *start)
            .find(|value| *value > 0)
            .unwrap_or_else(|| seconds_to_ms(segment.start_seconds));
        let end = chunk
            .iter()
            .map(|(_, end, _)| *end)
            .max()
            .unwrap_or_else(|| seconds_to_ms(segment.end_seconds));
        let text = chunk
            .iter()
            .map(|(_, _, text)| text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        chunks.push((start, end.max(start + 1), text));
    }
    chunks
}

fn split_segment_words(segment: &Segment, max_words: usize) -> Vec<(i64, i64, String)> {
    let text = clean_text(&segment.text);
    let words = text.split_whitespace().collect::<Vec<_>>();
    if words.is_empty() {
        return Vec::new();
    }

    let start_ms = seconds_to_ms(segment.start_seconds);
    let end_ms = seconds_to_ms(segment.end_seconds);
    let duration = (end_ms - start_ms).max(1);
    let mut chunks = Vec::new();

    for i in (0..words.len()).step_by(max_words) {
        let end_index = (i + max_words).min(words.len());
        chunks.push((
            start_ms + duration * i as i64 / words.len() as i64,
            start_ms + duration * end_index as i64 / words.len() as i64,
            words[i..end_index].join(" "),
        ));
    }
    chunks
}

fn clean_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn seconds_to_ms(seconds: f32) -> i64 {
    (seconds.max(0.0) * 1000.0).round() as i64
}

fn from_ms(mut ms: i64) -> String {
    let hours = ms / 3_600_000;
    ms %= 3_600_000;
    let minutes = ms / 60_000;
    ms %= 60_000;
    let seconds = ms / 1_000;
    ms %= 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02},{ms:03}")
}

fn cyrillic_to_latin(text: &str) -> String {
    let chars = text.chars().collect::<Vec<_>>();
    let mut output = String::with_capacity(text.len());

    for (index, ch) in chars.iter().enumerate() {
        let next_is_upper = chars
            .get(index + 1)
            .map(|next| next.is_uppercase())
            .unwrap_or(false);
        output.push_str(match ch {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' => "g",
            'д' => "d",
            'ђ' => "đ",
            'е' => "e",
            'ж' => "ž",
            'з' => "z",
            'и' => "i",
            'ј' => "j",
            'к' => "k",
            'л' => "l",
            'љ' => "lj",
            'м' => "m",
            'н' => "n",
            'њ' => "nj",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'ћ' => "ć",
            'у' => "u",
            'ф' => "f",
            'х' => "h",
            'ц' => "c",
            'ч' => "č",
            'џ' => "dž",
            'ш' => "š",
            'А' => "A",
            'Б' => "B",
            'В' => "V",
            'Г' => "G",
            'Д' => "D",
            'Ђ' => "Đ",
            'Е' => "E",
            'Ж' => "Ž",
            'З' => "Z",
            'И' => "I",
            'Ј' => "J",
            'К' => "K",
            'Л' => "L",
            'Љ' if next_is_upper => "LJ",
            'Љ' => "Lj",
            'М' => "M",
            'Н' => "N",
            'Њ' if next_is_upper => "NJ",
            'Њ' => "Nj",
            'О' => "O",
            'П' => "P",
            'Р' => "R",
            'С' => "S",
            'Т' => "T",
            'Ћ' => "Ć",
            'У' => "U",
            'Ф' => "F",
            'Х' => "H",
            'Ц' => "C",
            'Ч' => "Č",
            'Џ' if next_is_upper => "DŽ",
            'Џ' => "Dž",
            'Ш' => "Š",
            _ => {
                output.push(*ch);
                continue;
            }
        });
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_legacy_srt_as_plain_text() {
        let srt = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,000\r\nZdravo!\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\n123\r\njoš reči.";
        assert_eq!(transcript_from_srt(srt), "Zdravo! 123 još reči.");
    }

    #[test]
    fn transliterates_serbian_cyrillic() {
        assert_eq!(cyrillic_to_latin("Љубав и Његош"), "Ljubav i Njegoš");
        assert_eq!(cyrillic_to_latin("ЉУБАВ"), "LJUBAV");
    }

    #[test]
    fn splits_subtitle_words_proportionally() {
        let segment = Segment {
            start_seconds: 1.0,
            end_seconds: 4.0,
            text: "Ovo je test titla".to_string(),
            tokens: Vec::new(),
        };
        let chunks = split_segment_words(&segment, 3);
        assert_eq!(chunks[0].2, "Ovo je test");
        assert_eq!(chunks[1].2, "titla");
        assert_eq!(from_ms(chunks[0].0), "00:00:01,000");
        assert_eq!(from_ms(chunks[1].1), "00:00:04,000");
    }
}
