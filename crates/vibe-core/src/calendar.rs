//! The month view behind the clock.

use chrono::{Datelike, Duration, NaiveDate};

/// Weeks of a month from Sunday to Saturday; days of the neighbouring months are `None`.
pub fn month_weeks(year: i32, month: u32) -> Vec<[Option<u32>; 7]> {
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return Vec::new();
    };
    let mut weeks = vec![[None; 7]];
    let mut day = first;
    while day.month() == month {
        let col = day.weekday().num_days_from_sunday() as usize;
        if col == 0 && day != first {
            weeks.push([None; 7]);
        }
        if let Some(week) = weeks.last_mut() {
            week[col] = Some(day.day());
        }
        day += Duration::days(1);
    }
    weeks
}

/// The month `by` months away, as year and month.
pub fn shift_month(year: i32, month: u32, by: i32) -> (i32, u32) {
    let n = year * 12 + month as i32 - 1 + by;
    (n.div_euclid(12), n.rem_euclid(12) as u32 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_start_on_the_right_day() {
        // 1 February 2024 was a Thursday, in a leap year
        let feb = month_weeks(2024, 2);
        assert_eq!(feb[0], [None, None, None, None, Some(1), Some(2), Some(3)]);
        assert_eq!(feb.last().unwrap()[4], Some(29));
        // 1 February 2026 is a Sunday: four full weeks
        assert_eq!(month_weeks(2026, 2).len(), 4);
        assert!(month_weeks(2026, 13).is_empty());
    }

    #[test]
    fn stepping_crosses_the_year() {
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
        assert_eq!(shift_month(2026, 6, 0), (2026, 6));
    }
}
