use app_base::format::clock_label;
use app_base::format::{WeekdayWidth, weekday_name};
use chatsvc::CalendarEvent;
use chrono::{Datelike, FixedOffset, NaiveDate, Weekday};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::calendar_event_dialog::open_calendar_event;
use super::calendar_view::event_menu;
use crate::CalendarState;
use crate::call::lunar::{LunarDate, VietnamHolidayKind, vietnam_holiday};
use crate::call::week_grid::{
    AllDayBar, WeekDay, all_day_bars, all_day_lanes, is_effective_all_day, month_shown,
};
use crate::theme;

/// Returns `(bar_and_tint, text)` colors tuned for both light and dark themes.
pub(super) fn holiday_colors(kind: VietnamHolidayKind) -> (Hsla, Hsla, bool) {
    let dark = theme::background().l < 0.5;
    let (bar, fg) = match kind {
        VietnamHolidayKind::LunarNewYear => {
            if dark {
                (rgb(0xef4444), rgb(0xf87171))
            } else {
                (rgb(0xdc2626), rgb(0xb91c1c))
            }
        }
        VietnamHolidayKind::SolarNewYear => {
            if dark {
                (rgb(0x3b82f6), rgb(0x60a5fa))
            } else {
                (rgb(0x2563eb), rgb(0x1d4ed8))
            }
        }
    };
    (bar.into(), fg.into(), dark)
}

pub const MONTH_GRID_TAG: &str = "shell/islands/calendar/month";
const WEEKDAY_HEADER_HEIGHT: f32 = 32.;
const VISIBLE_EVENTS: usize = 3;
const DAY_NUMBER_SIZE: f32 = 24.;
const LUNAR_ROW_HEIGHT: f32 = 14.;
const CHIP_HEIGHT: f32 = 20.;
const CELL_PADDING: f32 = 4.;
const CHIP_GAP: f32 = 2.;

fn lunar_offset(show_lunar: bool) -> f32 {
    if show_lunar {
        LUNAR_ROW_HEIGHT + CHIP_GAP
    } else {
        0.
    }
}

fn bar_top(lane: usize, show_lunar: bool) -> f32 {
    CELL_PADDING
        + DAY_NUMBER_SIZE
        + CHIP_GAP
        + lunar_offset(show_lunar)
        + lane as f32 * (CHIP_HEIGHT + CHIP_GAP)
}

/// A day's timed events by start. All-day events are drawn as bars across the week.
fn timed_events(day: &WeekDay) -> Vec<usize> {
    let mut timed: Vec<(i64, usize)> = day
        .blocks
        .iter()
        .map(|block| (block.start_minute, block.event_index))
        .collect();
    timed.sort();
    timed.into_iter().map(|(_, index)| index).collect()
}

/// The height of `lanes` lines of chips, gaps between them included.
fn lanes_height(lanes: usize) -> f32 {
    lanes as f32 * (CHIP_HEIGHT + CHIP_GAP) - if lanes > 0 { CHIP_GAP } else { 0. }
}

fn more_label(hidden: usize) -> String {
    let mut args = std::collections::HashMap::new();
    args.insert("count".to_owned(), hidden.to_string());
    app_base::ui_locale::tr_args("calendar.view.more", &args)
}

fn event_chip(
    state: &Entity<CalendarState>,
    id: SharedString,
    event: &CalendarEvent,
    color: Hsla,
    offset: FixedOffset,
    send_response: bool,
) -> AnyElement {
    let open_state = state.clone();
    let open_event = event.clone();
    let menu_state = state.clone();
    let menu_event = event.clone();
    let all_day = is_effective_all_day(event, offset);
    let time = (!all_day).then(|| clock_label(&event.start.with_timezone(&offset)));
    h_flex()
        .id(id)
        .h(px(CHIP_HEIGHT))
        .flex_none()
        .w_full()
        .px(px(6.))
        .gap(px(6.))
        .items_center()
        .rounded(px(6.))
        .bg(color.opacity(if all_day { 0.28 } else { 0.14 }))
        .hover(move |chip| chip.bg(color.opacity(if all_day { 0.4 } else { 0.24 })))
        .text_size(px(11.5))
        .text_color(theme::text())
        .children(time.map(|time| div().flex_none().text_color(theme::text_soft()).child(time)))
        .child(div().flex_1().min_w_0().truncate().child({
            let label = super::calendar_view::source_label(event);
            if label.is_empty() {
                event.subject.clone()
            } else {
                format!("{} · {label}", event.subject)
            }
        }))
        // The chip opens its meeting; the rest of the cell opens the day.
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            open_calendar_event(open_state.clone(), open_event.clone(), window, cx);
        })
        .context_menu(move |menu, _, _| event_menu(menu, &menu_state, &menu_event, send_response))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn day_cell(
    state: &Entity<CalendarState>,
    day: &WeekDay,
    events: &[CalendarEvent],
    colors: &[Hsla],
    shown_month: NaiveDate,
    today: NaiveDate,
    offset: FixedOffset,
    send_response: bool,
    show_lunar: bool,
    (bar_lanes, hidden_bars): (usize, usize),
) -> Stateful<Div> {
    let date = day.date;
    let in_month = date.month() == shown_month.month();
    let is_today = date == today;
    let lunar = show_lunar.then(|| LunarDate::vietnam_from_solar(date));
    let holiday = show_lunar.then(|| vietnam_holiday(date)).flatten();
    let holiday_palette = holiday.map(|h| (h, holiday_colors(h.kind)));
    let indexes = timed_events(day);
    let shown_timed = VISIBLE_EVENTS - bar_lanes;
    let hidden = hidden_bars + indexes.len().saturating_sub(shown_timed);
    let number = if date.day() == 1 {
        format!(
            "{} {}",
            app_base::format::month_name(date)
                .chars()
                .take(3)
                .collect::<String>(),
            date.day()
        )
    } else {
        date.day().to_string()
    };
    let open_state = state.clone();
    v_flex()
        .id(SharedString::from(format!("calendar-month-{date}")))
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .p(px(CELL_PADDING))
        .gap(px(CHIP_GAP))
        .overflow_hidden()
        .cursor_pointer()
        .map(|cell| {
            if let Some((_, (bar, _, dark))) = holiday_palette {
                cell.bg(bar.opacity(if dark { 0.14 } else { 0.08 }))
                    .hover(move |c| c.bg(bar.opacity(if dark { 0.22 } else { 0.14 })))
            } else {
                cell.when(!in_month, |c| c.bg(theme::background().opacity(0.35)))
                    .hover(|c| c.bg(theme::row_hover()))
            }
        })
        .when_some(holiday_palette, |cell, (_, (bar, _, _))| {
            cell.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(2.))
                    .bg(bar),
            )
        })
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .gap(px(4.))
                .child(
                    div()
                        .h(px(DAY_NUMBER_SIZE))
                        .min_w(px(DAY_NUMBER_SIZE))
                        .px(px(6.))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .text_size(px(12.))
                        .when(is_today, |number| {
                            number
                                .bg(theme::accent())
                                .text_color(theme::on_accent())
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(!is_today, |number| {
                            if let Some((_, (_, fg, _))) = holiday_palette {
                                number
                                    .text_color(fg.opacity(if in_month { 1.0 } else { 0.78 }))
                                    .font_weight(FontWeight::SEMIBOLD)
                            } else {
                                number.text_color(if in_month {
                                    theme::text()
                                } else {
                                    theme::text_faint()
                                })
                            }
                        })
                        .child(number),
                )
                .when_some(holiday_palette, |row, (holiday, (bar, fg, dark))| {
                    row.child(
                        div()
                            .min_w_0()
                            .h(px(16.))
                            .px(px(5.))
                            .flex()
                            .items_center()
                            .rounded(px(4.))
                            .bg(bar.opacity(if dark { 0.24 } else { 0.14 }))
                            .text_size(px(9.5))
                            .line_height(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(fg.opacity(if in_month { 1.0 } else { 0.82 }))
                            .truncate()
                            .child(holiday.short_label),
                    )
                }),
        )
        .when_some(lunar, |cell, lunar| {
            let label = lunar.month_label(date);
            let tooltip_text = lunar.tooltip_label(date);
            cell.child(
                h_flex()
                    .id(SharedString::from(format!("calendar-month-lunar-{date}")))
                    .h(px(LUNAR_ROW_HEIGHT))
                    .flex_none()
                    .px(px(2.))
                    .items_center()
                    .tooltip(move |window, cx| Tooltip::new(tooltip_text.clone()).build(window, cx))
                    .child(
                        div()
                            .px(px(4.))
                            .h(px(LUNAR_ROW_HEIGHT))
                            .flex()
                            .items_center()
                            .rounded(px(4.))
                            .text_size(px(10.))
                            .line_height(px(12.))
                            .truncate()
                            .map(|el| {
                                if lunar.is_first() {
                                    let (bar, fg, dark) = holiday_palette
                                        .map(|(_, p)| p)
                                        .unwrap_or_else(|| {
                                            (
                                                theme::accent(),
                                                theme::accent_text(),
                                                theme::background().l < 0.5,
                                            )
                                        });
                                    el.bg(bar.opacity(if in_month {
                                        if dark { 0.22 } else { 0.14 }
                                    } else {
                                        0.08
                                    }))
                                    .text_color(fg.opacity(if in_month { 1.0 } else { 0.72 }))
                                    .font_weight(FontWeight::SEMIBOLD)
                                } else if let Some((_, (_, fg, _))) = holiday_palette {
                                    el.text_color(fg.opacity(if in_month { 0.9 } else { 0.7 }))
                                        .font_weight(FontWeight::MEDIUM)
                                } else if lunar.is_full_moon() {
                                    el.text_color(theme::accent_text().opacity(if in_month {
                                        0.82
                                    } else {
                                        0.55
                                    }))
                                    .font_weight(FontWeight::MEDIUM)
                                } else {
                                    el.text_color(if in_month {
                                        theme::text_muted()
                                    } else {
                                        theme::text_faint()
                                    })
                                }
                            })
                            .child(label),
                    ),
            )
        })
        // Room for the all-day bars, which the week row draws on top.
        .when(bar_lanes > 0, |cell| {
            cell.child(div().flex_none().h(px(lanes_height(bar_lanes))))
        })
        .children(
            indexes
                .iter()
                .take(shown_timed)
                .filter_map(|index| Some((*index, events.get(*index)?, *colors.get(*index)?)))
                .map(|(index, event, color)| {
                    let id = SharedString::from(format!("calendar-month-{date}-event-{index}"));
                    event_chip(state, id, event, color, offset, send_response)
                }),
        )
        .when(hidden > 0, |cell| {
            cell.child(
                div()
                    .px(px(6.))
                    .text_size(px(11.5))
                    .text_color(theme::text_muted())
                    .child(more_label(hidden)),
            )
        })
        .on_click(move |_, _, cx| {
            open_state.update(cx, |state, cx| state.show_calendar_day(date, cx));
        })
}

/// An all-day event as one bar over the days it covers in this week, as Outlook draws it.
fn week_bar(
    state: &Entity<CalendarState>,
    week: &[WeekDay],
    bar: &AllDayBar,
    events: &[CalendarEvent],
    colors: &[Hsla],
    offset: FixedOffset,
    send_response: bool,
    show_lunar: bool,
) -> Option<AnyElement> {
    let event = events.get(bar.event_index)?;
    let color = *colors.get(bar.event_index)?;
    let columns = week.len() as f32;
    let id = SharedString::from(format!(
        "calendar-month-{}-bar-{}",
        week.get(bar.first)?.date,
        bar.event_index
    ));
    Some(
        div()
            .absolute()
            .top(px(bar_top(bar.lane, show_lunar)))
            .left(relative(bar.first as f32 / columns))
            .w(relative((bar.last - bar.first + 1) as f32 / columns))
            .px(px(CELL_PADDING))
            .child(event_chip(state, id, event, color, offset, send_response))
            .into_any_element(),
    )
}

fn horizontal_line() -> Div {
    div().w_full().h(px(1.)).flex_none().bg(theme::border())
}

fn vertical_line() -> Div {
    div().w(px(1.)).h_full().flex_none().bg(theme::border())
}

#[allow(clippy::too_many_arguments)]
pub fn month_grid(
    state: &Entity<CalendarState>,
    start: NaiveDate,
    days: &[WeekDay],
    events: &[CalendarEvent],
    colors: &[Hsla],
    today: NaiveDate,
    offset: FixedOffset,
    weekdays: [Weekday; 7],
    send_response: bool,
    show_lunar: bool,
) -> Div {
    let shown_month = month_shown(start);
    let mut rows = v_flex().flex_1().min_h_0().w_full();
    for week in days.chunks(7) {
        let bars = all_day_bars(week);
        let bar_lanes = all_day_lanes(&bars).min(VISIBLE_EVENTS);
        let mut row = h_flex().size_full();
        for (position, day) in week.iter().enumerate() {
            if position > 0 {
                row = row.child(vertical_line());
            }
            let hidden_bars = bars
                .iter()
                .filter(|bar| bar.lane >= bar_lanes && (bar.first..=bar.last).contains(&position))
                .count();
            row = row.child(day_cell(
                state,
                day,
                events,
                colors,
                shown_month,
                today,
                offset,
                send_response,
                show_lunar,
                (bar_lanes, hidden_bars),
            ));
        }
        let shown_bars = bars
            .iter()
            .filter(|bar| bar.lane < bar_lanes)
            .filter_map(|bar| {
                week_bar(
                    state,
                    week,
                    bar,
                    events,
                    colors,
                    offset,
                    send_response,
                    show_lunar,
                )
            });
        rows = rows.child(horizontal_line()).child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                // A short window must not let bars paint over the next week.
                .overflow_hidden()
                .child(row)
                .children(shown_bars),
        );
    }
    v_flex()
        .debug_selector(|| MONTH_GRID_TAG.into())
        .flex_1()
        .min_h_0()
        .w_full()
        .child(
            h_flex()
                .h(px(WEEKDAY_HEADER_HEIGHT))
                .flex_none()
                .w_full()
                .children(weekdays.iter().map(|day| {
                    div()
                        .flex_1()
                        .px(px(10.))
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child(weekday_name(*day, WeekdayWidth::Short))
                })),
        )
        .child(rows)
}

#[cfg(test)]
mod tests {
    use super::{WeekDay, bar_top, lanes_height, lunar_offset, more_label, timed_events};
    use crate::call::week_grid::WeekBlock;
    use chrono::NaiveDate;

    #[test]
    fn a_day_lists_its_timed_events_by_start_and_leaves_all_day_ones_to_the_bars() {
        let block = |event_index, start_minute| WeekBlock {
            event_index,
            start_minute,
            end_minute: start_minute + 30,
            lane: 0,
            lanes: 1,
        };
        let day = WeekDay {
            date: NaiveDate::from_ymd_opt(2026, 11, 9).unwrap(),
            all_day: vec![4],
            blocks: vec![block(2, 600), block(1, 540)],
        };
        assert_eq!(timed_events(&day), [1, 2]);
        assert_eq!(lanes_height(0), 0.);
        assert_eq!(lanes_height(2), 42.);
        let _guard = crate::i18n::locale_test_lock();
        app_base::ui_locale::apply_locale("en");
        assert_eq!(more_label(2), "+2 more");
        app_base::ui_locale::apply_locale("de");
        assert_eq!(more_label(2), "+2 weitere");
        app_base::ui_locale::apply_locale("en");
    }

    #[test]
    fn all_day_bars_shift_below_the_lunar_row_when_enabled() {
        assert_eq!(lunar_offset(false), 0.);
        assert_eq!(bar_top(0, false), 30.);
        assert_eq!(lunar_offset(true), 16.);
        assert_eq!(bar_top(0, true), 46.);
        assert_eq!(bar_top(1, true), 68.);
    }
}
