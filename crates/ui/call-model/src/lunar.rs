use chrono::{Datelike, NaiveDate};

pub const VIETNAM_TZ_HOURS: f64 = 7.0;

const STEMS: [&str; 10] = [
    "Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ", "Canh", "Tân", "Nhâm", "Quý",
];
const BRANCHES: [&str; 12] = [
    "Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi", "Thân", "Dậu", "Tuất", "Hợi",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VietnamHolidayKind {
    SolarNewYear,
    LunarNewYear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VietnamHoliday {
    pub kind: VietnamHolidayKind,
    pub label: &'static str,
    pub short_label: &'static str,
}

/// Official Vietnam public holiday stretches for 2027 (Tết Dương lịch & Tết Nguyên đán Đinh Mùi).
pub fn vietnam_holiday(date: NaiveDate) -> Option<VietnamHoliday> {
    use VietnamHolidayKind::{LunarNewYear, SolarNewYear};
    let (kind, label, short_label) = match (date.year(), date.month(), date.day()) {
        (2027, 1, 1) => (SolarNewYear, "Tết Dương lịch", "Tết DL"),
        (2027, 1, 2) => (SolarNewYear, "Nghỉ Tết Dương lịch", "Nghỉ lễ"),
        (2027, 1, 3) => (SolarNewYear, "Nghỉ Tết Dương lịch", "Nghỉ lễ"),
        (2027, 2, 4) => (LunarNewYear, "Nghỉ Tết Đinh Mùi", "Nghỉ Tết"),
        (2027, 2, 5) => (LunarNewYear, "Giao thừa Đinh Mùi", "Giao thừa"),
        (2027, 2, 6) => (LunarNewYear, "Mùng 1 Tết Đinh Mùi", "Mùng 1 Tết"),
        (2027, 2, 7) => (LunarNewYear, "Mùng 2 Tết Đinh Mùi", "Mùng 2 Tết"),
        (2027, 2, 8) => (LunarNewYear, "Mùng 3 Tết Đinh Mùi", "Mùng 3 Tết"),
        (2027, 2, 9) => (LunarNewYear, "Mùng 4 Tết Đinh Mùi", "Mùng 4 Tết"),
        (2027, 2, 10) => (LunarNewYear, "Mùng 5 Tết Đinh Mùi", "Mùng 5 Tết"),
        _ => return None,
    };
    Some(VietnamHoliday {
        kind,
        label,
        short_label,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LunarDate {
    pub day: u8,
    pub month: u8,
    pub year: i32,
    pub is_leap: bool,
}

impl LunarDate {
    pub fn vietnam_from_solar(date: NaiveDate) -> Self {
        Self::from_solar(date, VIETNAM_TZ_HOURS)
    }

    /// Astronomical solar-to-lunar conversion following Ho Ngoc Duc's algorithm.
    pub fn from_solar(date: NaiveDate, tz_offset_hours: f64) -> Self {
        let yy = date.year();
        let day_number = jd_from_date(date.day() as i32, date.month() as i32, yy);
        let k = ((day_number as f64 - 2415021.076998695) / 29.530588853).floor() as i64;
        let mut month_start = new_moon_day(k + 1, tz_offset_hours);
        if month_start > day_number {
            month_start = new_moon_day(k, tz_offset_hours);
        }
        let mut a11 = lunar_month_11(yy, tz_offset_hours);
        let mut b11 = a11;
        let mut lunar_year = if a11 >= month_start {
            a11 = lunar_month_11(yy - 1, tz_offset_hours);
            yy
        } else {
            b11 = lunar_month_11(yy + 1, tz_offset_hours);
            yy + 1
        };
        let lunar_day = (day_number - month_start + 1) as u8;
        let diff = ((month_start - a11) as f64 / 29.0).floor() as i64;
        let mut is_leap = false;
        let mut lunar_month = diff + 11;
        if b11 - a11 > 365 {
            let leap_off = leap_month_offset(a11, tz_offset_hours);
            if diff >= leap_off {
                lunar_month = diff + 10;
                if diff == leap_off {
                    is_leap = true;
                }
            }
        }
        if lunar_month > 12 {
            lunar_month -= 12;
        }
        if lunar_month >= 11 && diff < 4 {
            lunar_year -= 1;
        }
        Self {
            day: lunar_day,
            month: lunar_month as u8,
            year: lunar_year,
            is_leap,
        }
    }

    pub fn is_first(self) -> bool {
        self.day == 1
    }

    pub fn is_full_moon(self) -> bool {
        self.day == 15
    }

    pub fn can_chi_year(self) -> String {
        let stem = STEMS[(self.year + 6).rem_euclid(10) as usize];
        let branch = BRANCHES[(self.year + 8).rem_euclid(12) as usize];
        format!("{stem} {branch}")
    }

    fn month_suffix(self) -> &'static str {
        if self.is_leap { "N" } else { "" }
    }

    pub fn month_label(self, solar_date: NaiveDate) -> String {
        let leap = self.month_suffix();
        if self.is_first() {
            format!("1/{}{} ÂL", self.month, leap)
        } else if self.is_full_moon() {
            format!("15/{}{} · Rằm", self.month, leap)
        } else if solar_date.day() == 1 {
            format!("{}/{}{}", self.day, self.month, leap)
        } else {
            self.day.to_string()
        }
    }

    pub fn mini_label(self) -> String {
        if self.is_first() {
            format!("1/{}{}", self.month, self.month_suffix())
        } else {
            self.day.to_string()
        }
    }

    pub fn header_label(self) -> String {
        let leap = self.month_suffix();
        if self.is_full_moon() {
            format!("15/{}{} ÂL · Rằm", self.month, leap)
        } else {
            format!("{}/{}{} ÂL", self.day, self.month, leap)
        }
    }

    pub fn tooltip_label(self, solar_date: NaiveDate) -> String {
        let leap = if self.is_leap { " nhuận" } else { "" };
        let base = format!(
            "{:02}/{:02}/{} — {} tháng {}{} năm {}",
            solar_date.day(),
            solar_date.month(),
            solar_date.year(),
            self.day,
            self.month,
            leap,
            self.can_chi_year()
        );
        match vietnam_holiday(solar_date) {
            Some(holiday) => format!("{base} · {}", holiday.label),
            None => base,
        }
    }
}

fn jd_from_date(dd: i32, mm: i32, yy: i32) -> i64 {
    let a = (14 - mm) / 12;
    let y = yy + 4800 - a;
    let m = mm + 12 * a - 3;
    let mut jd = dd + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045;
    if jd < 2299161 {
        jd = dd + (153 * m + 2) / 5 + 365 * y + y / 4 - 32083;
    }
    jd as i64
}

fn new_moon_jd(k: i64) -> f64 {
    let t = k as f64 / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let dr = std::f64::consts::PI / 180.0;
    let mut jd1 = 2415020.75933 + 29.53058868 * k as f64 + 0.0001178 * t2 - 0.000000155 * t3;
    jd1 += 0.00033 * ((166.56 + 132.87 * t - 0.009173 * t2) * dr).sin();
    let m = 359.2242 + 29.10535608 * k as f64 - 0.0000333 * t2 - 0.00000347 * t3;
    let mpr = 306.0253 + 385.81691806 * k as f64 + 0.0107306 * t2 + 0.00001236 * t3;
    let f = 21.2964 + 390.67050646 * k as f64 - 0.0016528 * t2 - 0.00000239 * t3;
    let mut c1 = (0.1734 - 0.000393 * t) * (m * dr).sin() + 0.0021 * (2.0 * dr * m).sin();
    c1 = c1 - 0.4068 * (mpr * dr).sin() + 0.0161 * (dr * 2.0 * mpr).sin();
    c1 -= 0.0004 * (dr * 3.0 * mpr).sin();
    c1 = c1 + 0.0104 * (dr * 2.0 * f).sin() - 0.0051 * (dr * (m + mpr)).sin();
    c1 = c1 - 0.0074 * (dr * (m - mpr)).sin() + 0.0004 * (dr * (2.0 * f + m)).sin();
    c1 = c1 - 0.0004 * (dr * (2.0 * f - m)).sin() - 0.0006 * (dr * (2.0 * f + mpr)).sin();
    c1 = c1 + 0.0010 * (dr * (2.0 * f - mpr)).sin() + 0.0005 * (dr * (2.0 * mpr + m)).sin();
    let deltat = if t < -11.0 {
        0.001 + 0.000839 * t + 0.0002261 * t2 - 0.00000845 * t3 - 0.000000081 * t * t3
    } else {
        -0.000278 + 0.000265 * t + 0.000262 * t2
    };
    jd1 + c1 - deltat
}

fn new_moon_day(k: i64, tz_offset_hours: f64) -> i64 {
    (new_moon_jd(k) + 0.5 + tz_offset_hours / 24.0).floor() as i64
}

fn sun_longitude_sector(day_number: i64, tz_offset_hours: f64) -> i64 {
    let jdn = day_number as f64 - 0.5 - tz_offset_hours / 24.0;
    let t = (jdn - 2451545.0) / 36525.0;
    let t2 = t * t;
    let dr = std::f64::consts::PI / 180.0;
    let m = 357.52910 + 35999.05030 * t - 0.0001559 * t2 - 0.00000048 * t * t2;
    let l0 = 280.46645 + 36000.76983 * t + 0.0003032 * t2;
    let dl = (1.914600 - 0.004817 * t - 0.000014 * t2) * (dr * m).sin()
        + (0.019993 - 0.000101 * t) * (dr * 2.0 * m).sin()
        + 0.000290 * (dr * 3.0 * m).sin();
    let mut l = (l0 + dl) * dr;
    let two_pi = 2.0 * std::f64::consts::PI;
    l -= two_pi * (l / two_pi).floor();
    (l / std::f64::consts::PI * 6.0).floor() as i64
}

fn lunar_month_11(yy: i32, tz_offset_hours: f64) -> i64 {
    let off = jd_from_date(31, 12, yy) - 2415021;
    let k = (off as f64 / 29.530588853).floor() as i64;
    let mut nm = new_moon_day(k, tz_offset_hours);
    if sun_longitude_sector(nm, tz_offset_hours) >= 9 {
        nm = new_moon_day(k - 1, tz_offset_hours);
    }
    nm
}

fn leap_month_offset(a11: i64, tz_offset_hours: f64) -> i64 {
    let k = ((a11 as f64 - 2415021.076998695) / 29.530588853 + 0.5).floor() as i64;
    let mut i = 1;
    let mut arc = sun_longitude_sector(new_moon_day(k + i, tz_offset_hours), tz_offset_hours);
    loop {
        let last = arc;
        i += 1;
        arc = sun_longitude_sector(new_moon_day(k + i, tz_offset_hours), tz_offset_hours);
        if !(arc != last && i < 14) {
            break;
        }
    }
    i - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn matches_known_vietnamese_lunar_dates_and_tet_boundaries() {
        let cases = [
            ((2023, 3, 22), (1, 2, 2023, true)),
            ((2024, 2, 10), (1, 1, 2024, false)),
            ((2025, 1, 29), (1, 1, 2025, false)),
            ((2025, 7, 25), (1, 6, 2025, true)),
            ((2026, 2, 17), (1, 1, 2026, false)),
            ((2026, 12, 1), (23, 10, 2026, false)),
            ((2026, 12, 9), (1, 11, 2026, false)),
            ((2026, 12, 23), (15, 11, 2026, false)),
            ((2026, 12, 24), (16, 11, 2026, false)),
            ((2027, 1, 8), (1, 12, 2026, false)),
            ((2027, 2, 5), (29, 12, 2026, false)),
            ((2027, 2, 6), (1, 1, 2027, false)),
            ((2027, 2, 20), (15, 1, 2027, false)),
            ((2028, 1, 26), (1, 1, 2028, false)),
            ((2029, 2, 13), (1, 1, 2029, false)),
            // Vietnam (UTC+7) new moon falls late on 2030-02-02, a day earlier than China (UTC+8).
            ((2030, 2, 1), (29, 12, 2029, false)),
            ((2030, 2, 2), (1, 1, 2030, false)),
            ((2030, 2, 3), (2, 1, 2030, false)),
        ];
        for ((sy, sm, sd), (ld, lm, ly, leap)) in cases {
            assert_eq!(
                LunarDate::vietnam_from_solar(d(sy, sm, sd)),
                LunarDate {
                    day: ld,
                    month: lm,
                    year: ly,
                    is_leap: leap,
                },
                "solar {sy}-{sm:02}-{sd:02}"
            );
        }
    }

    #[test]
    fn formats_labels_and_can_chi_year() {
        let dec_1 = d(2026, 12, 1);
        assert_eq!(LunarDate::vietnam_from_solar(dec_1).month_label(dec_1), "23/10");

        let mung_1 = d(2026, 12, 9);
        let l1 = LunarDate::vietnam_from_solar(mung_1);
        assert_eq!(l1.month_label(mung_1), "1/11 ÂL");
        assert_eq!(l1.mini_label(), "1/11");
        assert_eq!(l1.header_label(), "1/11 ÂL");

        let ram = d(2026, 12, 23);
        let l15 = LunarDate::vietnam_from_solar(ram);
        assert_eq!(l15.month_label(ram), "15/11 · Rằm");
        assert_eq!(l15.mini_label(), "15");
        assert_eq!(l15.header_label(), "15/11 ÂL · Rằm");

        let dec_24 = d(2026, 12, 24);
        let l16 = LunarDate::vietnam_from_solar(dec_24);
        assert_eq!(l16.month_label(dec_24), "16");
        assert_eq!(l16.mini_label(), "16");
        assert_eq!(l16.header_label(), "16/11 ÂL");
        assert_eq!(
            l16.tooltip_label(dec_24),
            "24/12/2026 — 16 tháng 11 năm Bính Ngọ"
        );

        let leap_day = d(2025, 7, 25);
        let ll = LunarDate::vietnam_from_solar(leap_day);
        assert_eq!(ll.month_label(leap_day), "1/6N ÂL");
        assert_eq!(ll.mini_label(), "1/6N");
        assert_eq!(
            ll.tooltip_label(leap_day),
            "25/07/2025 — 1 tháng 6 nhuận năm Ất Tỵ"
        );

        assert_eq!(LunarDate::vietnam_from_solar(d(2027, 2, 6)).can_chi_year(), "Đinh Mùi");
    }

    #[test]
    fn highlights_official_2027_solar_and_lunar_new_year_holidays() {
        for day in 1..=3 {
            assert_eq!(
                vietnam_holiday(d(2027, 1, day)).map(|h| h.kind),
                Some(VietnamHolidayKind::SolarNewYear)
            );
        }
        assert_eq!(vietnam_holiday(d(2026, 12, 31)), None);
        assert_eq!(vietnam_holiday(d(2027, 1, 4)), None);

        for day in 4..=10 {
            assert_eq!(
                vietnam_holiday(d(2027, 2, day)).map(|h| h.kind),
                Some(VietnamHolidayKind::LunarNewYear)
            );
        }
        assert_eq!(vietnam_holiday(d(2027, 2, 3)), None);
        assert_eq!(vietnam_holiday(d(2027, 2, 11)), None);

        let tet = d(2027, 2, 6);
        assert_eq!(
            LunarDate::vietnam_from_solar(tet).tooltip_label(tet),
            "06/02/2027 — 1 tháng 1 năm Đinh Mùi · Mùng 1 Tết Đinh Mùi"
        );
    }
}
