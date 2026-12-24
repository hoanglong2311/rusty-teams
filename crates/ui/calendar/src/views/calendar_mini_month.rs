//! Mini month grid shared by the date picker popover and the calendar list pane.

use std::rc::Rc;

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::calendar_month::holiday_colors;
use crate::call::calendar_list::mini_month_cell;
use crate::call::lunar::{LunarDate, vietnam_holiday};
use crate::call::week_grid::{MONTH_GRID_DAYS, month_grid_start};
use crate::theme;

const LUNAR_EXTRA_HEIGHT: f32 = 10.;
const MINI_SOLAR_BADGE: f32 = 22.;

pub type PickDate = Rc<dyn Fn(NaiveDate, &mut Window, &mut App)>;

/// Weekday initials in column order from the first day, in the app language.
pub fn weekday_letters(first_day: Weekday) -> [String; 7] {
    let mut day = first_day;
    std::array::from_fn(|_| {
        let letter = app_base::format::weekday_name(day, app_base::format::WeekdayWidth::Letter);
        day = day.succ();
        letter
    })
}

/// Weekday initials and six weeks of day cells; the shown range is a band, today a circle.
#[allow(clippy::too_many_arguments)]
pub fn mini_month_grid(
    id: &'static str,
    month: NaiveDate,
    shown: &[NaiveDate],
    first_day: Weekday,
    today: NaiveDate,
    cell_size: f32,
    show_lunar: bool,
    on_pick: PickDate,
) -> Div {
    let start = month_grid_start(month, first_day);
    let cell_height = if show_lunar {
        cell_size + LUNAR_EXTRA_HEIGHT
    } else {
        cell_size
    };
    let weeks = (0..MONTH_GRID_DAYS)
        .map(|offset| start + Duration::days(offset))
        .collect::<Vec<_>>()
        .chunks(7)
        .map(|week| {
            h_flex().children(week.iter().map(|date| {
                let cell = mini_month_cell(*date, month, shown, today);
                let pick = on_pick.clone();
                let date = *date;
                let lunar = show_lunar.then(|| LunarDate::vietnam_from_solar(date));
                let holiday_palette = show_lunar
                    .then(|| vietnam_holiday(date))
                    .flatten()
                    .map(|h| holiday_colors(h.kind));
                div()
                    .id(SharedString::from(format!("{id}-{date}")))
                    .w(px(cell_size))
                    .h(px(cell_height))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|band| {
                        if let Some((bar, _, dark)) = holiday_palette {
                            band.bg(bar.opacity(if dark { 0.18 } else { 0.11 }))
                        } else if cell.shown {
                            band.bg(theme::popup_hover())
                        } else {
                            band
                        }
                    })
                    .when_some(lunar, |el, lunar| {
                        let tooltip_text = lunar.tooltip_label(date);
                        el.tooltip(move |window, cx| {
                            Tooltip::new(tooltip_text.clone()).build(window, cx)
                        })
                    })
                    .map(|wrapper| {
                        if let Some(lunar) = lunar {
                            wrapper.child(
                                v_flex()
                                    .w(px(cell_size - 2.))
                                    .h(px(cell_height - 2.))
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.))
                                    .cursor_pointer()
                                    .when(!cell.today, |el| {
                                        el.hover(|el| el.bg(theme::border_strong()))
                                    })
                                    .child(
                                        div()
                                            .size(px(MINI_SOLAR_BADGE))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_full()
                                            .text_size(px(11.5))
                                            .map(|el| {
                                                if cell.today {
                                                    el.bg(theme::accent())
                                                        .text_color(theme::on_accent())
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                } else if let Some((_, fg, _)) = holiday_palette {
                                                    el.text_color(fg.opacity(if cell.in_month {
                                                        1.0
                                                    } else {
                                                        0.78
                                                    }))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                } else {
                                                    el.text_color(if cell.in_month {
                                                        theme::text()
                                                    } else {
                                                        theme::text_faint()
                                                    })
                                                }
                                            })
                                            .child(date.day().to_string()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(8.5))
                                            .line_height(px(10.))
                                            .map(|el| {
                                                if let Some((_, fg, _)) = holiday_palette {
                                                    el.text_color(fg.opacity(if cell.in_month {
                                                        0.9
                                                    } else {
                                                        0.7
                                                    }))
                                                    .font_weight(if lunar.is_first() {
                                                        FontWeight::BOLD
                                                    } else {
                                                        FontWeight::MEDIUM
                                                    })
                                                } else if lunar.is_first() {
                                                    el.text_color(theme::accent_text().opacity(
                                                        if cell.in_month { 1.0 } else { 0.65 },
                                                    ))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                } else if lunar.is_full_moon() {
                                                    el.text_color(theme::accent_text().opacity(
                                                        if cell.in_month { 0.78 } else { 0.5 },
                                                    ))
                                                    .font_weight(FontWeight::MEDIUM)
                                                } else {
                                                    el.text_color(if cell.in_month {
                                                        theme::text_muted()
                                                    } else {
                                                        theme::text_faint()
                                                    })
                                                }
                                            })
                                            .child(lunar.mini_label()),
                                    ),
                            )
                        } else {
                            wrapper.child(
                                div()
                                    .size(px(cell_size - 4.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .cursor_pointer()
                                    .text_size(px(12.))
                                    .text_color(if cell.in_month {
                                        theme::text()
                                    } else {
                                        theme::text_faint()
                                    })
                                    .when(cell.today, |circle| {
                                        circle
                                            .bg(theme::accent())
                                            .text_color(theme::on_accent())
                                            .font_weight(FontWeight::SEMIBOLD)
                                    })
                                    .when(!cell.today, |circle| {
                                        circle.hover(|circle| circle.bg(theme::border_strong()))
                                    })
                                    .child(date.day().to_string()),
                            )
                        }
                    })
                    .on_click(move |_, window, cx| pick(date, window, cx))
            }))
        })
        .collect::<Vec<_>>();
    v_flex()
        .child(h_flex().children(weekday_letters(first_day).map(|letter| {
            div()
                .size(px(cell_size))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(11.))
                .text_color(theme::text_muted())
                .child(letter)
        })))
        .children(weeks)
}
