//! Calendar invitations (.ics): the first event's title, time, description and call link, read
//! on this computer. Nothing connects to a mail or calendar account.

use chrono::{FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::Serialize;

use crate::interviews::Stage;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Invite {
    /// The event's title as it is.
    pub summary: String,
    pub company: String,
    pub role: String,
    pub stage: Stage,
    /// Local time as the card form gives it ("2026-12-22T15:00").
    pub at: Option<String>,
    pub minutes: Option<u32>,
    /// The video call, if one is named.
    pub link: Option<String>,
    pub notes: String,
}

/// Lines with their continuations joined (RFC 5545 folding).
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.lines() {
        if let Some(rest) = raw.strip_prefix([' ', '\t'])
            && let Some(last) = out.last_mut()
        {
            last.push_str(rest);
            continue;
        }
        out.push(raw.to_owned());
    }
    out
}

struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

fn prop(line: &str) -> Option<Prop> {
    // The value starts at the first colon outside a quoted parameter.
    let mut quoted = false;
    let at = line.char_indices().find(|&(_, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        c == ':' && !quoted
    })?;
    let (head, value) = (&line[..at.0], &line[at.0 + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.trim().to_ascii_uppercase();
    let params = parts
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_uppercase(), v.trim().trim_matches('"').to_owned()))
        .collect();
    Some(Prop { name, params, value: value.to_owned() })
}

fn unescape(v: &str) -> String {
    let mut out = String::new();
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// "+0100", "-0530" → seconds east of UTC.
fn offset(v: &str) -> Option<i32> {
    let v = v.trim();
    let (sign, digits) = match v.as_bytes().first()? {
        b'+' => (1, &v[1..]),
        b'-' => (-1, &v[1..]),
        _ => (1, v),
    };
    // Byte ranges only on ASCII: a multibyte letter would split mid-character.
    if !digits.is_ascii() {
        return None;
    }
    let h: i32 = digits.get(..2)?.parse().ok()?;
    let m: i32 = digits.get(2..4)?.parse().ok()?;
    Some(sign * (h * 3600 + m * 60))
}

/// The offsets a VTIMEZONE names: standard and daylight time.
#[derive(Default)]
struct Zone {
    id: String,
    standard: Option<i32>,
    daylight: Option<i32>,
}

impl Zone {
    /// Daylight time roughly April to October (the northern half, where most invites come from).
    fn at(&self, naive: NaiveDateTime) -> Option<i32> {
        let month = naive.format("%m").to_string().parse::<u32>().unwrap_or(1);
        let summer = (4..=10).contains(&month);
        if summer { self.daylight.or(self.standard) } else { self.standard.or(self.daylight) }
    }
}

/// A DTSTART/DTEND value as local time; all-day events start at 9:00.
fn time(p: &Prop, zones: &[Zone]) -> Option<NaiveDateTime> {
    let v = p.value.trim();
    if v.len() == 8 {
        return NaiveDate::parse_from_str(v, "%Y%m%d").ok()?.and_hms_opt(9, 0, 0);
    }
    let (body, utc) = match v.strip_suffix(['Z', 'z']) {
        Some(b) => (b, true),
        None => (v, false),
    };
    let naive = NaiveDateTime::parse_from_str(body, "%Y%m%dT%H%M%S").ok()?;
    if utc {
        return Some(Utc.from_utc_datetime(&naive).with_timezone(&Local).naive_local());
    }
    let tzid = p.params.iter().find(|(k, _)| k == "TZID").map(|(_, v)| v.as_str());
    let shifted = tzid
        .and_then(|id| zones.iter().find(|z| z.id == id))
        .and_then(|z| z.at(naive))
        .and_then(FixedOffset::east_opt)
        .and_then(|o| o.from_local_datetime(&naive).single())
        .map(|d| d.with_timezone(&Local).naive_local());
    // A zone the file does not describe: the time is taken as local.
    Some(shifted.unwrap_or(naive))
}

/// "PT1H30M", "PT45M" → minutes.
fn duration(v: &str) -> Option<u32> {
    let t = v.trim().strip_prefix('P')?;
    let mut minutes = 0u32;
    let mut num = String::new();
    for c in t.chars() {
        match c {
            '0'..='9' => num.push(c),
            'T' => {}
            'W' | 'D' | 'H' | 'M' | 'S' => {
                let n: u32 = num.parse().ok()?;
                num.clear();
                let per = match c {
                    'W' => 7 * 24 * 60,
                    'D' => 24 * 60,
                    'H' => 60,
                    'M' => 1,
                    _ => 0,
                };
                minutes = minutes.checked_add(n.checked_mul(per)?)?;
            }
            _ => return None,
        }
    }
    Some(minutes)
}

pub(crate) const CALL_HOSTS: [&str; 7] = ["meet.google.com", "zoom.us", "teams.microsoft.com", "teams.live.com", "webex.com", "whereby.com", "meet.jit.si"];

fn urls(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '(' | ')' | '[' | ']'))
        .filter(|w| w.starts_with("https://") || w.starts_with("http://"))
        .map(|w| w.trim_end_matches(['.', ',', ';']))
}

/// A video call address in free text (a card's notes).
pub fn link_in(text: &str) -> Option<String> {
    call_link(&[text], "")
}

/// The video call: a known host first, then any address in the location.
fn call_link(sources: &[&str], location: &str) -> Option<String> {
    sources
        .iter()
        .flat_map(|s| urls(s))
        .find(|u| CALL_HOSTS.iter().any(|h| u.contains(h)))
        .or_else(|| urls(location).next())
        .map(str::to_owned)
}

const INTERVIEW_WORDS: [&str; 16] = [
    "interview", "job interview", "invitation", "updated invitation", "call", "meeting", "співбесіда", "співбесіди", "інтерв'ю", "інтерв’ю", "запрошення",
    "intervju", "jobbintervju", "colloquio", "colloquio di lavoro", "invito",
];

fn only_keyword(part: &str) -> bool {
    let p = part.trim().trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    p.is_empty() || INTERVIEW_WORDS.contains(&p.as_str()) || p.split_whitespace().all(|w| INTERVIEW_WORDS.contains(&w) || is_stage_word(w))
}

fn is_stage_word(w: &str) -> bool {
    ["technical", "tech", "hr", "screening", "final", "onsite", "технічна", "фінальна", "teknisk", "tecnico", "with", "з", "із", "med", "con"].contains(&w)
}

/// Words of the stage and of "interview" are taken off the role.
fn clean_role(role: &str) -> String {
    role.split_whitespace()
        .filter(|w| {
            let l = w.to_lowercase();
            !INTERVIEW_WORDS.contains(&l.as_str()) && !["with", "з", "із", "med", "con"].contains(&l.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Company and role from a title like "Interview: Acme — Senior Backend".
fn split_summary(summary: &str) -> (String, String) {
    let mut parts: Vec<String> = vec![summary.to_owned()];
    for sep in [" — ", " – ", " - ", " | ", ": ", " / ", " @ ", " with ", " з ", " із ", " med ", " con "] {
        parts = parts.iter().flat_map(|p| p.split(sep).map(str::to_owned).collect::<Vec<_>>()).collect();
    }
    let parts: Vec<String> = parts.into_iter().map(|p| p.trim().to_owned()).filter(|p| !only_keyword(p)).collect();
    match parts.as_slice() {
        [] => (String::new(), String::new()),
        [one] => (clean_role(one), String::new()),
        [company, rest @ ..] => (company.clone(), clean_role(&rest.join(" — "))),
    }
}

fn stage(text: &str) -> Stage {
    let t = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["system design", "системний дизайн", "systemdesign"]) {
        Stage::SystemDesign
    } else if has(&["technical", "tech ", "coding", "технічн", "кодинг", "teknisk", "tecnic"]) {
        Stage::Technical
    } else if has(&["behavio", "поведінк", "culture", "культур", "values", "atferd"]) {
        Stage::Behavioral
    } else if has(&["final", "onsite", "фінал", "finale"]) {
        Stage::Final
    } else if has(&["hr ", "hr:", "screen", "recruit", "рекрут", "скринінг", "знайомств"]) || t.starts_with("hr") {
        Stage::Hr
    } else {
        Stage::Other
    }
}

/// The first event of an invitation.
pub fn parse(text: &str) -> Option<Invite> {
    let lines = unfold(text);
    let mut zones: Vec<Zone> = Vec::new();
    let mut zone: Option<Zone> = None;
    let mut part = "";
    let mut event: Vec<Prop> = Vec::new();
    let mut in_event = false;
    for line in &lines {
        let Some(p) = prop(line) else { continue };
        match (p.name.as_str(), p.value.trim().to_ascii_uppercase().as_str()) {
            ("BEGIN", "VTIMEZONE") => zone = Some(Zone::default()),
            ("END", "VTIMEZONE") => zones.extend(zone.take()),
            ("BEGIN", "STANDARD") => part = "standard",
            ("BEGIN", "DAYLIGHT") => part = "daylight",
            ("END", "STANDARD" | "DAYLIGHT") => part = "",
            ("BEGIN", "VEVENT") if event.is_empty() => in_event = true,
            ("END", "VEVENT") => in_event = false,
            ("BEGIN" | "END", _) => {}
            _ if in_event => event.push(p),
            _ => {
                if let Some(z) = zone.as_mut() {
                    match (p.name.as_str(), part) {
                        ("TZID", _) => z.id = p.value.trim().to_owned(),
                        ("TZOFFSETTO", "standard") => z.standard = offset(&p.value),
                        ("TZOFFSETTO", "daylight") => z.daylight = offset(&p.value),
                        _ => {}
                    }
                }
            }
        }
    }
    if event.is_empty() {
        return None;
    }
    let get = |name: &str| event.iter().find(|p| p.name == name);
    let text_of = |name: &str| get(name).map(|p| unescape(p.value.trim())).unwrap_or_default();
    let summary = text_of("SUMMARY");
    let description = text_of("DESCRIPTION");
    let location = text_of("LOCATION");
    let start = get("DTSTART").and_then(|p| time(p, &zones));
    let end = get("DTEND").and_then(|p| time(p, &zones));
    let minutes = match (start, end) {
        (Some(s), Some(e)) if e > s => u32::try_from((e - s).num_minutes()).ok(),
        _ => get("DURATION").and_then(|p| duration(&p.value)),
    };
    let conference = text_of("X-GOOGLE-CONFERENCE");
    let url = text_of("URL");
    let link = call_link(&[&conference, &url, &location, &description], &location);
    let (company, role) = split_summary(&summary);
    let notes: String = description.trim().chars().take(1500).collect();
    Some(Invite {
        stage: stage(&format!("{summary} {description}")),
        summary,
        company,
        role,
        at: start.map(|t| t.format("%Y-%m-%dT%H:%M").to_string()),
        minutes,
        link,
        notes,
    })
}

#[tauri::command]
pub fn read_invite(text: String) -> Result<Invite, String> {
    parse(&text).ok_or_else(|| crate::i18n::t("ics.err_file"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOGLE: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nDTSTART:20261222T140000Z\r\nDTEND:20261222T150000Z\r\nSUMMARY:Interview: Acme — Senior Backend Engineer\r\nDESCRIPTION:Привіт! Технічна співбесіда з Олею (Team Lead)\\, будьте готові \r\n до live coding.\\nДзвінок: https://meet.google.com/abc-defg-hij\r\nLOCATION:\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn reads_a_google_invite() {
        let i = parse(GOOGLE).unwrap();
        assert_eq!((i.company.as_str(), i.role.as_str()), ("Acme", "Senior Backend Engineer"));
        assert_eq!(i.stage, Stage::Technical);
        assert_eq!(i.minutes, Some(60));
        assert_eq!(i.link.as_deref(), Some("https://meet.google.com/abc-defg-hij"));
        assert!(i.notes.contains("готові до live coding.\nДзвінок"), "{}", i.notes);
        let local = Utc.with_ymd_and_hms(2026, 12, 22, 14, 0, 0).unwrap().with_timezone(&Local);
        assert_eq!(i.at.unwrap(), local.format("%Y-%m-%dT%H:%M").to_string());
    }

    #[test]
    fn uses_the_offsets_an_outlook_invite_describes() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VTIMEZONE\nTZID:W. Europe Standard Time\nBEGIN:STANDARD\nTZOFFSETTO:+0100\nEND:STANDARD\nBEGIN:DAYLIGHT\nTZOFFSETTO:+0200\nEND:DAYLIGHT\nEND:VTIMEZONE\nBEGIN:VEVENT\nSUMMARY;LANGUAGE=en-US:Globex / Platform Engineer HR screening\nDTSTART;TZID=\"W. Europe Standard Time\":20261215T100000\nDURATION:PT45M\nLOCATION:https://teams.microsoft.com/l/meetup-join/xyz\nEND:VEVENT\nEND:VCALENDAR";
        let i = parse(text).unwrap();
        assert_eq!((i.company.as_str(), i.role.as_str(), i.stage), ("Globex", "Platform Engineer HR screening", Stage::Hr));
        assert_eq!(i.minutes, Some(45));
        assert!(i.link.unwrap().starts_with("https://teams.microsoft.com/"));
        let expected = FixedOffset::east_opt(3600).unwrap().with_ymd_and_hms(2026, 12, 15, 10, 0, 0).unwrap().with_timezone(&Local);
        assert_eq!(i.at.unwrap(), expected.format("%Y-%m-%dT%H:%M").to_string());
    }

    #[test]
    fn reads_other_titles_and_plain_times() {
        let one = |summary: &str| split_summary(summary);
        assert_eq!(one("Співбесіда з Acme"), ("Acme".into(), String::new()));
        assert_eq!(one("Initech - Backend interview"), ("Initech".into(), "Backend".into()));
        assert_eq!(one("Interview"), (String::new(), String::new()));
        let i = parse("BEGIN:VEVENT\nSUMMARY:Final with CTO\nDTSTART;VALUE=DATE:20261230\nEND:VEVENT").unwrap();
        assert_eq!((i.at.as_deref(), i.stage), (Some("2026-12-30T09:00"), Stage::Final));
        let floating = parse("BEGIN:VEVENT\nSUMMARY:X\nDTSTART:20261230T153000\nEND:VEVENT").unwrap();
        assert_eq!(floating.at.as_deref(), Some("2026-12-30T15:30"), "no zone: taken as local");
    }

    #[test]
    fn refuses_files_without_an_event() {
        assert!(parse("BEGIN:VCALENDAR\nEND:VCALENDAR").is_none());
        assert!(parse("not a calendar").is_none());
        assert_eq!(duration("PT1H30M"), Some(90));
        assert_eq!(offset("-0530"), Some(-(5 * 3600 + 30 * 60)));
        // Hostile files: no panic, just nothing.
        assert_eq!(offset("+0ї00"), None);
        assert_eq!(offset("ї"), None);
        assert_eq!(offset("+01"), None);
        assert_eq!(duration("P99999999W"), None);
        assert_eq!(duration("PT99999999999999999999H"), None);
        assert!(parse("BEGIN:VEVENT\nDTSTART;TZID=Ї:2026ї\nDURATION:P99999999W\nEND:VEVENT").is_some());
    }
}
