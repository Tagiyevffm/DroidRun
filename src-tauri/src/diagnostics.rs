use crate::models::{CrashRecord, LogEntry};
use anyhow::Result;
use chrono::{Local, TimeZone, Utc};
use regex::Regex;
use std::sync::OnceLock;

fn log_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| {
        Regex::new(r"^(\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d{3})\s+(\d+)\s+(\d+)\s+([VDIWEFA])\s+([^:]+):\s?(.*)$")
            .expect("logcat regex")
    })
}

pub fn parse_logcat(raw: &str) -> Vec<LogEntry> {
    raw.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            if let Some(captures) = log_regex().captures(line) {
                LogEntry {
                    raw: line.to_string(),
                    timestamp: captures.get(1).map(|value| value.as_str().to_string()),
                    pid: captures
                        .get(2)
                        .and_then(|value| value.as_str().parse::<u32>().ok()),
                    level: captures
                        .get(4)
                        .map(|value| match value.as_str() {
                            "V" => "verbose",
                            "D" => "debug",
                            "I" => "info",
                            "W" => "warn",
                            "E" => "error",
                            "F" => "fatal",
                            "A" => "assert",
                            _ => "info",
                        })
                        .unwrap_or("info")
                        .to_string(),
                    tag: captures
                        .get(5)
                        .map(|value| value.as_str().trim().to_string())
                        .unwrap_or_default(),
                    message: captures
                        .get(6)
                        .map(|value| value.as_str().to_string())
                        .unwrap_or_default(),
                    package: None,
                }
            } else {
                LogEntry {
                    raw: line.to_string(),
                    timestamp: None,
                    pid: None,
                    level: "info".to_string(),
                    tag: String::new(),
                    message: line.to_string(),
                    package: None,
                }
            }
        })
        .collect()
}

pub fn detect_crashes(raw: &str) -> Vec<CrashRecord> {
    let mut crashes = Vec::new();
    let lines = raw.lines().collect::<Vec<_>>();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        if line.contains("FATAL EXCEPTION") {
            let mut package = None;
            let mut exception = String::new();
            let mut stack = Vec::new();
            let mut cursor = index + 1;
            while cursor < lines.len() && cursor < index + 120 {
                let candidate = lines[cursor];
                if candidate.contains("--------- beginning of")
                    || (candidate.contains("FATAL EXCEPTION") && cursor > index)
                {
                    break;
                }
                let message = log_regex()
                    .captures(candidate)
                    .and_then(|captures| captures.get(6))
                    .map(|value| value.as_str())
                    .unwrap_or(candidate);
                let trimmed = message.trim();
                if let Some(value) = trimmed.strip_prefix("Process: ") {
                    package = Some(value.split(',').next().unwrap_or(value).trim().to_string());
                } else if trimmed.starts_with("java.")
                    || trimmed.starts_with("android.")
                    || trimmed.starts_with("com.")
                    || trimmed.starts_with("org.")
                    || trimmed.starts_with("at ")
                    || trimmed.starts_with("Caused by:")
                    || trimmed.starts_with("...")
                {
                    if exception.is_empty() && !trimmed.starts_with("at ") {
                        exception = trimmed.to_string();
                    }
                    stack.push(trimmed.to_string());
                } else if trimmed.starts_with("E/") || trimmed.starts_with("E ") {
                    // A new error line ends this crash block.
                    if !stack.is_empty() {
                        break;
                    }
                }
                cursor += 1;
            }
            if !stack.is_empty() || !exception.is_empty() {
                if exception.is_empty() && !stack.is_empty() {
                    exception = stack[0].clone();
                }
                crashes.push(CrashRecord {
                    package,
                    timestamp: crash_timestamp(&lines, index),
                    exception,
                    stack,
                });
            }
            index = cursor;
        } else {
            index += 1;
        }
    }
    crashes
}

fn crash_timestamp(lines: &[&str], crash_index: usize) -> String {
    for line in lines[..=crash_index].iter().rev() {
        if let Some(captures) = log_regex().captures(line) {
            if let Some(value) = captures.get(1) {
                let current_year = Local::now().format("%Y").to_string();
                if let Ok(parsed) = chrono::NaiveDateTime::parse_from_str(
                    &format!("{current_year}-{}", value.as_str()),
                    "%Y-%m-%d %H:%M:%S%.3f",
                ) {
                    if let Some(local) = Local.from_local_datetime(&parsed).single() {
                        return local.with_timezone(&Utc).to_rfc3339();
                    }
                }
            }
        }
    }
    Utc::now().to_rfc3339()
}

pub fn filter_entries(entries: &[LogEntry], filter: &str) -> Vec<LogEntry> {
    let needle = filter.trim().to_lowercase();
    if needle.is_empty() {
        return entries.to_vec();
    }
    entries
        .iter()
        .filter(|entry| entry.raw.to_lowercase().contains(&needle))
        .cloned()
        .collect()
}

pub async fn fetch_logs(
    adb: &crate::runtime::adb::Adb,
    lines: usize,
    filter: Option<&str>,
) -> Result<(Vec<LogEntry>, Vec<CrashRecord>)> {
    let raw = adb.logcat(lines, filter).await?;
    let entries = parse_logcat(&raw);
    let crashes = detect_crashes(&raw);
    Ok((entries, crashes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "06-12 10:20:30.123  1234  1234 I ActivityManager: Start proc 2345:com.example/u0a123 for activity
06-12 10:20:31.456  2345  2345 E AndroidRuntime: FATAL EXCEPTION: main
06-12 10:20:31.456  2345  2345 E AndroidRuntime: Process: com.example, PID: 2345
06-12 10:20:31.456  2345  2345 E AndroidRuntime: java.lang.IllegalStateException: boom
06-12 10:20:31.456  2345  2345 E AndroidRuntime: 	at com.example.Main.onCreate(Main.kt:10)
06-12 10:20:31.456  2345  2345 E AndroidRuntime: 	at android.app.Activity.performCreate(Activity.java:9000)
";

    #[test]
    fn parses_threadtime_lines() {
        let entries = parse_logcat(SAMPLE);
        assert_eq!(entries.len(), 6);
        assert_eq!(entries[1].level, "error");
        assert_eq!(entries[1].tag, "AndroidRuntime");
        assert_eq!(entries[1].pid, Some(2345));
    }

    #[test]
    fn detects_fatal_exception() {
        let crashes = detect_crashes(SAMPLE);
        assert_eq!(crashes.len(), 1);
        assert_eq!(crashes[0].package.as_deref(), Some("com.example"));
        assert!(crashes[0].exception.contains("IllegalStateException"));
        assert!(!crashes[0].stack.is_empty());
    }

    #[test]
    fn filters_entries() {
        let entries = parse_logcat(SAMPLE);
        let filtered = filter_entries(&entries, "illegalstate");
        assert_eq!(filtered.len(), 1);
    }
}
