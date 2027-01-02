//! Đọc lời bài hát định dạng LRC, lưu đệm 30 bài trong RAM và hẹn đúng lúc đổi câu.

use std::borrow::Cow;
use std::collections::VecDeque;

use crate::config::LyricsScript;
use crate::data::{Media, Ms};

/// Số bài gần nhất giữ lời trong RAM.
pub const CACHE_MAX: usize = 30;

/// Khoá định danh một bài hát để hỏi và lưu đệm lời.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct TrackKey {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Độ dài làm tròn theo giây. `0` là không biết.
    pub duration_s: u32,
}

/// Một mốc lời trong file LRC. `text` rỗng là đoạn không lời.
#[derive(Clone, Debug, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct LyricLine {
    pub at: Ms,
    pub text: String,
    pub romanization: Option<String>,
    pub translation: Option<String>,
    /// Thời gian tuyệt đối và số ký tự đứng trước mốc trong câu đã bỏ thẻ.
    pub words: Vec<(Ms, usize)>,
}

impl LyricLine {
    /// Main text and optional pronunciation. Empty lines stay instrumental breaks.
    pub fn display(&self, script: LyricsScript) -> (&str, Option<&str>) {
        let original = self.text.as_str();
        let roman = self.romanization.as_deref().map(str::trim)
            .filter(|s| !original.is_empty() && !s.is_empty() && *s != original.trim());
        match script {
            LyricsScript::Original => (original, None),
            LyricsScript::Romanized => (roman.unwrap_or(original), None),
            LyricsScript::Both => (original, roman),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Provider {
    #[default]
    Lrclib,
    BetterLyrics,
}

/// Lời bài hát đã sắp theo thời gian tăng dần.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lyrics {
    pub lines: Vec<LyricLine>,
    pub plain: bool,
    pub provider: Provider,
    /// Chỉ số câu dùng để đo pill, tính một lần khi nhận lời.
    typical: Option<usize>,
}

/// Tạo khoá tìm lời từ thông tin bài đang phát. Trả `None` khi chưa có tên bài.
pub fn track_key(media: &Media) -> Option<TrackKey> {
    let title = media.title.trim();
    if title.is_empty() {
        return None;
    }
    let artist = media.artist.trim().to_string();
    let duration_s = (media.length.saturating_add(500) / 1_000) as u32;
    Some(TrackKey { title: title.to_string(), artist, album: media.album.trim().into(), duration_s })
}

/// Tính vị trí hiện tại của bài hát (mili giây) từ [`Media::position`] và [`Media::at`].
pub fn media_position(media: &Media, now: Ms) -> Ms {
    let pos = if media.playing { media.position.saturating_add(now.saturating_sub(media.at).saturating_mul(u64::from(media.rate_milli)) / 1000) } else { media.position };
    if media.length > 0 { pos.min(media.length) } else { pos }
}

/// Đọc chuỗi LRC (`syncedLyrics`) thành danh sách câu theo thời gian.
pub fn parse_lrc(raw: &str) -> Lyrics {
    let mut offset_ms: i64 = 0;
    let mut lines: Vec<LyricLine> = Vec::new();
    // Một dòng có thể lặp hàng nghìn mốc, không nhân bản vô hạn dữ liệu từ mạng.
    let mut budget = 512 * 1024;
    let raw = mend(raw);
    // Dòng vừa đọc, khi nó chỉ có một mốc. Mốc từng chữ có thể nằm ở dòng ngay sau.
    let mut single: Option<usize> = None;

    for line in raw.lines() {
        let mut rest = line.trim();
        if rest.is_empty() {
            continue;
        }
        if let Some(i) = single.take()
            && let Some(words) = word_block(rest, &lines[i])
        {
            lines[i].words = words;
            continue;
        }
        let mut stamps = Vec::new();
        let mut handled_meta = false;
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some(close) = after_open.find(']') else {
                break;
            };
            let tag = after_open[..close].trim();
            if let Some(ms) = parse_timestamp(tag) {
                stamps.push(ms);
                rest = &after_open[close + 1..];
            } else {
                if let Some((k, v)) = tag.split_once(':')
                    && k.trim().eq_ignore_ascii_case("offset")
                    && let Ok(val) = v.trim().parse::<i64>()
                {
                    offset_ms = val;
                }
                handled_meta = true;
                break;
            }
        }
        if stamps.is_empty() || handled_meta {
            continue;
        }
        let (mut text, words) = split_words(voice(rest));
        // Nốt nhạc đứng một mình là đoạn không lời.
        if text.chars().all(|c| "♪♫♬♩ ".contains(c)) {
            text.clear();
        }
        for &ms in &stamps {
            let cost = text.len() + words.len() * 16 + 64;
            if cost > budget || lines.len() >= 4096 {
                break;
            }
            budget -= cost;
            let words = words.iter().map(|&(at, i)| (ms.saturating_add(at.saturating_sub(stamps[0])), i)).collect();
            lines.push(LyricLine { at: ms, text: text.clone(), words, romanization: None, translation: None });
            single = (stamps.len() == 1).then(|| lines.len() - 1);
        }
    }
    for line in &mut lines {
        // Theo chuẩn LRC, offset dương đẩy lời sớm hơn.
        let shift = |t: Ms| t.saturating_add_signed(offset_ms.saturating_neg());
        line.at = shift(line.at);
        for (at, _) in &mut line.words {
            *at = shift(*at);
        }
    }
    lines.sort_by_key(|l| l.at);

    // Alternate text can share a timestamp. Keep a rest only when the whole group is blank.
    let mut deduped: Vec<LyricLine> = Vec::with_capacity(lines.len());
    let mut start = 0;
    for line in lines {
        if deduped.len() - start >= 32 && deduped.last().is_some_and(|l| l.at == line.at) { continue; }
        if deduped.last().is_none_or(|last| last.at != line.at) {
            start = deduped.len();
        } else if line.text.is_empty() {
            continue;
        } else if deduped[start].text.is_empty() {
            deduped.pop();
        } else if let Some(same) = deduped[start..].iter_mut().find(|l| l.text == line.text) {
            if same.words.is_empty() {
                same.words = line.words;
            }
            continue;
        }
        deduped.push(line);
    }
    Lyrics::synced(deduped, Provider::Lrclib)
}

/// Nhịp chữ ước lượng cho câu chỉ có mốc đầu câu, chia theo số âm tiết và chỗ ngắt. `end` là lúc câu sau bắt đầu.
/// Câu ngắn trước đoạn nghỉ dài vẫn sáng hết theo tốc độ hát thường, không kéo lê tới câu sau.
pub fn guess_words(text: &str, at: Ms, end: Ms) -> Vec<(Ms, usize)> {
    const SLOWEST: f32 = 650.;
    let mut parts: Vec<(usize, f32)> = Vec::new();
    let mut gap = true;
    for (i, c) in text.chars().enumerate() {
        if c.is_whitespace() {
            gap = true;
            continue;
        }
        // Chữ Hán và kana viết liền, mỗi chữ là một nhịp. Hangul tách theo từ, mỗi chữ một âm tiết.
        // Dakuten và handakuten dạng kết hợp thuộc về chữ kana đứng trước.
        if matches!(c, '\u{3099}' | '\u{309a}') {
            continue;
        }
        let cjk = matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}');
        if gap || cjk {
            parts.push((i, 0.));
        }
        gap = false;
        let Some((_, beats)) = parts.last_mut() else { continue };
        *beats += if cjk || matches!(c, '\u{ac00}'..='\u{d7a3}') {
            1.
        } else if ",.;:!?…".contains(c) {
            0.5
        } else if c.is_alphanumeric() {
            0.28
        } else {
            0.
        };
    }
    let beats = |b: f32| b.max(0.6);
    let total: f32 = parts.iter().map(|&(_, b)| beats(b)).sum();
    let span = (end.saturating_sub(at) as f32 * 0.92).min(total * SLOWEST);
    if parts.is_empty() || span < 1. {
        return Vec::new();
    }
    let mut done = 0.;
    let mut marks: Vec<_> = parts.iter().map(|&(i, b)| {
        let mark = (at + (span * done / total) as Ms, i);
        done += beats(b);
        mark
    }).collect();
    marks.push((at + span as Ms, text.chars().count()));
    marks
}

/// Vài bản trên LRCLIB bị đăng hỏng: chỗ xuống dòng thành chữ `\n`, hoặc chỉ còn chữ `n`, nên cả bài dính thành một câu.
fn mend(raw: &str) -> Cow<'_, str> {
    if raw.trim().contains('\n') || !(raw.contains("\\n") || raw.contains("n[") || raw.contains("n<")) {
        return Cow::Borrowed(raw);
    }
    let raw = raw.replace("\\r", "").replace("\\n", "\n");
    if raw.contains('\n') {
        return Cow::Owned(raw);
    }
    let mut out = String::with_capacity(raw.len() + 64);
    let mut from = 0;
    for (i, _) in raw.match_indices(['[', '<']) {
        let tag = &raw[i + 1..];
        let tag = &tag[..tag.find([']', '>']).unwrap_or(0)];
        let opens = if raw[i..].starts_with('[') { parse_timestamp(tag).is_some() } else { tag.matches(':').count() >= 2 };
        if opens && i > from && let Some(before) = raw[from..i].strip_suffix('n') {
            out.push_str(before);
            out.push('\n');
            from = i;
        }
    }
    let last = &raw[from..];
    out.push_str(last.strip_suffix(">n").map_or(last, |_| &last[..last.len() - 1]));
    Cow::Owned(out)
}

/// Bỏ dấu ca sĩ đầu câu: `{agent:v1}`, `{bg}`, `v2:`.
fn voice(text: &str) -> &str {
    let mut text = text.trim();
    while let Some((tag, rest)) = text.strip_prefix('{').and_then(|t| t.split_once('}'))
        && tag.len() <= 24
        && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b":_- ".contains(&b))
    {
        text = rest.trim_start();
    }
    match text.split_once(':') {
        Some((who, rest)) if who == "bg" || who.strip_prefix('v').is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit()) => rest.trim_start(),
        _ => text,
    }
}

/// Mốc từng chữ dạng `<Baby,:16.987:17.312|come:17.312:17.581>`, tính bằng giây. `None` khi không phải dạng này.
fn word_block(block: &str, line: &LyricLine) -> Option<Vec<(Ms, usize)>> {
    let block = block.strip_prefix('<')?.strip_suffix('>')?;
    let ms = |s: &str| s.parse::<f64>().ok().filter(|v| (0.0..86_400.0).contains(v)).map(|v| (v * 1000.0).round() as Ms);
    let (mut words, mut from, mut end) = (Vec::new(), 0, 0);
    for part in block.split('|') {
        let (rest, stop) = part.rsplit_once(':')?;
        let (word, start) = rest.rsplit_once(':')?;
        let start = ms(start)?;
        end = ms(stop)?;
        // Chữ không khớp câu hoặc mốc chạy lùi thì bỏ mốc từng chữ, cả câu vẫn sáng như thường.
        let Some(at) = line.text[from..].find(word) else { return Some(Vec::new()) };
        if word.is_empty() || words.len() >= 256 || words.last().is_some_and(|&(t, _)| t >= start) {
            return Some(Vec::new());
        }
        words.push((start, line.text[..from + at].chars().count()));
        from += at + word.len();
    }
    if words.last().is_none_or(|&(t, _)| t >= end) {
        return Some(Vec::new());
    }
    words.push((end, line.text.chars().count()));
    Some(words)
}

pub fn parse_plain(raw: &str) -> Option<Lyrics> {
    // Lời thường mà còn mốc thời gian là bản đăng nhầm chỗ, chữ phải được gỡ khỏi mốc.
    let timed = parse_lrc(raw).lines;
    let clean = timed.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
    let raw = if clean.trim().is_empty() { raw } else { &clean };
    let lines: Vec<_> = raw
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(4096)
        .map(|text| LyricLine { at: 0, text: text.into(), words: Vec::new(), romanization: None, translation: None })
        .collect();
    (!lines.is_empty()).then_some(Lyrics { lines, plain: true, ..Lyrics::default() })
}

fn split_words(mut rest: &str) -> (String, Vec<(Ms, usize)>) {
    let mut text = String::new();
    let mut words = Vec::new();
    let mut count = 0;
    let mut valid = true;
    while let Some((part, after)) = rest.split_once('<') {
        text.push_str(part);
        count += part.chars().count();
        if let Some((tag, _)) = after[..after.floor_char_boundary(32)].split_once('>')
            && let Some(at) = parse_timestamp(tag)
        {
            valid &= words.len() < 256 && words.last().is_none_or(|&(t, i)| t < at && i < count);
            if valid {
                words.push((at, count));
            }
            rest = &after[tag.len() + 1..];
        } else {
            text.push('<');
            count += 1;
            rest = after;
        }
    }
    text.push_str(rest);
    let clean = text.trim();
    let skip = text[..text.len() - text.trim_start().len()].chars().count();
    let len = clean.chars().count();
    for (_, i) in &mut words {
        *i = i.saturating_sub(skip).min(len);
    }
    if !valid || words.len() < 2 {
        words.clear();
    }
    (clean.into(), words)
}

fn parse_timestamp(tag: &str) -> Option<Ms> {
    let (min_str, sec_part) = tag.split_once(':')?;
    if min_str.is_empty() || !min_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mins: u64 = min_str.parse().ok()?;
    let (sec_str, frac_str) = match sec_part.split_once(['.', ':']) {
        Some((s, f)) => (s, Some(f)),
        None => (sec_part, None),
    };
    if sec_str.is_empty() || !sec_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let secs: u64 = sec_str.parse().ok()?;
    if secs >= 60 {
        return None;
    }
    let frac_ms: u64 = match frac_str {
        None | Some("") => 0,
        Some(f) => {
            if !f.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let b = f.as_bytes();
            let d0 = u64::from(b[0] - b'0');
            let d1 = b.get(1).map_or(0, |&c| u64::from(c - b'0'));
            let d2 = b.get(2).map_or(0, |&c| u64::from(c - b'0'));
            d0 * 100 + d1 * 10 + d2
        }
    };
    mins.checked_mul(60_000)?.checked_add(secs * 1_000 + frac_ms)
}

impl Lyrics {
    pub fn synced(lines: Vec<LyricLine>, provider: Provider) -> Self {
        let mut sizes: Vec<_> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.text.is_empty())
            .map(|(i, l)| (l.text.chars().count(), i))
            .collect();
        sizes.sort_unstable();
        let typical = sizes.get(sizes.len() * 9 / 10).map(|&(_, i)| i);
        Self { lines, typical, plain: false, provider }
    }

    pub(crate) fn typical_text(&self, script: LyricsScript) -> Option<&str> {
        Some(self.lines[self.typical?].display(script).0)
    }

    /// All rows at the current timestamp, in source order. The next row ends their shared interval.
    pub fn active_rows(&self, pos: Ms) -> std::ops::Range<usize> {
        if self.plain {
            return 0..0;
        }
        let end = self.lines.partition_point(|l| l.at <= pos);
        let Some(last) = self.lines[..end].last() else { return 0..0 };
        self.lines[..end].partition_point(|l| l.at < last.at)..end
    }

    /// Câu đang hát ở vị trí `pos`. `None` trước câu đầu hoặc ở đoạn không lời.
    pub fn line_at(&self, pos: Ms) -> Option<&str> {
        self.line_at_script(pos, LyricsScript::Original)
    }

    pub(crate) fn line_at_script(&self, pos: Ms, script: LyricsScript) -> Option<&str> {
        let text = self.lines[self.active_rows(pos).next()?].display(script).0;
        (!text.is_empty()).then_some(text)
    }

    /// Đang ở đoạn dạo dài không có lời. Khoảng lặng ngắn giữa hai câu thì không tính, để pill khỏi co giãn liên tục.
    pub fn rests_at(&self, pos: Ms) -> bool {
        if self.plain || self.line_at(pos).is_some() {
            return self.plain;
        }
        let idx = self.lines.partition_point(|l| l.at <= pos);
        let from = idx.checked_sub(1).map_or(0, |i| self.lines[i].at);
        let to = self.lines[idx..].iter().find(|l| !l.text.is_empty()).map_or(Ms::MAX, |l| l.at);
        to - from >= LONG_REST
    }
}

/// Bộ nhớ đệm lời của 30 bài gần nhất và yêu cầu đang chờ.
#[derive(Default)]
pub struct LyricsState {
    cache: VecDeque<(TrackKey, Option<Lyrics>)>,
    pub(crate) pending: Option<TrackKey>,
    failed: VecDeque<TrackKey>,
    pub preview: Option<usize>,
    pub resume: Option<Ms>,
    pub menu: Option<usize>,
}

impl LyricsState {
    pub fn get(&self, key: &TrackKey) -> Option<&Option<Lyrics>> {
        self.cache.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Nếu bài chưa có trong đệm và chưa đang hỏi thì đánh dấu đang hỏi và trả về khoá.
    pub fn request_if_needed(&mut self, key: TrackKey) -> Option<TrackKey> {
        if let Some(pos) = self.cache.iter().position(|(k, _)| k == &key) {
            if pos > 0
                && let Some(entry) = self.cache.remove(pos)
            {
                self.cache.push_front(entry);
            }
            return None;
        }
        if self.pending.as_ref() == Some(&key) {
            return None;
        }
        self.pending = Some(key.clone());
        Some(key)
    }

    /// Lưu kết quả từ nguồn vào đầu đệm (tối đa [`CACHE_MAX`] bài).
    pub fn insert(&mut self, key: TrackKey, lyrics: Option<Lyrics>) {
        if self.pending.as_ref() == Some(&key) {
            self.pending = None;
        }
        if let Some(pos) = self.cache.iter().position(|(k, _)| k == &key) {
            self.cache.remove(pos);
        }
        self.failed.retain(|k| k != &key);
        self.cache.push_front((key, lyrics));
        self.cache.truncate(CACHE_MAX);
    }

    pub fn retry(&mut self, key: &TrackKey) {
        self.cache.retain(|(k, _)| k != key);
        self.failed.retain(|k| k != key);
    }

    pub fn failed(&self, key: &TrackKey) -> bool {
        self.failed.contains(key)
    }

    pub fn fail(&mut self, key: TrackKey) {
        self.insert(key.clone(), None);
        self.failed.push_front(key);
        self.failed.truncate(CACHE_MAX);
    }

    pub fn follow(&mut self) {
        self.preview = None;
        self.resume = None;
        self.menu = None;
    }

    pub fn typical_long_line(&self, media: &Media) -> Option<&str> {
        self.get(&track_key(media)?)?.as_ref()?.typical_text(LyricsScript::Original)
    }
}

const LONG_REST: Ms = 8_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LyricDo {
    Scroll(i32),
    Follow,
    Menu(usize),
    Copy(bool),
    Seek(u64, usize),
    Sync(u64, Option<usize>),
    Retry,
    Enable,
}

impl TrackKey {
    /// Khoá cho lớp chữ và thao tác tua, tránh dùng câu của bài trước.
    pub fn id(&self) -> u64 {
        self.artist
            .bytes()
            .chain([0])
            .chain(self.title.bytes())
            .chain([0])
            .chain(self.album.bytes())
            .chain(self.duration_s.to_le_bytes())
            .fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::config::Config;
    use crate::data::{Net, Saved};
    use crate::msg::{Effect, Event, Msg};

    fn sample_media(title: &str, pos: Ms, at: Ms, playing: bool) -> Media {
        Media {
            title: title.into(),
            artist: "Ca sĩ".into(),
            album: String::new(),
            cover: None,
            backdrop: None,
            playing,
            position: pos,
            at,
            length: 200_000,
            rate_milli: 1000,
            can_prev: true,
            can_next: true,
            can_seek: true,
            video: false,
        }
    }

    #[test]
    fn kana_combining_marks_stay_with_their_base() {
        let offsets = |s| guess_words(s, 0, 1000).into_iter().map(|m| m.1).collect::<Vec<_>>();
        assert_eq!(offsets("か\u{3099}は\u{309a}"), [0, 2, 4]);
        assert_eq!(offsets("a\u{301} b"), [0, 3, 4]);
    }

    #[test]
    fn guessed_words_stay_inside_the_line_and_follow_the_beat() {
        // Câu sát nhau: sáng hết ngay trước câu sau, từ dài và chỗ ngắt lâu hơn từ ngắn.
        let w = guess_words("Gió, nghiêng về", 10_000, 11_000);
        assert_eq!(w.iter().map(|m| m.1).collect::<Vec<_>>(), [0, 5, 13, 15]);
        assert!(w.is_sorted() && w[0].0 == 10_000 && w[3].0 == 10_920);
        assert!(w[2].0 - w[1].0 > w[3].0 - w[2].0);
        // Nghỉ dài sau câu: không kéo lê.
        assert!(guess_words("Hey", 0, 30_000).last().unwrap().0 < 600);
        // Chữ Hán từng chữ, Hangul từng từ.
        assert_eq!(guess_words("我愛你", 0, 900).len(), 4);
        assert_eq!(guess_words("이 여름 위를", 0, 3_000).iter().map(|m| m.1).collect::<Vec<_>>(), [0, 2, 5, 7]);
        assert!(guess_words("  ", 0, 900).is_empty() && guess_words("a", 5, 5).is_empty());
    }

    #[test]
    fn broken_lrclib_upload_becomes_normal_lines() {
        // Dạng thật của một bản ghi hỏng trên LRCLIB, chữ được viết lại.
        let raw = "[00:08.55]{agent:v1}Yeahn<Yeah:8.555:9.015>n[00:13.06]{agent:v2}Nắng, lênn<Nắng,:13.065:13.594|lên:14.852:15.757>n[00:16.98]Đi về đâun<Đi:16.98:17.3|về:17.3:17.5|đâu:17.5:18>n";
        for raw in [raw.to_string(), raw.replace("n<", "\\n<").replace(">n", ">\\n"), raw.replace("n<", "\n<").replace(">n", ">\n")] {
            let l = parse_lrc(&raw);
            let text: Vec<_> = l.lines.iter().map(|l| (l.at, l.text.as_str())).collect();
            assert_eq!(text, [(8_550, "Yeah"), (13_060, "Nắng, lên"), (16_980, "Đi về đâu")]);
            assert_eq!(l.lines[1].words, [(13_065, 0), (14_852, 6), (15_757, 9)]);
            assert_eq!(l.lines[2].words, [(16_980, 0), (17_300, 3), (17_500, 6), (18_000, 9)]);
            let plain = parse_plain(&raw).unwrap();
            assert_eq!(plain.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Yeah", "Nắng, lên", "Đi về đâu"]);
        }
    }

    #[test]
    fn odd_marks_never_reach_the_screen() {
        let l = parse_lrc("[00:01]v2: Một\n[00:03]♪\n[00:09]{bg}Hai {tim}\n[00:12]bg: Ba\n<lạc:1:0>\n[00:15]Ôn [x] nối\n[00:18]view: 5");
        let text: Vec<_> = l.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(text, ["Một", "", "Hai {tim}", "Ba", "Ôn [x] nối", "view: 5"]);
        assert!(l.lines.iter().all(|l| l.words.is_empty()));
        // Chữ n cuối câu của bản lành không bị đụng tới.
        assert_eq!(parse_lrc("[00:01]Nắng vàn\n[00:02]Con\n").lines[0].text, "Nắng vàn");
        assert_eq!(parse_lrc("[00:01]Chỉ một câu n").lines[0].text, "Chỉ một câu n");
    }

    #[test]
    fn only_long_breaks_count_as_rest() {
        let l = parse_lrc("[00:12.00]Một\n[00:20.00]\n[00:24.00]Hai\n[00:30.00]\n[00:50.00]Ba\n[00:55.00]");
        for (pos, rest) in [(0, true), (12_000, false), (21_000, false), (25_000, false), (31_000, true), (49_000, true), (51_000, false), (56_000, true)] {
            assert_eq!(l.rests_at(pos), rest, "{pos}");
        }
    }

    #[test]
    fn simultaneous_lines_keep_source_order_timing_and_one_copy_per_text() {
        let song = parse_lrc("[00:01]\n[00:01]<00:01>테스트<00:02>\n[00:01]Test B\n[00:01]테스트\n[00:01]♪\n[00:03]\n[00:03]");
        assert_eq!(song.lines.len(), 3);
        assert_eq!(song.active_rows(2999), 0..2);
        assert_eq!(song.active_rows(3000), 2..3);
        assert_eq!(song.line_at(999), None);
        assert_eq!(song.line_at(1000), Some("테스트"));
        assert_eq!(song.lines[0].words, [(1000, 0), (2000, 3)]);
        assert_eq!(song.lines[1].text, "Test B");
        assert_eq!(song.line_at(3000), None);
    }

    #[test]
    fn parse_lrc_supports_multi_tags_precision_offset_and_instrumental() {
        let raw = "\
[ar:Demo]
[ti:Song]
[offset:500]
[00:10.50] Câu đầu tiên
[00:15.5][00:30.250] Điệp khúc
[00:20.00]
[00:25.00] Câu sau đoạn nhạc
";
        let lyr = parse_lrc(raw);
        // offset +500 ms -> mọi mốc sớm hơn 500 ms.
        assert_eq!(lyr.line_at(9_999), None);
        assert_eq!(lyr.line_at(10_000), Some("Câu đầu tiên"));
        assert_eq!(lyr.line_at(15_000), Some("Điệp khúc"));
        assert_eq!(lyr.line_at(19_500), None);
        assert_eq!(lyr.line_at(24_500), Some("Câu sau đoạn nhạc"));
        assert_eq!(lyr.line_at(29_750), Some("Điệp khúc"));
    }

    #[test]
    fn stationary_lyrics_wait_for_the_anchor_before_resuming() {
        use crate::msg::{Action, Page, Place};
        let mut app = App::new(Config::default(), Saved::default());
        let media = sample_media("Track", 0, 6000, true);
        let key = track_key(&media).unwrap();
        app.on(1000, Msg::Event(Event::Media(Some(media))));
        app.on(1000, Msg::Event(Event::Lyrics(key, Some(parse_lrc("[00:00]First\n[00:01]Second")))));
        assert_eq!(app.render_deadlines(1000)[0], Some(7000));
        app.on(2000, Msg::Do(0, Action::Open(Place::Panel(Page::Lyrics))));
        assert_eq!(app.render_deadlines(2000)[0], Some(6000));
        app.on(6000, Msg::Event(Event::Wake));
        assert_eq!(app.current_lyric(), Some("First"));
        assert_eq!(app.render_deadlines(6000)[0], Some(7000));
        app.on(7000, Msg::Event(Event::Wake));
        assert_eq!(app.current_lyric(), Some("Second"));
    }

    #[test]
    fn lyrics_speed_and_skip_keep_the_correct_timeline() {
        let mut app = App::new(Config::default(), Saved::default());
        let mut media = sample_media("Paper", 0, 0, true);
        media.rate_milli = 1500;
        let old = track_key(&media).unwrap();
        app.on(0, Msg::Event(Event::Media(Some(media.clone()))));
        media.title = "Clouds".into();
        let new = track_key(&media).unwrap();
        let fx = app.on(0, Msg::Event(Event::Media(Some(media))));
        assert!(fx.contains(&Effect::CancelLyrics));
        app.on(0, Msg::Event(Event::Lyrics(old.clone(), Some(parse_lrc("[00:00]Old")))));
        assert!(app.lyrics.get(&old).is_none());
        app.on(0, Msg::Event(Event::Lyrics(new, Some(parse_lrc("[00:03]Paper boats")))));
        assert_eq!(app.render_deadlines(0)[0], Some(2000));
        app.on(2000, Msg::Event(Event::Wake));
        assert_eq!(app.current_lyric(), Some("Paper boats"));
    }

    #[test]
    fn rate_changes_do_not_advance_paused_lyrics() {
        let mut m = sample_media("Paper", 4000, 100, true);
        m.rate_milli = 1500;
        assert_eq!(media_position(&m, 1100), 5500);
        m.playing = false;
        assert_eq!(media_position(&m, 1100), 4000);
    }

    #[test]
    fn cache_keeps_30_tracks_and_queries_each_once() {
        let mut st = LyricsState::default();
        let k = |i: u32| TrackKey { album: String::new(), title: format!("Bài {i}"), artist: "A".into(), duration_s: 180 };

        // Hỏi cùng một bài nhiều lần khi đang chờ hoặc đã lưu thì chỉ phát yêu cầu 1 lần.
        assert_eq!(st.request_if_needed(k(0)), Some(k(0)));
        assert_eq!(st.request_if_needed(k(0)), None);
        st.insert(k(0), None);
        assert_eq!(st.request_if_needed(k(0)), None);

        // Chèn thêm 30 bài mới -> tổng vẫn tối đa 30, bài 0 bị đẩy ra.
        for i in 1..=30 {
            st.insert(k(i), Some(parse_lrc("[00:01.00] hi")));
        }
        assert_eq!(st.cache.len(), CACHE_MAX);
        assert!(st.get(&k(0)).is_none());
        assert!(st.get(&k(30)).is_some());
    }

    #[test]
    fn desktop_lyrics_only_wake_for_visible_playback() {
        let mut app = App::new(Config::default(), Saved::default());
        app.config.pill.pages.clear();
        app.saved.desktop.insert("lyrics".into(), Default::default());
        let m = sample_media("Sample", 5_000, 1_000, true);
        let key = track_key(&m).unwrap();
        app.media = Some(m);
        app.lyrics.insert(key, Some(parse_lrc("[00:01]One\n[00:10]Two")));
        assert_eq!(app.render_deadlines(1000)[0], Some(6000));
        assert_eq!(app.render_deadlines(6000)[0], None);
        app.away = true;
        assert_eq!(app.render_deadlines(1000)[0], None);
        app.away = false;
        app.fullscreen = vec![true];
        assert_eq!(app.render_deadlines(1000)[0], None);
        app.fullscreen.clear();
        app.media.as_mut().unwrap().playing = false;
        assert_eq!(app.render_deadlines(1000)[0], None);
        app.media.as_mut().unwrap().playing = true;
        app.saved.desktop.clear();
        assert_eq!(app.render_deadlines(1000)[0], None);
    }

    #[test]
    fn app_fetches_lyrics_wakes_on_line_change_respects_seek_pause_away_and_toggle() {
        let mut app = App::new(Config::default(), Saved::default());
        let m = sample_media("Đêm mưa", 5_000, 1_000, true);
        let key = track_key(&m).unwrap();

        // Khi `config.music.lyrics` bật và nhạc đang phát: hỏi lời đúng 1 lần.
        let fx = app.on(1_000, Msg::Event(Event::Media(Some(m.clone()))));
        assert!(fx.contains(&Effect::FetchLyrics(key.clone())));
        // Mọi màn hình đều đang toàn màn hình thì không hỏi, vì không ai thấy lời.
        let mut hidden = App::new(Config::default(), Saved::default());
        hidden.fullscreen = vec![true, true];
        let fx = hidden.on(1_000, Msg::Event(Event::Media(Some(m.clone()))));
        assert!(!fx.iter().any(|e| matches!(e, Effect::FetchLyrics(_))));
        let fx2 = app.on(1_100, Msg::Event(Event::Media(Some(sample_media("Đêm mưa", 5_100, 1_100, true)))));
        assert!(!fx2.iter().any(|e| matches!(e, Effect::FetchLyrics(_))));

        // Nhận lời: câu 1 lúc 10s, không lời lúc 15s, câu 2 lúc 20s.
        let lyr = parse_lrc("[00:10.00] Câu một\n[00:15.00]\n[00:20.00] Câu hai");
        let fx3 = app.on(1_200, Msg::Event(Event::Lyrics(key, Some(lyr))));
        // Ở t=1200: pos = 5100 + (1200 - 1100) = 5200 -> trước câu đầu -> None, hẹn Wake đúng lúc pos=10000 (t=6000).
        assert_eq!(app.current_lyric(), None);
        assert!(fx3.contains(&Effect::Wake(Some(6_000))));

        // Tới t=6000: hiện "Câu một", hẹn câu tiếp (không lời) lúc pos=15000 (t=11000).
        let fx4 = app.on(6_000, Msg::Event(Event::Wake));
        assert_eq!(app.current_lyric(), Some("Câu một"));
        assert!(fx4.contains(&Effect::Wake(Some(11_000))));

        // Tới t=11000: đoạn không lời -> None (hiện tên bài), hẹn câu 2 lúc pos=20000 (t=16000).
        let fx5 = app.on(11_000, Msg::Event(Event::Wake));
        assert_eq!(app.current_lyric(), None);
        assert!(fx5.contains(&Effect::Wake(Some(16_000))));

        // Tua nhanh tới 21s lúc t=12000 -> lập tức ra "Câu hai".
        app.on(12_000, Msg::Event(Event::Media(Some(sample_media("Đêm mưa", 21_000, 12_000, true)))));
        assert_eq!(app.current_lyric(), Some("Câu hai"));

        // Tua ngược về 11s lúc t=13000 -> lập tức quay về "Câu một", hẹn đổi lúc t=17000.
        let fx_seek = app.on(13_000, Msg::Event(Event::Media(Some(sample_media("Đêm mưa", 11_000, 13_000, true)))));
        assert_eq!(app.current_lyric(), Some("Câu một"));
        assert!(fx_seek.contains(&Effect::Wake(Some(17_000))));

        // Dừng nhạc -> không hẹn Wake cho lời.
        let fx_pause = app.on(13_500, Msg::Event(Event::Media(Some(sample_media("Đêm mưa", 11_500, 13_500, false)))));
        assert!(!fx_pause.contains(&Effect::Wake(Some(17_000))));

        // Phát lại rồi khoá máy -> không hẹn Wake nào.
        app.on(14_000, Msg::Event(Event::Media(Some(sample_media("Đêm mưa", 11_500, 14_000, true)))));
        let fx_away = app.on(14_100, Msg::Event(Event::Away(true)));
        assert!(fx_away.contains(&Effect::Wake(None)));

        // Tắt `config.music.lyrics` -> trả None và không hỏi lời cho bài mới.
        app.on(15_000, Msg::Event(Event::Away(false)));
        let mut cfg = app.config.clone();
        cfg.music.lyrics = false;
        app.on(15_100, Msg::Event(Event::Config(Box::new(cfg))));
        assert_eq!(app.current_lyric(), None);
        let fx_off = app.on(15_200, Msg::Event(Event::Media(Some(sample_media("Bài mới", 0, 15_200, true)))));
        assert!(!fx_off.iter().any(|e| matches!(e, Effect::FetchLyrics(_))));
    }

    #[test]
    fn extended_repeated_out_of_order_and_empty() {
        let l = parse_lrc("[00:09]muộn\n[00:01][00:05]<00:01>Việt <00:02.25>🌙雨<00:03>\n[offset:100]");
        assert_eq!(l.lines[0].text, "Việt 🌙雨");
        assert_eq!(l.lines[1].words, [(4900, 0), (6150, 5), (6900, 7)]);
        assert!(parse_lrc("[00:01]<00:02>A<00:01>B").lines[0].words.is_empty());
        assert!(parse_lrc("[00:90]\n[ar:X]\n").lines.is_empty());
        assert!(parse_plain(" \n ").is_none());
    }

    #[test]
    fn home_prefetches_once_and_lyrics_open_as_a_swipeable_page() {
        use crate::msg::{Action, Page, Place};
        let mut app = App::new(Config::default(), Saved::default());
        let open = |p| Msg::Do(0, Action::Open(Place::Panel(p)));
        app.on(0, open(Page::Home));
        let m = sample_media("Mây", 0, 0, true);
        let key = track_key(&m).unwrap();
        let fx = app.on(0, Msg::Event(Event::Media(Some(m.clone()))));
        assert!(fx.contains(&Effect::FetchLyrics(key.clone())));
        assert!(!app.on(1, Msg::Event(Event::Media(Some(m)))).contains(&Effect::FetchLyrics(key.clone())));
        app.on(2, Msg::Event(Event::Lyrics(key, Some(parse_lrc("[00:03]A")))));
        assert_eq!(app.wake_deadlines(2)[0], None);
        app.on(3, open(Page::Lyrics));
        assert_eq!(app.page_index(), 1);
        assert!(!app.lyrics_from_media());
        assert_eq!(app.wake_deadlines(3)[0], Some(3000));
        app.on(4, Msg::Do(0, Action::Settings(crate::settings::Do::PillPage(0))));
        assert_eq!(app.open.as_ref().unwrap().place, Place::Panel(Page::Home));
        assert_eq!(app.wake_deadlines(4)[0], None);
        app.on(3000, Msg::Do(0, Action::Dismiss));
        app.on(3001, Msg::Do(0, Action::PillClick));
        assert_eq!(app.page_index(), 1);
        assert!(!app.lyrics_from_media());
        app.config.pill.pages.clear();
        app.on(3002, open(Page::Lyrics));
        assert!(app.lyrics_from_media());
        app.on(3003, Msg::Do(0, Action::Back));
        assert_eq!(app.open.as_ref().unwrap().place, Place::Panel(Page::Home));
    }

    #[test]
    fn preview_scroll_starts_from_highlighted_line_in_both_views() {
        use crate::msg::{Action, Page, Place};
        for page in [Page::Home, Page::Lyrics] {
            let mut app = App::new(Config::default(), Saved::default());
            if page == Page::Home {
                app.select_page(1);
            } else {
                app.config.pill.pages.clear();
            }
            let m = sample_media("Gió", 0, 0, true);
            let key = track_key(&m).unwrap();
            app.on(0, Msg::Event(Event::Media(Some(m))));
            app.on(0, Msg::Do(0, Action::Open(Place::Panel(page))));
            let song = parse_lrc("[00:00]A\n[00:00]테스트\n[00:05]B\n[00:09]C");
            app.on(0, Msg::Event(Event::Lyrics(key, Some(song))));
            let scroll = || Msg::Do(0, Action::Lyric(LyricDo::Scroll(-1)));
            // Câu A vẫn đang hát cho đến đúng mốc 5000.
            app.on(4900, scroll());
            assert_eq!(app.lyrics.preview, Some(1));
            app.on(4901, Msg::Do(0, Action::Lyric(LyricDo::Follow)));
            app.config.bar.slide = 0;
            app.on(4902, scroll());
            assert_eq!(app.lyrics.preview, Some(1));
            app.on(9402, Msg::Event(Event::Wake));
            assert_eq!(app.lyrics.preview, None);
        }
    }

    #[test]
    fn old_state_drops_manual_adjustments_and_keeps_other_fields() {
        let saved: Saved = serde_json::from_str(r#"{"lyric_offsets":[[1,500]],"notices_read":45}"#).unwrap();
        assert_eq!(saved.notices_read, 45);
        assert!(serde_json::to_value(saved).unwrap().get("lyric_offsets").is_none());
    }

    #[test]
    fn follow_seek_and_track_changes() {
        use crate::msg::{Action, Page, Place};
        let mut app = App::new(Config::default(), Saved::default());
        let m = sample_media("Phố giấy", 0, 0, true);
        let key = track_key(&m).unwrap();
        app.on(0, Msg::Event(Event::Media(Some(m.clone()))));
        app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Lyrics))));
        let song = parse_lrc("[00:01]Gió\n[00:05]Đồi\n[00:09]Đá");
        let fx = app.on(0, Msg::Event(Event::Lyrics(key.clone(), Some(song))));
        assert!(fx.contains(&Effect::Wake(Some(1000))));
        app.on(999, Msg::Event(Event::Wake));
        assert_eq!(app.wake_deadlines(999)[0], Some(1000));
        let act = |d| Msg::Do(0, Action::Lyric(d));
        app.on(1200, Msg::Event(Event::Wake));
        assert_eq!(app.current_lyric(), Some("Gió"));
        app.on(1500, act(LyricDo::Scroll(-1)));
        assert_eq!(app.lyrics.preview, Some(1));
        app.on(1600, act(LyricDo::Menu(1)));
        assert!(app.on(1700, act(LyricDo::Copy(false))).contains(&Effect::Copy("Đồi".into())));
        app.on(6100, Msg::Event(Event::Wake));
        assert_eq!(app.lyrics.preview, None);
        app.on(6200, act(LyricDo::Seek(key.id(), 2)));
        assert_eq!(app.media.as_ref().unwrap().position, 9000);
        app.on(6400, act(LyricDo::Seek(key.id(), 0)));
        assert_eq!(app.media.as_ref().unwrap().position, 1000);
        app.on(6800, act(LyricDo::Scroll(-2)));
        app.on(6900, Msg::Event(Event::Media(Some(sample_media("Gấp mây", 0, 6900, true)))));
        assert_eq!(app.lyrics.preview, None);
        assert_eq!(app.current_lyric(), None);
    }

    #[test]
    fn paused_hidden_and_disabled_do_not_fetch_and_plain_never_wakes() {
        use crate::msg::{Action, Page, Place};
        let mut app = App::new(Config::default(), Saved::default());
        let mut m = sample_media("Hiên giấy", 0, 0, false);
        let key = track_key(&m).unwrap();
        app.on(0, Msg::Event(Event::Media(Some(m.clone()))));
        let fx = app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Lyrics))));
        assert!(!fx.contains(&Effect::FetchLyrics(key.clone())));
        m.playing = true;
        app.fullscreen = vec![true];
        let fx = app.on(1, Msg::Event(Event::Media(Some(m))));
        assert!(!fx.contains(&Effect::FetchLyrics(key.clone())));
        app.fullscreen = vec![false];
        assert!(app.on(2, Msg::Event(Event::Wake)).contains(&Effect::FetchLyrics(key.clone())));
        app.on(3, Msg::Event(Event::LyricsFailed(key.clone())));
        assert!(app.on(4, Msg::Do(0, Action::Lyric(LyricDo::Retry))).contains(&Effect::FetchLyrics(key.clone())));
        // The connection comes back: search once more. A change of signal alone does not.
        app.on(4, Msg::Event(Event::Net(Net::Offline)));
        app.on(4, Msg::Event(Event::LyricsFailed(key.clone())));
        assert!(app.on(4, Msg::Event(Event::Net(Net::Wifi(3)))).contains(&Effect::FetchLyrics(key.clone())));
        app.on(4, Msg::Event(Event::LyricsFailed(key.clone())));
        assert!(!app.on(4, Msg::Event(Event::Net(Net::Wifi(4)))).contains(&Effect::FetchLyrics(key.clone())));
        let id = key.id();
        app.on(5, Msg::Event(Event::Lyrics(key, parse_plain("A\nB"))));
        app.on(6, Msg::Do(0, Action::Lyric(LyricDo::Scroll(-1))));
        assert_eq!(app.lyrics.preview, Some(1));
        assert_eq!(app.lyrics.resume, None);
        assert!(app.current_lyric().is_none());
        assert!(!app.seeking());
        app.on(7, Msg::Do(0, Action::Lyric(LyricDo::Seek(id, 1))));
        assert!(!app.seeking());
    }
}
