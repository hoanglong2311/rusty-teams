//! The seasonal Tết tab: a goat eats the calendar down to Lunar New Year of Đinh Mùi. Poems to copy and
//! fortunes to draw. The picture is in [`scene`].

mod scene;

use std::ops::Range;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::Utc;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use scene::{
    CONFETTI, EAT_SECONDS, INK, Layout, Motion, PAPER, PULL_SECONDS, Phase, RED, Scene, Scrap,
    YELLOW,
};

/// Lunar New Year of Đinh Mùi: 6 February 2027, midnight in Vietnam.
const TET_MS: i64 = 1_801_846_800_000;
const FRAME: Duration = Duration::from_millis(33);
const COPIED_RESET: Duration = Duration::from_millis(1_400);
/// How fast the goat moves to its next place, in shares of the way a second.
const GOAT_PACE: f32 = 6.;

/// Seconds after which chewing, tail and ear are all back where they began.
const CHEW_LOOP: f32 = 40.;

const DISPLAY_FONT: &str = "Tet Slab";
const DISPLAY_FONT_FILE: &[u8] = include_bytes!("../../assets/fonts/TetSlab.ttf");

const POEMS: [&str; 15] = [
    "Dê con gặm lịch mỗi ngày,\nGặm luôn deadline, gặm bay họp hành.\nTết về ví phải thật xanh,\nXanh màu tiền nhé, đừng xanh mặt mày.",
    "Mùng Một ăn bánh với giò,\nMùng Hai ăn nốt, chẳng lo cái gì.\nMùng Ba quần chật tí ti,\nMùng Tư quần chật thì đi mua quần.",
    "Sếp ơi em hết pin rồi,\nCho em về sớm em ngồi canh nồi.\nBánh chưng còn chửa kịp sôi,\nTin nhắn công việc xin thôi, để dành.",
    "Họ hàng hỏi chuyện cưới xin,\nEm cười em bảo: để nhìn ví em.\nVí em mỏng tựa que kem,\nNắng lên là chảy, ai thèm cưới chung?",
    "Chúc bạn bug tự sửa mình,\nBuild lên một phát xanh xinh cả màn.\nThứ Sáu chẳng đứa nào gan\nĐem code lên bản chạy ngang Giao Thừa.",
    "Năm Dê gõ cửa rồi nha,\nTiền vô như nước, chẳng ra đồng nào.\nSếp hiền, lương thưởng tăng cao,\nBao giờ hỏi cưới? Đánh bài chuồn ngay!",
    "Chúc bạn sáng ngủ tới trưa,\nTrưa ăn bánh chưng, tối chưa ngán liền.\nMở app chỉ thấy đầy tiền,\nCả năm vui vẻ, chẳng phiền deadline!",
    "Đinh Mùi sếp gọi đi đâu?\n“Em xin nghỉ Tết” gật đầu cái xong!\nChúc cho công việc hanh thông,\nHọp hành 5 phút rồi không họp nữa!",
    "Ăn Tết mà chẳng tăng cân,\nUống trà sữa mãi vẫn dần đẹp hơn.\nChúc cho ví dày chẳng sờn,\nCả năm rủng rỉnh khỏi hờn chuyện chi!",
    "Tết này chúc hội còn đang,\nCô đơn lẻ bóng mơ màng tình duyên.\nRa giêng gặp được người hiền,\nMùng 1 năm tới hết liền FA!",
    "Năm mới chúc cả nhà mình,\nCười vang như pháo, lung linh như đèn.\nAi còn nợ cũ chưa quên,\nTự giác ting ting trước thêm Giao Thừa!",
    "Chúc bạn bug tự biến tan,\nChiều thứ 6 bấm chẳng màng lo âu.\nĐường về hết sạch kẹt đâu,\nTrúng ngay kèo lẩu gật đầu đi ngay!",
    "Xuân sang gió thổi hiu hiu,\nChúc bạn trúng số, người yêu xếp hàng.\nViệc làm nhẹ tựa mây ngang,\nLương về ngập ví, dịu dàng cả năm!",
    "Thịt kho hột vịt thơm lừng,\nChúc bạn năm mới tưng bừng ăn chơi.\nĐẹp trai xinh gái sáng ngời,\nChuyện xui bay biến, nụ cười trên môi!",
    "Chúc bạn sức khỏe dồi dào,\nNgủ ngon như mèo, leo cao như dê.\nTiền về đếm mỏi tay ghê,\nNăm 2027 chẳng chê chỗ nào!",
];

const FORTUNES: [(&str, &str); 16] = [
    (
        "Quẻ Ngậm Tiền",
        "Năm nay mở túi áo ra,\nThấy tờ hai chục, thế là lộc xuân.",
    ),
    (
        "Quẻ Né Họp",
        "Họp dời rồi lại họp dời,\nDời luôn qua Tết cho người thảnh thơi.",
    ),
    (
        "Quẻ No Căng",
        "Cái cân thấy bạn là run,\nThôi cho nó nghỉ, ta cùng ăn thêm.",
    ),
    (
        "Quẻ Có Đôi",
        "Ra Giêng có đứa nhắn tin,\nKhông vay tiền nhé, thật tình hỏi thăm.",
    ),
    (
        "Quẻ Dê Húc",
        "Khó khăn cứ cúi đầu lao,\nHúc xong mới nhớ tường cao hơn mình.",
    ),
    (
        "Quẻ Ngủ Nướng",
        "Đồng hồ báo thức reo vang,\nDê ăn mất rồi, cứ an tâm nằm.",
    ),
    (
        "Quẻ Xịn",
        "Áo khoác cũ mốc treo tường,\nThò tay vào túi bỗng vương tờ tiền.\nNăm nay vía lộc thật hiền,\nNgồi im cũng gặp duyên tiền tìm sang!",
    ),
    (
        "Quẻ Đỉnh",
        "Dê con nhảy tót qua đồi,\nDeadline đuổi sát bạn cười chạy xa.\nNăm giờ đúng đã về nhà,\nSếp chưa kịp nhắn, ta đà tới nơi!",
    ),
    (
        "Quẻ Thơm",
        "Số hưởng tới rồi bạn ơi,\nĐi ăn gặp bạn hay mời trả luôn.\nTrà sữa giảm giá ngập tràn,\nTủ lạnh mở cửa đồ ngon sẵn sàng!",
    ),
    (
        "Quẻ Hường",
        "Qua rằm tháng Giêng đẹp trời,\nTự dưng có đứa nhắn lời chúc ngon.\nTối về tim đập lon ton,\nNgó quanh văn phòng coi còn ai chưa?",
    ),
    (
        "Quẻ Chill",
        "Nói gì sếp cũng gật đầu,\nXin nghỉ hai buổi chẳng sầu chẳng la.\nLương tăng thưởng cũng nở hoa,\nCả team ngưỡng mộ, riêng ta cứ cười!",
    ),
    (
        "Quẻ Ngon",
        "Bánh chưng rán giòn thơm ngon,\nThịt kho mềm rục làm tròn vị xuân.\nĐừng dại bước tới cái cân,\nCứ ăn tới Mùng Mười dần tính sau!",
    ),
    (
        "Quẻ Bá Đạo",
        "Bàn phím gõ nhẹ một hồi,\nCode chạy mượt rụi, chẳng rơi lỗi nào.\nThứ sáu đóng máy đi dạo,\nTối nay quẩy tới sáng nào cũng êm!",
    ),
    (
        "Quẻ Đỏ",
        "Tất niên rút phiếu đầu hàng,\nHào quang lấp lánh trúng ngay giải to.\nMấy ní đứng cạnh trầm trồ,\nNhớ khao ly nước cho bồ xin vía!",
    ),
    (
        "Quẻ Chậm Mà Chắc",
        "Đầu năm hơi bận một tí,\nQua mùa tháng Ba đời thì nở hoa.\nNhớ uống đủ nước mỗi ngày,\nNgủ sớm một chút là ta giàu liền!",
    ),
    (
        "Quẻ Cực Phẩm",
        "Chẳng cần đoán trước điều chi,\nNăm nay bốn chữ: VUI – KHỎE – GIÀU – SƯỚNG!\nMở lòng đón lấy yêu thương,\nĐinh Mùi rực rỡ, đường trường thênh thang!",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CountdownParts {
    days: u64,
    hours: u64,
    minutes: u64,
    seconds: u64,
}

fn remaining_parts(now_ms: i64, target_ms: i64) -> Option<CountdownParts> {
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

/// The countdown as a sentence, with the places of its numbers.
fn countdown_text(left: CountdownParts) -> (String, Vec<Range<usize>>) {
    let mut text = String::from("Còn ");
    let mut numbers = Vec::new();
    for (value, unit) in [
        (left.days.to_string(), " ngày "),
        (format!("{:02}", left.hours), " giờ "),
        (format!("{:02}", left.minutes), " phút "),
        (format!("{:02}", left.seconds), " giây."),
    ] {
        numbers.push(text.len()..text.len() + value.len());
        text.push_str(&value);
        text.push_str(unit);
    }
    (text, numbers)
}

fn seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |since| since.as_nanos() as u64)
}

fn pseudo_unit(state: &mut u64) -> f32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    ((*state >> 32) as u32) as f32 / u32::MAX as f32
}

pub struct TetPage {
    poem: usize,
    fortune: Option<usize>,
    /// The fortune in the paper ball, shown when it lands.
    pulled: Option<(Instant, usize)>,
    eaten_at: Option<Instant>,
    copied_until: Option<Instant>,
    celebrated: bool,
    scraps: Vec<(Scrap, Instant)>,
    goat: Option<(f32, f32)>,
    /// Seconds the goat has been chewing. Stands still while the page is not lively.
    chewed: f32,
    last_step: Instant,
    /// Size of the page at the last draw, to place the picture.
    page: Option<Size<Pixels>>,
    /// The goat chews: the window is in front and motion is not reduced.
    lively: bool,
    rng: u64,
    /// Runs only while the page is on screen.
    ticker: Option<Task<()>>,
}

impl TetPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let _ = cx
            .text_system()
            .add_fonts(vec![std::borrow::Cow::Borrowed(DISPLAY_FONT_FILE)]);
        Self {
            poem: 0,
            fortune: None,
            pulled: None,
            eaten_at: None,
            copied_until: None,
            celebrated: false,
            scraps: Vec::new(),
            goat: None,
            chewed: 0.,
            last_step: Instant::now(),
            page: None,
            lively: false,
            rng: seed(),
            ticker: None,
        }
    }

    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown {
            self.start_ticker(cx);
        } else {
            self.ticker = None;
            self.scraps.clear();
            self.eaten_at = None;
            self.goat = None;
            self.land_fortune();
        }
    }

    fn start_ticker(&mut self, cx: &mut Context<Self>) {
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(wait) = this.update(cx, |page, cx| {
                    page.step(cx);
                    cx.notify();
                    page.next_tick(Utc::now().timestamp_millis())
                }) else {
                    break;
                };
                cx.background_executor().timer(wait).await;
            }
        }));
    }

    /// Every frame while something moves, else on the next whole second of the countdown.
    fn next_tick(&self, now_ms: i64) -> Duration {
        let busy = self.pulled.is_some()
            || self.eaten_at.is_some()
            || !self.scraps.is_empty()
            || self.copied_until.is_some();
        if self.lively || busy {
            return FRAME;
        }
        Duration::from_millis((TET_MS - now_ms).rem_euclid(1_000) as u64 + 1)
    }

    fn step(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let passed = now.duration_since(self.last_step).as_secs_f32().min(0.1);
        self.last_step = now;
        let calm = cx.reduce_motion();
        if self.lively {
            self.chewed = (self.chewed + passed) % CHEW_LOOP;
        }
        if self.copied_until.is_some_and(|until| now >= until) {
            self.copied_until = None;
        }
        if self
            .eaten_at
            .is_some_and(|at| now.duration_since(at).as_secs_f32() >= EAT_SECONDS)
        {
            self.eaten_at = None;
            self.throw_scraps(12, 170., 50., &[PAPER]);
        }
        if self
            .pulled
            .is_some_and(|(at, _)| now.duration_since(at).as_secs_f32() >= PULL_SECONDS)
        {
            self.land_fortune();
        }
        self.scraps
            .retain(|(scrap, born)| now.duration_since(*born).as_secs_f32() < scrap.seconds);

        let scene = Scene::at(Utc::now().timestamp_millis());
        let target = scene.goat();
        self.goat = Some(match self.goat {
            Some((x, y)) if self.lively => {
                let share = 1. - (-passed * GOAT_PACE).exp();
                (x + (target.0 - x) * share, y + (target.1 - y) * share)
            }
            _ => target,
        });
        if scene.phase == Phase::Tet && !self.celebrated {
            self.celebrated = true;
            if !calm {
                self.throw_confetti();
            }
        }
    }

    fn land_fortune(&mut self) {
        if let Some((_, fortune)) = self.pulled.take() {
            self.fortune = Some(fortune);
        }
    }

    fn throw_scraps(&mut self, count: usize, spread: f32, rise: f32, colors: &[u32]) {
        let from = self.goat.unwrap_or_default();
        self.throw(count, from, spread, rise, colors);
    }

    fn throw_confetti(&mut self) {
        self.throw(120, (580., 300.), 1050., 260., &CONFETTI);
    }

    fn throw(&mut self, count: usize, from: (f32, f32), spread: f32, rise: f32, colors: &[u32]) {
        let born = Instant::now();
        for index in 0..count {
            let mut unit = || pseudo_unit(&mut self.rng);
            let scrap = Scrap {
                from,
                drift: (unit() - 0.5) * spread,
                rise: rise * (0.4 + unit()),
                size: 6. + unit() * 9.,
                color: colors[index % colors.len()],
                seconds: 1.1 + unit() * 0.9,
            };
            self.scraps.push((scrap, born));
        }
    }

    fn pull_beard(&mut self, cx: &mut Context<Self>) {
        if self.pulled.is_some() {
            return;
        }
        let mut next = (pseudo_unit(&mut self.rng) * FORTUNES.len() as f32) as usize;
        next = next.min(FORTUNES.len() - 1);
        if self.fortune == Some(next) {
            next = (next + 1) % FORTUNES.len();
        }
        self.pulled = Some((Instant::now(), next));
        if cx.reduce_motion() {
            self.land_fortune();
        }
        self.start_ticker(cx);
    }

    fn next_poem(&mut self, cx: &mut Context<Self>) {
        self.poem = (self.poem + 1) % POEMS.len();
        self.copied_until = None;
        if !cx.reduce_motion() {
            self.eaten_at = Some(Instant::now());
        }
        self.start_ticker(cx);
    }

    fn copy_poem(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(POEMS[self.poem].to_owned()));
        self.copied_until = Some(Instant::now() + COPIED_RESET);
        self.start_ticker(cx);
    }

    fn motion(&self, scene: &Scene, calm: bool) -> Motion {
        let goat = self.goat.unwrap_or_else(|| scene.goat());
        if calm {
            return Motion {
                goat,
                ..Motion::default()
            };
        }
        let since = |at: Instant| at.elapsed().as_secs_f32();
        Motion {
            time: self.chewed,
            goat,
            pull: self.pulled.map(|(at, _)| since(at)),
            eat: self.eaten_at.map(since),
        }
    }

    /// Everything beside the picture: the countdown in words, the buttons and the fortune.
    fn side(&self, now_ms: i64, scene: &Scene, layout: &Layout, cx: &mut Context<Self>) -> Div {
        // Beside the picture it grows along with it. Under the picture it sits on the green ground.
        let scale = layout.side_scale;
        let unit = |value: f32| px(value * scale);
        let color = if layout.stacked { PAPER } else { INK };
        let headline = match scene.phase {
            Phase::Counting(days) => format!("Dê ăn hết {days} tờ lịch là tới Tết"),
            Phase::LastSeconds(_) => "Ráng nuốt nốt nào…".to_owned(),
            Phase::Tet => "Hết lịch. Nghỉ!".to_owned(),
        };
        let body = |text: AnyElement| {
            div()
                .text_size(unit(14.))
                .line_height(unit(21.))
                .font_weight(FontWeight::MEDIUM)
                .child(text)
        };
        let clock = match remaining_parts(now_ms, TET_MS) {
            Some(left) => {
                let (text, numbers) = countdown_text(left);
                let bold = HighlightStyle {
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                };
                let text = StyledText::new(text)
                    .with_highlights(numbers.into_iter().map(|range| (range, bold)));
                v_flex().child(body(text.into_any_element())).child(body(
                    "Mỗi giờ dê gặm một miếng, hết ngày hết một tờ.".into_any_element(),
                ))
            }
            None => v_flex()
                .child(body("Lịch cũ nằm trong bụng dê rồi.".into_any_element()))
                .child(body(
                    "Chúc mừng năm mới, nhớ lì xì cho nó.".into_any_element(),
                )),
        };
        let (title, verse) = match self.fortune {
            Some(index) => FORTUNES[index],
            None => (
                "Dê đang ngậm một quẻ",
                "Giật râu nó là nhả.\nNó kêu to đó, đừng giật mình.",
            ),
        };
        let slip = div()
            .id("tet-fortune")
            .role(Role::Label)
            .aria_value(format!("{title}\n{verse}"))
            .debug_selector(|| "shell/islands/main/tet/fortune".into())
            .relative()
            .mt(unit(20.))
            .min_h(unit(148.))
            .px(unit(14.))
            .pt(unit(18.))
            .pb(unit(20.))
            .text_color(rgb(INK))
            .child(
                canvas(
                    |_, _, _| {},
                    |bounds, _, window, _| scene::paint_slip(bounds, window),
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .relative()
                    .font_family(DISPLAY_FONT)
                    .text_size(unit(18.))
                    .line_height(unit(24.))
                    .text_color(rgb(RED))
                    .child(title),
            )
            .child(
                v_flex()
                    .relative()
                    .mt(unit(7.))
                    .children(verse.lines().map(|line| {
                        div()
                            .text_size(unit(13.))
                            .line_height(unit(22.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(line)
                    })),
            );

        v_flex()
            .text_color(rgb(color))
            .child(
                div()
                    .id("tet-headline")
                    .role(Role::Label)
                    .aria_value(headline.clone())
                    .font_family(DISPLAY_FONT)
                    .text_size(unit(27.))
                    .line_height(unit(33.))
                    .child(headline),
            )
            .child(clock.mt(unit(14.)))
            .child(
                button("tet-btn-fortune", "Giật râu xin quẻ", scale, color)
                    .mt(unit(18.))
                    .py(unit(13.))
                    .text_size(unit(15.))
                    .map(|button| {
                        if layout.stacked {
                            button.bg(rgb(YELLOW)).text_color(rgb(INK))
                        } else {
                            button.bg(rgb(INK)).text_color(rgb(PAPER))
                        }
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.pull_beard(cx))),
            )
            .child(
                h_flex()
                    .mt(unit(8.))
                    .gap(unit(8.))
                    .child(
                        button("tet-btn-next-poem", "Bài thơ khác", scale, color)
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| this.next_poem(cx))),
                    )
                    .child(
                        button(
                            "tet-btn-copy-poem",
                            if self.copied_until.is_some() {
                                "Đã copy"
                            } else {
                                "Copy thơ"
                            },
                            scale,
                            color,
                        )
                        .debug_selector(|| "shell/islands/main/tet/copy".into())
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| this.copy_poem(cx))),
                    ),
            )
            .child(slip)
    }
}

/// `ring` marks the focused button and contrasts with the ground behind it.
fn button(id: &'static str, label: &'static str, scale: f32, ring: u32) -> Stateful<Div> {
    div()
        .id(id)
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(label)
        .min_w_0()
        .py(px(11. * scale))
        .rounded(px(9. * scale))
        .cursor_pointer()
        .bg(rgb(PAPER))
        .text_color(rgb(INK))
        .text_size(px(13.5 * scale))
        .line_height(px(18. * scale))
        .font_weight(FontWeight::BOLD)
        .text_center()
        .hover(|button| button.opacity(0.88))
        .focus_visible(move |button| {
            button
                .bg(rgb(RED))
                .text_color(rgb(PAPER))
                .shadow(vec![BoxShadow {
                    color: rgb(ring).into(),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(3.),
                    inset: false,
                }])
        })
        .child(label)
}

impl Render for TetPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let calm = cx.reduce_motion();
        self.lively = window.is_window_active() && !calm;
        let page = self.page.unwrap_or_else(|| window.viewport_size());
        let layout = Layout::new(f32::from(page.width), f32::from(page.height));
        let now_ms = Utc::now().timestamp_millis();
        let scene = Scene::at(now_ms);
        let motion = self.motion(&scene, calm);
        let poem = POEMS[self.poem];

        let measure = {
            let page = cx.entity().downgrade();
            canvas(
                move |bounds, _, cx| {
                    let size = bounds.size;
                    if page
                        .upgrade()
                        .is_some_and(|page| page.read(cx).page != Some(size))
                    {
                        let page = page.clone();
                        cx.defer(move |cx| {
                            let _ = page.update(cx, |page, cx| {
                                page.page = Some(size);
                                cx.notify();
                            });
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        let back = {
            let scene = scene.clone();
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    scene::paint_back(bounds, &layout, &scene, &motion, poem, window, cx)
                },
            )
            .absolute()
            .inset_0()
        };
        let front = {
            let scene = scene.clone();
            let scraps: Vec<(Scrap, f32)> = self
                .scraps
                .iter()
                .map(|(scrap, born)| (*scrap, born.elapsed().as_secs_f32()))
                .collect();
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    scene::paint_front(bounds, &layout, &scene, &motion, &scraps, window, cx)
                },
            )
            .absolute()
            .inset_0()
        };
        let place = |area: Bounds<Pixels>| {
            div()
                .absolute()
                .left(area.left())
                .top(area.top())
                .w(area.size.width)
        };
        let sheet = place(layout.sheet())
            .h(layout.sheet().size.height)
            .id("tet-sheet")
            .debug_selector(|| "shell/islands/main/tet/poem".into())
            .role(Role::Label)
            .aria_value(format!("{}\n{poem}", scene.spoken_date()));
        let beard = place(layout.beard(motion.goat))
            .h(layout.beard(motion.goat).size.height)
            .id("tet-beard")
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.pull_beard(cx)));
        let side = self.side(now_ms, &scene, &layout, cx);
        let content = v_flex()
            .relative()
            .w_full()
            .min_h(page.height)
            .child(back)
            .child(sheet)
            .child(front)
            .child(beard)
            .child(div().flex_none().h(px(layout.height)))
            .map(|content| {
                if layout.stacked {
                    content.child(
                        side.relative()
                            .w_full()
                            .max_w(px(480.))
                            .mx_auto()
                            .px(px(24.))
                            .pt(px(8.))
                            .pb(px(28.)),
                    )
                } else {
                    let area = layout.side();
                    content.child(
                        side.absolute()
                            .left(area.left())
                            .top(area.top())
                            .w(area.size.width),
                    )
                }
            });

        div()
            .debug_selector(|| "shell/islands/main/tet".into())
            .relative()
            .size_full()
            .bg(rgb(YELLOW))
            .rounded(px(10.))
            .overflow_hidden()
            .child(measure)
            .child(
                div()
                    .id("tet-scroll")
                    .size_full()
                    .overflow_y_scrollbar()
                    .child(content),
            )
    }
}

#[cfg(test)]
fn parse_ms(rfc3339: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(rfc3339)
        .expect("a valid time")
        .timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::{
        CountdownParts, FORTUNES, POEMS, TET_MS, countdown_text, parse_ms, remaining_parts,
    };

    #[test]
    fn counts_down_to_midnight_in_vietnam() {
        assert_eq!(TET_MS, parse_ms("2027-02-06T00:00:00+07:00"));
        let left = remaining_parts(TET_MS - 1_000, TET_MS).expect("not Tết yet");
        assert_eq!(
            (left.days, left.hours, left.minutes, left.seconds),
            (0, 0, 0, 1)
        );
        assert_eq!(remaining_parts(TET_MS, TET_MS), None);
        assert_eq!(remaining_parts(TET_MS + 1, TET_MS), None);
    }

    #[test]
    fn the_countdown_marks_its_numbers() {
        let left = CountdownParts {
            days: 2,
            hours: 3,
            minutes: 4,
            seconds: 5,
        };
        let offset = (2 * 86_400 + 3 * 3_600 + 4 * 60 + 5) * 1_000 + 750;
        assert_eq!(remaining_parts(10_000, 10_000 + offset), Some(left));
        let (text, numbers) = countdown_text(left);
        assert_eq!(text, "Còn 2 ngày 03 giờ 04 phút 05 giây.");
        let marked: Vec<&str> = numbers.into_iter().map(|range| &text[range]).collect();
        assert_eq!(marked, ["2", "03", "04", "05"]);
    }

    #[test]
    fn poems_have_four_lines_and_fortunes_two_to_four() {
        for poem in POEMS {
            assert_eq!(poem.lines().count(), 4);
        }
        for (_, verse) in FORTUNES {
            assert!((2..=4).contains(&verse.lines().count()));
        }
    }
}
