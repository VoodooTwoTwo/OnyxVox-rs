use std::fmt;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct Local;

pub struct DateTime {
    formatted: String,
}

pub struct Formatted<'a> {
    formatted: &'a str,
}

impl Local {
    pub fn now() -> DateTime {
        DateTime {
            formatted: current_timestamp_string(),
        }
    }
}

impl DateTime {
    pub fn format(&self, pattern: &str) -> Formatted<'_> {
        if pattern == "%Y%m%d_%H%M%S" {
            Formatted {
                formatted: &self.formatted,
            }
        } else {
            Formatted {
                formatted: &self.formatted,
            }
        }
    }
}

impl<'a> fmt::Display for Formatted<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.formatted)
    }
}

fn current_timestamp_string() -> String {
    if let Ok(output) = Command::new("date").arg("+%Y%m%d_%H%M%S").output() {
        if output.status.success() {
            if let Ok(text) = String::from_utf8(output.stdout) {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    return trimmed.to_string();
                }
            }
        }
    }

    fallback_timestamp()
}

fn fallback_timestamp() -> String {
    let now = SystemTime::now();
    let duration = now
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::from_secs(0));
    let total_seconds = duration.as_secs();
    let (year, month, day, hour, minute, second) = seconds_to_components(total_seconds);
    format!("{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}")
}

fn seconds_to_components(total_seconds: u64) -> (i32, u32, u32, u32, u32, u32) {
    let mut seconds = total_seconds as i64;
    let second = (seconds % 60) as u32;
    seconds /= 60;
    let minute = (seconds % 60) as u32;
    seconds /= 60;
    let hour = (seconds % 24) as u32;
    seconds /= 24;
    let (year, month, day) = civil_from_days(seconds);
    (year, month, day, hour, minute, second)
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year_adjusted = year + if month <= 2 { 1 } else { 0 };
    (year_adjusted as i32, month as u32, day as u32)
}
