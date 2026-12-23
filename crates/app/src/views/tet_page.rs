use std::f32::consts::TAU;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme;

/// Lunar New Year of Đinh Mùi, midnight in Vietnam.
const TET_RFC3339: &str = "2027-02-06T00:00:00+07:00";
/// The one before it, where the progress bar starts.
const PREVIOUS_TET_RFC3339: &str = "2026-02-17T00:00:00+07:00";
const TICK_FX: Duration = Duration::from_millis(33);
const COPIED_RESET: Duration = Duration::from_millis(1_400);

/// Fits the two buttons of the poem card side by side.
const CARD_MIN_WIDTH: f32 = 250.;

const CRIMSON_START: u32 = 0x5d1119;
const CRIMSON_END: u32 = 0x8f1a24;
const GOLD: u32 = 0xf5c542;
const GOLD_SOFT: u32 = 0xf5d061;
const GOLD_LIGHT: u32 = 0xffe58f;
const GOLD_DARK: u32 = 0xe09f1f;
const GOLD_INK: u32 = 0x4d060b;
const CREAM: u32 = 0xfff8e7;
const TILE_BG: u32 = 0x280408;

const WISHES: [&str; 10] = [
    "Năm Dê gõ cửa rồi nha,\nTiền vô như nước, chẳng ra đồng nào.\nSếp hiền, lương thưởng tăng cao,\nBao giờ hỏi cưới? Đánh bài chuồn ngay! 😂",
    "Chúc bạn sáng ngủ tới trưa,\nTrưa ăn bánh chưng, tối chưa ngán liền.\nMở app chỉ thấy đầy tiền,\nCả năm vui vẻ, chẳng phiền deadline! 🤑",
    "Đinh Mùi sếp gọi đi đâu?\n“Em xin nghỉ Tết” gật đầu cái xong!\nChúc cho công việc hanh thông,\nHọp hành 5 phút rồi không họp nữa! 🤣",
    "Ăn Tết mà chẳng tăng cân,\nUống trà sữa mãi vẫn dần đẹp hơn.\nChúc cho ví dày chẳng sờn,\nCả năm rủng rỉnh khỏi hờn chuyện chi! 🧋",
    "Tết này chúc hội còn đang,\nCô đơn lẻ bóng mơ màng tình duyên.\nRa giêng gặp được người hiền,\nMùng 1 năm tới hết liền FA! 💖",
    "Năm mới chúc cả nhà mình,\nCười vang như pháo, lung linh như đèn.\nAi còn nợ cũ chưa quên,\nTự giác ting ting trước thêm Giao Thừa! 💸",
    "Chúc bạn bug tự biến tan,\nChiều thứ 6 bấm chẳng màng lo âu.\nĐường về hết sạch kẹt đâu,\nTrúng ngay kèo lẩu gật đầu đi ngay! 🍜",
    "Xuân sang gió thổi hiu hiu,\nChúc bạn trúng số, người yêu xếp hàng.\nViệc làm nhẹ tựa mây ngang,\nLương về ngập ví, dịu dàng cả năm! ✨",
    "Thịt kho hột vịt thơm lừng,\nChúc bạn năm mới tưng bừng ăn chơi.\nĐẹp trai xinh gái sáng ngời,\nChuyện xui bay biến, nụ cười trên môi! 🥳",
    "Chúc bạn sức khỏe dồi dào,\nNgủ ngon như mèo, leo cao như dê.\nTiền về đếm mỏi tay ghê,\nNăm 2027 chẳng chê chỗ nào! 🐐",
];

const FORTUNES: [(&str, &str); 10] = [
    (
        "Quẻ Xịn · Ngồi Chơi Có Tiền 🤑",
        "Áo khoác cũ mốc treo tường,\nThò tay vào túi bỗng vương tờ tiền.\nNăm nay vía lộc thật hiền,\nNgồi im cũng gặp duyên tiền tìm sang!",
    ),
    (
        "Quẻ Đỉnh · Thoát Deadline 🐐",
        "Dê con nhảy tót qua đồi,\nDeadline đuổi sát bạn cười chạy xa.\nNăm giờ đúng đã về nhà,\nSếp chưa kịp nhắn, ta đà tới nơi!",
    ),
    (
        "Quẻ Thơm · Bao Ăn Cả Năm 🍜",
        "Số hưởng tới rồi bạn ơi,\nĐi ăn gặp bạn hay mời trả luôn.\nTrà sữa giảm giá ngập tràn,\nTủ lạnh mở cửa đồ ngon sẵn sàng!",
    ),
    (
        "Quẻ Hường · Đào Hoa Tới 💖",
        "Qua rằm tháng Giêng đẹp trời,\nTự dưng có đứa nhắn lời chúc ngon.\nTối về tim đập lon ton,\nNgó quanh văn phòng coi còn ai chưa? 👀",
    ),
    (
        "Quẻ Chill · Sếp Cưng Hết Nấc ⭐",
        "Nói gì sếp cũng gật đầu,\nXin nghỉ hai buổi chẳng sầu chẳng la.\nLương tăng thưởng cũng nở hoa,\nCả team ngưỡng mộ, riêng ta cứ cười!",
    ),
    (
        "Quẻ Ngon · Cấm Leo Lên Cân 🍰",
        "Bánh chưng rán giòn thơm ngon,\nThịt kho mềm rục làm tròn vị xuân.\nĐừng dại bước tới cái cân,\nCứ ăn tới Mùng Mười dần tính sau! 😆",
    ),
    (
        "Quẻ Bá Đạo · Sạch Bóng Bug 🐛",
        "Bàn phím gõ nhẹ một hồi,\nCode chạy mượt rụi, chẳng rơi lỗi nào.\nThứ sáu đóng máy đi dạo,\nTối nay quẩy tới sáng nào cũng êm!",
    ),
    (
        "Quẻ Đỏ · Bốc Trúng Quà To 🎁",
        "Tất niên rút phiếu đầu hàng,\nHào quang lấp lánh trúng ngay giải to.\nMấy ní đứng cạnh trầm trồ,\nNhớ khao ly nước cho bồ xin vía!",
    ),
    (
        "Quẻ Chậm Mà Chắc · Rồi Giàu 😎",
        "Đầu năm hơi bận một tí,\nQua mùa tháng Ba đời thì nở hoa.\nNhớ uống đủ nước mỗi ngày,\nNgủ sớm một chút là ta giàu liền!",
    ),
    (
        "Quẻ Cực Phẩm · Cười Cả Năm ✨",
        "Chẳng cần đoán trước điều chi,\nNăm nay bốn chữ: VUI – KHỎE – GIÀU – SƯỚNG!\nMở lòng đón lấy yêu thương,\nĐinh Mùi rực rỡ, đường trường thênh thang! 🎉",
    ),
];

const MILESTONES: [(&str, &str, bool); 4] = [
    ("23 Chạp · Tiễn ông Táo", "30/01", false),
    ("Đêm Giao Thừa · Canh pháo hoa", "05/02", false),
    ("Mùng 1 · Đi gom lì xì", "06/02", true),
    ("Mùng 3 · Xử nốt nồi thịt kho", "08/02", false),
];

const FIREWORK_COLORS: [u32; 5] = [0xf5c542, 0xff6b6b, 0xffe58f, 0xfff8e7, 0xff9f1c];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountdownParts {
    pub days: u64,
    pub hours: u64,
    pub minutes: u64,
    pub seconds: u64,
}

pub fn remaining_parts(now_ms: i64, target_ms: i64) -> Option<CountdownParts> {
    let diff_ms = target_ms - now_ms;
    if diff_ms <= 0 {
        return None;
    }
    let total_secs = (diff_ms / 1_000) as u64;
    Some(CountdownParts {
        days: total_secs / 86_400,
        hours: (total_secs % 86_400) / 3_600,
        minutes: (total_secs % 3_600) / 60,
        seconds: total_secs % 60,
    })
}

pub fn progress_fraction(now_ms: i64, start_ms: i64, target_ms: i64) -> f32 {
    if target_ms <= start_ms {
        return 1.0;
    }
    let ratio = (now_ms - start_ms) as f64 / (target_ms - start_ms) as f64;
    ratio.clamp(0.0, 1.0) as f32
}

fn parse_ms(rfc3339: &str) -> i64 {
    DateTime::parse_from_rfc3339(rfc3339)
        .map(|dt| dt.timestamp_millis())
        .unwrap_or(0)
}

fn seed_u64(counter: u64) -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    nanos
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(counter.wrapping_mul(1_442_695_040_888_963_407))
}

fn pseudo_unit(state: &mut u64) -> f32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    ((*state >> 32) as u32) as f32 / u32::MAX as f32
}

#[derive(Clone)]
struct Particle {
    /// Position normalized to 0..1 inside the page island.
    nx: f32,
    ny: f32,
    vx: f32,
    vy: f32,
    life: f32,
    decay: f32,
    color: u32,
}

pub struct TetPage {
    start_ms: i64,
    target_ms: i64,
    wish_index: usize,
    fortune_index: Option<usize>,
    copied_until: Option<Instant>,
    celebrated: bool,
    rng_counter: u64,
    particles: Vec<Particle>,
    last_fx_tick: Instant,
    /// Runs only while the page is on screen.
    ticker: Option<Task<()>>,
}

impl TetPage {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self {
            start_ms: parse_ms(PREVIOUS_TET_RFC3339),
            target_ms: parse_ms(TET_RFC3339),
            wish_index: 0,
            fortune_index: None,
            copied_until: None,
            celebrated: false,
            rng_counter: 1,
            particles: Vec::new(),
            last_fx_tick: Instant::now(),
            ticker: None,
        }
    }

    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown {
            self.start_ticker(cx);
        } else {
            self.ticker = None;
            self.particles.clear();
        }
    }

    fn start_ticker(&mut self, cx: &mut Context<Self>) {
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |page, cx| {
                    page.step_fx();
                    cx.notify();
                    page.next_tick(Utc::now().timestamp_millis())
                });
                let Ok(Some(wait)) = next else { break };
                cx.background_executor().timer(wait).await;
            }
        }));
    }

    /// Lands on the next whole second of the countdown. Nothing moves once Tết is here.
    fn next_tick(&self, now_ms: i64) -> Option<Duration> {
        if !self.particles.is_empty() {
            return Some(TICK_FX);
        }
        let left_ms = self.target_ms - now_ms;
        if left_ms > 0 {
            return Some(Duration::from_millis((left_ms % 1_000) as u64 + 1));
        }
        self.copied_until.map(|_| COPIED_RESET)
    }

    fn launch_fireworks(&mut self, bursts: usize, cx: &mut Context<Self>) {
        if cx.reduce_motion() {
            return;
        }
        self.rng_counter = self.rng_counter.wrapping_add(1);
        let mut rng = seed_u64(self.rng_counter);
        for _ in 0..bursts {
            let cx_pos = 0.2 + pseudo_unit(&mut rng) * 0.6;
            let cy_pos = 0.16 + pseudo_unit(&mut rng) * 0.34;
            let count = 30;
            for i in 0..count {
                let angle = TAU * (i as f32 / count as f32) + pseudo_unit(&mut rng) * 0.16;
                let speed = 0.16 + pseudo_unit(&mut rng) * 0.34;
                let color_idx = (pseudo_unit(&mut rng) * FIREWORK_COLORS.len() as f32) as usize;
                let color = FIREWORK_COLORS[color_idx.min(FIREWORK_COLORS.len() - 1)];
                self.particles.push(Particle {
                    nx: cx_pos,
                    ny: cy_pos,
                    vx: angle.cos() * speed,
                    vy: angle.sin() * speed,
                    life: 1.0,
                    decay: 0.75 + pseudo_unit(&mut rng) * 0.45,
                    color,
                });
            }
        }
        self.last_fx_tick = Instant::now();
        // The idle tick is a second apart, too slow for the first frames.
        self.start_ticker(cx);
    }

    fn step_fx(&mut self) {
        if self
            .copied_until
            .is_some_and(|until| Instant::now() >= until)
        {
            self.copied_until = None;
        }
        if self.particles.is_empty() {
            return;
        }
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_fx_tick)
            .as_secs_f32()
            .min(0.08);
        self.last_fx_tick = now;
        for pt in &mut self.particles {
            pt.nx += pt.vx * dt;
            pt.ny += pt.vy * dt;
            pt.vy += 0.28 * dt;
            pt.life -= pt.decay * dt;
        }
        self.particles.retain(|pt| pt.life > 0.0);
    }

    fn draw_fortune(&mut self, cx: &mut Context<Self>) {
        self.rng_counter = self.rng_counter.wrapping_add(1);
        let mut rng = seed_u64(self.rng_counter);
        let mut idx = (pseudo_unit(&mut rng) * FORTUNES.len() as f32) as usize;
        idx = idx.min(FORTUNES.len() - 1);
        if self.fortune_index == Some(idx) {
            idx = (idx + 1) % FORTUNES.len();
        }
        self.fortune_index = Some(idx);
        cx.notify();
    }

    fn time_tile(value: u64, label: &'static str) -> Div {
        v_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .py(px(16.))
            .px(px(8.))
            .rounded(px(12.))
            .bg(Hsla::from(rgb(TILE_BG)).opacity(0.48))
            .child(
                div()
                    .text_size(px(38.))
                    .line_height(relative(1.05))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(CREAM))
                    .child(format!("{value:02}")),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(GOLD))
                    .child(label),
            )
    }

    fn poem_lines(text: &'static str, color: Hsla) -> Div {
        v_flex().gap(px(2.)).children(text.lines().map(|line| {
            div()
                .text_size(px(13.))
                .line_height(relative(1.45))
                .text_color(color)
                .child(line)
        }))
    }
}

impl Render for TetPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now_ms = Utc::now().timestamp_millis();
        let parts = remaining_parts(now_ms, self.target_ms);
        let tet_is_here = parts.is_none();
        if tet_is_here && !self.celebrated {
            self.celebrated = true;
            self.launch_fireworks(4, cx);
        }

        let header = h_flex()
            .flex_none()
            .h(px(54.))
            .px(px(18.))
            .items_center()
            .justify_between()
            .gap(px(12.))
            .border_b_1()
            .border_color(theme::border())
            .child(
                h_flex()
                    .min_w_0()
                    .overflow_hidden()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(16.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text())
                            .child("🧧 Góc Tết Đinh Mùi 2027"),
                    )
                    .child(
                        div()
                            .flex_none()
                            .px(px(9.))
                            .py(px(3.))
                            .rounded_full()
                            .bg(Hsla::from(rgb(GOLD)).opacity(0.16))
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::accent_text())
                            .child(if tet_is_here {
                                "Nghỉ Tết rồi mấy ní ơi!! 🎉"
                            } else {
                                "Sắp được nghỉ Tết rồi mấy ní ơi!! 🎉"
                            }),
                    ),
            )
            .child(h_flex().flex_none().items_center().gap(px(6.)).when(
                !cx.reduce_motion(),
                |row| {
                    row.child(
                        div()
                            .id("tet-btn-fireworks")
                            .focusable()
                            .tab_stop(true)
                            .role(Role::Button)
                            .aria_label("Bắn pháo hoa")
                            .focus_visible(|btn| btn.opacity(0.8))
                            .flex_none()
                            .ml(px(4.))
                            .px(px(13.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .bg(linear_gradient(
                                135.,
                                linear_color_stop(rgb(GOLD), 0.),
                                linear_color_stop(rgb(GOLD_DARK), 1.),
                            ))
                            .text_size(px(12.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(GOLD_INK))
                            .hover(|btn| btn.opacity(0.92))
                            .on_click(cx.listener(|this, _, _, cx| this.launch_fireworks(3, cx)))
                            .child("🎆 Bắn pháo hoa"),
                    )
                },
            ));

        let hero_body = match parts {
            None => v_flex()
                .items_center()
                .gap(px(8.))
                .py(px(14.))
                .child(
                    div()
                        .text_size(px(24.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(GOLD_SOFT))
                        .child("🎆 TẾT TỚI RỒI BÀ CON ƠI!! CHÚC MỪNG NĂM MỚI 2027!! 🎆"),
                )
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(rgb(CREAM))
                        .child("Quẩy lên thôi! Lì xì đâu đưa đây, năm nay ăn chơi tới bến nha!"),
                )
                .into_any_element(),
            Some(_) if self.target_ms - now_ms <= 10_000 => {
                let secs = ((self.target_ms - now_ms + 999) / 1_000).max(1);
                v_flex()
                    .items_center()
                    .gap(px(8.))
                    .py(px(12.))
                    .child(
                        div()
                            .text_size(px(88.))
                            .line_height(relative(1.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(GOLD))
                            .child(format!("{secs}")),
                    )
                    .child(
                        div()
                            .text_size(px(14.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Hsla::from(rgb(CREAM)).opacity(0.92))
                            .child("Chuẩn bị hú hét đón Giao Thừa nàoooo!! 🥳"),
                    )
                    .into_any_element()
            }
            Some(p) => {
                let pct = progress_fraction(now_ms, self.start_ms, self.target_ms);
                v_flex()
                    .w_full()
                    .items_center()
                    .gap(px(20.))
                    .child(
                        h_flex()
                            .w_full()
                            .max_w(px(620.))
                            .gap(px(12.))
                            .child(Self::time_tile(p.days, "NGÀY"))
                            .child(Self::time_tile(p.hours, "GIỜ"))
                            .child(Self::time_tile(p.minutes, "PHÚT"))
                            .child(Self::time_tile(p.seconds, "GIÂY")),
                    )
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(560.))
                            .gap(px(7.))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .text_size(px(11.5))
                                    .text_color(Hsla::from(rgb(CREAM)).opacity(0.8))
                                    .child("Mức độ hóng Tết của cả team 🔥")
                                    .child(format!("{:.1}%", pct * 100.0)),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(7.))
                                    .rounded_full()
                                    .bg(white().opacity(0.16))
                                    .overflow_hidden()
                                    .child(div().h_full().w(relative(pct)).rounded_full().bg(
                                        linear_gradient(
                                            90.,
                                            linear_color_stop(rgb(GOLD_DARK), 0.),
                                            linear_color_stop(rgb(GOLD_LIGHT), 1.),
                                        ),
                                    )),
                            ),
                    )
                    .into_any_element()
            }
        };

        let hero_card = v_flex()
            .relative()
            .w_full()
            .items_center()
            .px(px(28.))
            .py(px(28.))
            .gap(px(6.))
            .rounded(px(16.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(rgb(CRIMSON_START), 0.),
                linear_color_stop(rgb(CRIMSON_END), 1.),
            ))
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top(px(16.))
                    .left(px(22.))
                    .text_size(px(24.))
                    .child("🏮"),
            )
            .child(
                div()
                    .absolute()
                    .top(px(16.))
                    .right(px(22.))
                    .text_size(px(24.))
                    .child("🏮"),
            )
            .child(
                div()
                    .px(px(12.))
                    .py(px(4.))
                    .rounded_full()
                    .bg(Hsla::from(rgb(GOLD)).opacity(0.16))
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(GOLD_SOFT))
                    .child("🐐 NĂM CON DÊ 2027"),
            )
            .child(
                div()
                    .mt(px(4.))
                    .text_size(px(26.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(CREAM))
                    .child(if tet_is_here {
                        "Tết tới thiệt rồi nè!"
                    } else {
                        "Còn bao lâu nữa tới Giao Thừa nè?"
                    }),
            )
            .child(
                div()
                    .mb(px(14.))
                    .text_size(px(13.5))
                    .text_color(Hsla::from(rgb(CREAM)).opacity(0.8))
                    .child(if tet_is_here {
                        "Mùng 1 là Thứ Bảy 06/02/2027, xõa thôi chớ còn chờ gì nữa!"
                    } else {
                        "Mùng 1 là Thứ Bảy 06/02/2027 đó, ráng cày nốt mấy hôm rồi xõa nha!"
                    }),
            )
            .child(hero_body);

        let milestones_card =
            v_flex()
                .flex_1()
                .min_w(px(CARD_MIN_WIDTH))
                .p(px(16.))
                .gap(px(10.))
                .rounded(px(12.))
                .bg(theme::surface_raised())
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::text())
                        .child("🗓️ Đếm ngày nghỉ Tết"),
                )
                .child(
                    v_flex()
                        .gap(px(8.))
                        .children(MILESTONES.iter().enumerate().map(
                            |(i, (name, date, highlight))| {
                                let name_color = if *highlight {
                                    theme::accent_text()
                                } else {
                                    theme::text_soft()
                                };
                                let date_color = if *highlight {
                                    theme::accent_text()
                                } else {
                                    theme::text_muted()
                                };
                                h_flex()
                                    .justify_between()
                                    .gap(px(8.))
                                    .pb(px(if i + 1 < MILESTONES.len() { 7. } else { 0. }))
                                    .when(i + 1 < MILESTONES.len(), |row| {
                                        row.border_b_1().border_color(theme::border())
                                    })
                                    .child(
                                        div()
                                            .min_w_0()
                                            .text_size(px(12.5))
                                            .font_weight(if *highlight {
                                                FontWeight::BOLD
                                            } else {
                                                FontWeight::MEDIUM
                                            })
                                            .text_color(name_color)
                                            .child(*name),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_size(px(12.))
                                            .font_weight(if *highlight {
                                                FontWeight::BOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(date_color)
                                            .child(*date),
                                    )
                            },
                        )),
                );

        let current_wish = WISHES[self.wish_index];
        let is_copied = self.copied_until.is_some();
        let wish_card = v_flex()
            .debug_selector(|| "shell/islands/main/tet/poem".into())
            .flex_1()
            .min_w(px(CARD_MIN_WIDTH))
            .p(px(16.))
            .gap(px(10.))
            .rounded(px(12.))
            .bg(theme::surface_raised())
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .child("💌 Thơ chúc “mặn mòi”"),
            )
            .child(
                div()
                    .flex_1()
                    .child(Self::poem_lines(current_wish, theme::text_soft())),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("tet-btn-next-wish")
                            .focusable()
                            .tab_stop(true)
                            .role(Role::Button)
                            .aria_label("Bài khác đi")
                            .focus_visible(|btn| btn.opacity(0.8))
                            .flex_none()
                            .px(px(12.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .bg(theme::surface())
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .hover(|btn| btn.bg(theme::row_hover()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.wish_index = (this.wish_index + 1) % WISHES.len();
                                this.copied_until = None;
                                cx.notify();
                            }))
                            .child("🎲 Bài khác đi"),
                    )
                    .child(
                        div()
                            .id("tet-btn-copy-wish")
                            .debug_selector(|| "shell/islands/main/tet/poem/copy".into())
                            .focusable()
                            .tab_stop(true)
                            .role(Role::Button)
                            .aria_label("Copy")
                            .focus_visible(|btn| btn.opacity(0.8))
                            .flex_none()
                            .px(px(12.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .bg(theme::surface())
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .hover(|btn| btn.bg(theme::row_hover()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    WISHES[this.wish_index].to_owned(),
                                ));
                                this.copied_until = Some(Instant::now() + COPIED_RESET);
                                this.start_ticker(cx);
                            }))
                            .child(if is_copied {
                                "Đã copy! 🎉"
                            } else {
                                "📋 Copy"
                            }),
                    ),
            );

        let (fortune_rank, fortune_text) = match self.fortune_index {
            Some(idx) => FORTUNES[idx],
            None => (
                "Sẵn sàng chưa nè?",
                "Lắc nhẹ một cái xem thơ\nĐinh Mùi năm tới bất ngờ cỡ nao! 😆",
            ),
        };
        let fortune_card = v_flex()
            .flex_1()
            .min_w(px(CARD_MIN_WIDTH))
            .p(px(16.))
            .gap(px(10.))
            .rounded(px(12.))
            .bg(theme::surface_raised())
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .child("🎋 Gieo quẻ bằng thơ"),
            )
            .child(
                v_flex()
                    .flex_1()
                    .p(px(10.))
                    .gap(px(4.))
                    .rounded(px(8.))
                    .bg(theme::surface())
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::accent_text())
                            .child(fortune_rank),
                    )
                    .child(Self::poem_lines(fortune_text, theme::text())),
            )
            .child(
                div()
                    .id("tet-btn-fortune")
                    .focusable()
                    .tab_stop(true)
                    .role(Role::Button)
                    .aria_label("Lắc quẻ liền tay")
                    .focus_visible(|btn| btn.opacity(0.8))
                    .flex_none()
                    .self_start()
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(rgb(GOLD), 0.),
                        linear_color_stop(rgb(GOLD_DARK), 1.),
                    ))
                    .text_size(px(12.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(GOLD_INK))
                    .hover(|btn| btn.opacity(0.92))
                    .on_click(cx.listener(|this, _, _, cx| this.draw_fortune(cx)))
                    .child("🤞 Lắc quẻ liền tay!"),
            );

        let info_grid = h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(14.))
            .items_stretch()
            .child(milestones_card)
            .child(wish_card)
            .child(fortune_card);

        let content = v_flex()
            .w_full()
            .max_w(px(880.))
            .mx_auto()
            .px(px(24.))
            .py(px(24.))
            .gap(px(18.))
            .child(hero_card)
            .child(info_grid);

        let particles = self.particles.clone();
        let fx_layer = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if particles.is_empty() {
                    return;
                }
                let width = f32::from(bounds.size.width);
                let height = f32::from(bounds.size.height);
                for pt in &particles {
                    let x = bounds.left() + px(pt.nx * width);
                    let y = bounds.top() + px(pt.ny * height);
                    let r = px(2.5);
                    let color = Hsla::from(rgb(pt.color)).opacity(pt.life.clamp(0.0, 1.0));
                    window.paint_quad(
                        fill(
                            Bounds::new(point(x - r, y - r), size(r * 2., r * 2.)),
                            color,
                        )
                        .corner_radii(r),
                    );
                }
            },
        )
        .absolute()
        .inset_0();

        v_flex()
            .debug_selector(|| "shell/islands/main/tet".into())
            .relative()
            .size_full()
            .bg(theme::surface())
            .rounded(px(10.))
            .overflow_hidden()
            .child(header)
            .child(
                div()
                    .id("tet-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(content),
            )
            .child(fx_layer)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CountdownParts, PREVIOUS_TET_RFC3339, TET_RFC3339, parse_ms, progress_fraction,
        remaining_parts,
    };

    #[test]
    fn counts_down_to_midnight_in_vietnam() {
        let eve = parse_ms("2027-02-05T16:59:59Z");
        let left = remaining_parts(eve, parse_ms(TET_RFC3339)).expect("not Tết yet");
        assert_eq!(
            (left.days, left.hours, left.minutes, left.seconds),
            (0, 0, 0, 1)
        );
        assert!(parse_ms(PREVIOUS_TET_RFC3339) < eve);
    }

    #[test]
    fn remaining_parts_returns_none_at_or_after_target() {
        assert_eq!(remaining_parts(1_000, 1_000), None);
        assert_eq!(remaining_parts(2_000, 1_000), None);
    }

    #[test]
    fn remaining_parts_decomposes_days_hours_minutes_seconds() {
        let offset = (2 * 86_400 + 3 * 3_600 + 4 * 60 + 5) * 1_000 + 750;
        assert_eq!(
            remaining_parts(10_000, 10_000 + offset),
            Some(CountdownParts {
                days: 2,
                hours: 3,
                minutes: 4,
                seconds: 5,
            })
        );
    }

    #[test]
    fn progress_fraction_clamps_bounds_and_handles_midpoint() {
        assert_eq!(progress_fraction(0, 100, 200), 0.0);
        assert_eq!(progress_fraction(150, 100, 200), 0.5);
        assert_eq!(progress_fraction(300, 100, 200), 1.0);
        assert_eq!(progress_fraction(150, 200, 200), 1.0);
    }
}
