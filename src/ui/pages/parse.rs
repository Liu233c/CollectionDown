use crate::bili::api::{CardLayoutStyle, MediaCategory, MediaGroup, MediaItem};
use crate::bili::downloader::DownloadStatus;
use crate::core::format_speed;
use crate::ui::anim::{eval_curve, Curve, Tween};
use crate::ui::gfx::{progress_ring_elapsed, FontKind, Gfx, Rect, TextAlign, VAlign};
use crate::ui::state::{
    Action, AppState, CardPosAnim, CheckId, ExitingCard, HitRegistry, MediaFilter,
};
use crate::ui::text_input::{InputId, NativeEditHost};
use crate::ui::theme::{lerp_color, rgba, with_alpha, ThemePalette};
use crate::ui::widgets::{
    draw_badge, draw_button, draw_checkbox, draw_progress_bar, draw_scrollbar,
    draw_segmented_control, draw_text_box, BtnStyle,
};
use std::collections::HashSet;
use std::time::Instant;

const SECTION_ORDER: &[MediaCategory] = &[
    MediaCategory::Emoji,
    MediaCategory::FanCard,
    MediaCategory::CardBg,
    MediaCategory::Pendant,
    MediaCategory::Loading,
    MediaCategory::PlayIcon,
    MediaCategory::Thumbup,
    MediaCategory::SkinUi,
    MediaCategory::CollectChain,
    MediaCategory::CollectReward,
    MediaCategory::SplashBg,
    MediaCategory::UpgradeCover,
    MediaCategory::DrawAnim,
];

const STYLE_ORDER: &[CardLayoutStyle] = &[
    CardLayoutStyle::Portrait,
    CardLayoutStyle::Wide,
    CardLayoutStyle::Sticker,
    CardLayoutStyle::Video,
];

pub fn draw(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    edit_host: &mut NativeEditHost,
    pal: &ThemePalette,
    area: Rect,
    now: Instant,
) {
    let pad = 16.0f32;
    let x = area.x + pad;
    let w = (area.w - pad * 2.0).max(320.0);
    let mut y = area.y + 4.0;

    // 1. Minimal Top Action Bar (Search | URL TextBox | QR | Parse)
    let bar_h = 34.0f32;
    let gap = 6.0f32;
    let search_w = 76.0f32;
    let qr_w = 82.0f32;
    let parse_w = 72.0f32;

    let search_r = Rect::new(x, y, search_w, bar_h);
    draw_button(
        gfx,
        hits,
        pal,
        search_r,
        "搜索",
        Some('\u{E721}'),
        BtnStyle::Standard,
        true,
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::OpenSearchModal,
        4.0,
    );

    let div_x = search_r.right() + 8.0;
    gfx.draw_line(
        (div_x, y + 6.0),
        (div_x, y + bar_h - 6.0),
        1.0,
        pal.divider,
        false,
    );

    let url_x = div_x + 8.0;
    let url_w = (x + w - url_x - qr_w - parse_w - gap * 2.0).max(120.0);
    let url_r = Rect::new(url_x, y, url_w, bar_h);
    draw_text_box(
        gfx,
        hits,
        pal,
        edit_host,
        InputId::ParseUrl,
        url_r,
        &st.url_text,
        "粘贴收藏集 / 装扮链接或 ID，或拖入 / Ctrl+V 二维码图片...",
        None,
        Some(Action::ClearInput(InputId::ParseUrl)),
        st.hover_action.as_ref(),
    );

    let qr_r = Rect::new(url_r.right() + gap, y, qr_w, bar_h);
    draw_button(
        gfx,
        hits,
        pal,
        qr_r,
        "二维码",
        Some('\u{ED14}'),
        BtnStyle::Standard,
        !st.parsing,
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::PickQrFile,
        4.0,
    );

    let parse_r = Rect::new(qr_r.right() + gap, y, parse_w, bar_h);
    draw_button(
        gfx,
        hits,
        pal,
        parse_r,
        if st.parsing { "解析中" } else { "解析" },
        None,
        BtnStyle::Accent,
        !st.parsing,
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::ParseUrl,
        4.0,
    );

    y += bar_h + 12.0;

    // 2. Clean Two-Column Workspace (Left Gallery + Right Compact 264px Sidebar)
    let body_h = (area.bottom() - y - 14.0).max(200.0);
    let sidebar_w = if w >= 780.0 { 264.0f32 } else { 236.0f32 };
    let split_gap = 12.0f32;
    let left_w = (w - sidebar_w - split_gap).max(260.0);
    let left_area = Rect::new(x, y, left_w, body_h);
    let right_area = Rect::new(left_area.right() + split_gap, y, sidebar_w, body_h);

    draw_left_pane(gfx, st, hits, pal, left_area, now);
    draw_right_sidebar(gfx, st, hits, edit_host, pal, right_area, now);
}

struct SectionHeader {
    category: MediaCategory,
    rel_y: f32,
    total: usize,
    selected: usize,
}

fn draw_left_pane(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    area: Rect,
    now: Instant,
) {
    let ring_a = st.ring_opacity.value(now);
    let ring_s = st.ring_scale.value(now);

    if st.parsing || ring_a > 0.02 {
        st.gallery_scroll_max = 0.0;
        st.gallery_scroll = 0.0;
        let g = gfx.push_transform_opacity(
            area,
            0.0,
            0.0,
            ring_s,
            ring_s,
            area.cx(),
            area.cy(),
            ring_a,
        );
        gfx.draw_progress_ring(
            area.cx(),
            area.cy() - 14.0,
            18.0,
            3.0,
            progress_ring_elapsed(now),
            pal.accent,
        );
        gfx.draw_text(
            "正在解析...",
            Rect::new(area.x + 20.0, area.cy() + 16.0, area.w - 40.0, 22.0),
            FontKind::Body,
            None,
            pal.text_secondary,
            TextAlign::Center,
            VAlign::Center,
            false,
            true,
        );
        gfx.pop_transform_opacity(g);
        return;
    }

    if st.parsed.is_none() {
        draw_minimal_empty(gfx, st, hits, pal, area, now);
        return;
    }

    // Compact toolbar strip: [全部 | 图片 | 更多]  ...  Title · 已选 X/Y  [全选] [清空]
    let bar_h = 32.0f32;
    let bar = Rect::new(area.x, area.y, area.w, bar_h);

    let seg_w = 176.0f32;
    let filter_idx = match st.media_filter {
        MediaFilter::All => 0,
        MediaFilter::Image => 1,
        MediaFilter::More => 2,
    };
    draw_segmented_control(
        gfx,
        hits,
        pal,
        Rect::new(bar.x, bar.y, seg_w, bar_h),
        &["全部", "图片", "更多"],
        filter_idx,
        st.media_filter_indicator.value(now),
        st.hover_action.as_ref(),
        &[
            Action::MediaFilterSelect(MediaFilter::All),
            Action::MediaFilterSelect(MediaFilter::Image),
            Action::MediaFilterSelect(MediaFilter::More),
        ],
    );

    let visible_items: Vec<MediaItem> = st.visible_media_items().into_iter().cloned().collect();
    let total_vis = visible_items.len();
    let sel_cnt = st.selected_uids.len();

    let btn_clear = Rect::new(bar.right() - 48.0, bar.y, 48.0, 32.0);
    let btn_all = Rect::new(btn_clear.x - 52.0, bar.y, 48.0, 32.0);

    draw_button(
        gfx,
        hits,
        pal,
        btn_all,
        "全选",
        None,
        BtnStyle::Subtle,
        total_vis > 0,
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::SelectAllVisible,
        4.0,
    );
    draw_button(
        gfx,
        hits,
        pal,
        btn_clear,
        "清空",
        None,
        BtnStyle::Subtle,
        sel_cnt > 0,
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::ClearSelection,
        4.0,
    );

    let mid_x = bar.x + seg_w + 10.0;
    let mid_w = (btn_all.x - mid_x - 6.0).max(0.0);
    if mid_w > 60.0 {
        let title_prefix = st.parsed.as_ref().map(|c| c.title.as_str()).unwrap_or("");
        let label = format!("{title_prefix}  ·  已选 {sel_cnt}/{total_vis}");
        let raw_w = gfx
            .measure_text(&label, FontKind::Caption, None, mid_w, false)
            .0;
        let target_w = raw_w.min(mid_w);
        if !st.summary_text_w_init {
            st.summary_text_w = Tween::settled(target_w);
            st.summary_text_w_init = true;
        } else if (target_w - st.summary_text_w.to).abs() > 0.5 {
            let cur = st.summary_text_w.value(now);
            st.summary_text_w = Tween::new(cur, target_w, 0, 220, Curve::FluentEaseOut);
        }
        let cur_w = st.summary_text_w.value(now).clamp(1.0, mid_w);
        let clip_r = Rect::new(mid_x, bar.y, mid_w, bar.h);
        let draw_x = clip_r.right() - cur_w;
        let draw_w = raw_w.max(cur_w).min(mid_w);
        gfx.push_clip(clip_r);
        gfx.draw_text(
            &label,
            Rect::new(draw_x, bar.y, draw_w, bar.h),
            FontKind::Caption,
            None,
            pal.text_secondary,
            TextAlign::Left,
            VAlign::Center,
            false,
            raw_w > mid_w - 0.5,
        );
        gfx.pop_clip();
    }

    // Gallery viewport
    let vp = Rect::new(
        area.x,
        bar.bottom() + 8.0,
        area.w,
        (area.bottom() - bar.bottom() - 8.0).max(120.0),
    );
    hits.gallery_viewport = vp;

    let inner_w = vp.w - 10.0;
    let portrait_cols = if inner_w >= 820.0 {
        4
    } else if inner_w >= 540.0 {
        3
    } else {
        2
    };
    let wide_cols = if inner_w >= 520.0 { 2 } else { 1 };
    let sticker_cols = if inner_w >= 860.0 {
        7
    } else if inner_w >= 680.0 {
        6
    } else if inner_w >= 480.0 {
        5
    } else {
        4
    };

    let grid_dims = |style: CardLayoutStyle| -> (usize, f32, f32, f32) {
        match style {
            CardLayoutStyle::Portrait => {
                let g = 10.0f32;
                let w = (inner_w - g * (portrait_cols - 1) as f32) / portrait_cols as f32;
                let h = (w * 0.90).clamp(136.0, 200.0) + 46.0;
                (portrait_cols, g, w, h)
            }
            CardLayoutStyle::Wide => {
                let g = 10.0f32;
                let w = (inner_w - g * (wide_cols - 1) as f32) / wide_cols as f32;
                (wide_cols, g, w, 82.0 + 36.0)
            }
            CardLayoutStyle::Sticker => {
                let g = 8.0f32;
                let w = (inner_w - g * (sticker_cols - 1) as f32) / sticker_cols as f32;
                (sticker_cols, g, w, w + 26.0)
            }
            CardLayoutStyle::Video => {
                let g = 10.0f32;
                let w = (inner_w - g * (portrait_cols - 1) as f32) / portrait_cols as f32;
                (portrait_cols, g, w, 84.0 + 42.0)
            }
        }
    };

    // Snapshot exiting cards when filter or checkbox changed
    if st.gallery_layout_dirty && !st.prev_visible_uids.is_empty() {
        let new_set: HashSet<usize> = visible_items.iter().map(|i| i.uid).collect();
        st.exiting_cards.retain(|c| !new_set.contains(&c.item.uid));
        if let Some(ref col) = st.parsed {
            for &old_uid in &st.prev_visible_uids {
                if !new_set.contains(&old_uid) {
                    if let Some(item) = col.items.iter().find(|i| i.uid == old_uid) {
                        if let Some(anim) = st.card_pos_anims.get(&old_uid) {
                            let start_a = anim.appear.value(now).clamp(0.0, 1.0);
                            if start_a > 0.02 {
                                let (_, _, _, def_h) = grid_dims(item.style);
                                st.exiting_cards.retain(|c| c.item.uid != old_uid);
                                st.exiting_cards.push(ExitingCard {
                                    item: item.clone(),
                                    rel_x: anim.x.value(now),
                                    rel_y: anim.y.value(now) + anim.hover_dy.value(now),
                                    w: anim.w.value(now),
                                    h: if anim.h > 10.0 { anim.h } else { def_h },
                                    was_selected: st.selected_uids.contains(&old_uid),
                                    progress: Tween::new(start_a, 0.0, 0, 105, Curve::FastExit),
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    st.exiting_cards
        .retain(|c| c.progress.is_active(now) && c.progress.value(now) > 0.01);

    let is_empty_now = visible_items.is_empty();
    if st.empty_filter_was_empty != is_empty_now {
        let cur = st.empty_filter_alpha.value(now);
        st.empty_filter_was_empty = is_empty_now;
        st.empty_filter_alpha = if is_empty_now {
            Tween::new(cur, 1.0, 50, 200, Curve::FluentEaseOut)
        } else {
            Tween::new(cur, 0.0, 0, 120, Curve::FastExit)
        };
    }
    let ef_alpha = st.empty_filter_alpha.value(now).clamp(0.0, 1.0);

    if is_empty_now {
        st.prev_visible_uids.clear();
        st.gallery_layout_dirty = false;
        if st.exiting_cards.is_empty() {
            st.gallery_scroll_max = 0.0;
            st.gallery_scroll = 0.0;
        }
        gfx.push_clip(vp);
        for ec in &st.exiting_cards {
            let p = ec.progress.value(now).clamp(0.0, 1.0);
            if p <= 0.01 {
                continue;
            }
            let r = Rect::new(
                vp.x + ec.rel_x,
                vp.y + 3.0 + ec.rel_y - st.gallery_scroll,
                ec.w,
                ec.h,
            );
            if r.bottom() < vp.y - 40.0 || r.y > vp.bottom() + 40.0 {
                continue;
            }
            let g = gfx.push_transform_opacity(r, 0.0, 0.0, 1.0, 1.0, r.cx(), r.cy(), p);
            dispatch_card(
                gfx,
                st,
                hits,
                pal,
                &ec.item,
                r,
                1.0,
                if ec.was_selected { 1.0 } else { 0.0 },
                ec.was_selected,
                0.0,
                false,
                false,
                vp,
                now,
                false,
            );
            gfx.pop_transform_opacity(g);
        }
        gfx.pop_clip();
        if ef_alpha > 0.01 {
            gfx.draw_text(
                "当前筛选条件下没有资源",
                vp,
                FontKind::Body,
                None,
                with_alpha(pal.text_secondary, ef_alpha),
                TextAlign::Center,
                VAlign::Center,
                false,
                true,
            );
        }
        return;
    }

    // Build target layout across sections & natural aspect-ratio styles
    let mut targets: Vec<(&MediaItem, f32, f32, f32, f32)> =
        Vec::with_capacity(visible_items.len());
    let mut headers: Vec<SectionHeader> = Vec::new();
    let mut cursor_y = 0.0f32;
    let hdr_h = 28.0f32;

    fn place_style_run<'a, F>(
        items: &[&'a MediaItem],
        style: CardLayoutStyle,
        grid_dims: &F,
        cursor_y: &mut f32,
        targets: &mut Vec<(&'a MediaItem, f32, f32, f32, f32)>,
    ) where
        F: Fn(CardLayoutStyle) -> (usize, f32, f32, f32),
    {
        if items.is_empty() {
            return;
        }
        let (cols, gap, cw, ch) = grid_dims(style);
        for (idx, item) in items.iter().enumerate() {
            let row = idx / cols;
            let col = idx % cols;
            targets.push((
                *item,
                col as f32 * (cw + gap),
                *cursor_y + row as f32 * (ch + gap),
                cw,
                ch,
            ));
        }
        let rows = items.len().div_ceil(cols);
        *cursor_y += rows as f32 * ch + rows.saturating_sub(1) as f32 * gap;
    }

    // Primary artwork group (no header)
    let primary_items: Vec<&MediaItem> = visible_items
        .iter()
        .filter(|i| i.category.group() == MediaGroup::Image)
        .collect();
    if !primary_items.is_empty() {
        place_style_run(
            &primary_items,
            CardLayoutStyle::Portrait,
            &grid_dims,
            &mut cursor_y,
            &mut targets,
        );
    }

    // Named sections (Emoji + all More categories)
    for &cat in SECTION_ORDER {
        let cat_items: Vec<&MediaItem> = visible_items
            .iter()
            .filter(|i| i.category == cat)
            .collect();
        if cat_items.is_empty() {
            continue;
        }
        if cursor_y > 0.5 {
            cursor_y += 16.0;
        }
        let sel_in_cat = cat_items
            .iter()
            .filter(|i| st.selected_uids.contains(&i.uid))
            .count();
        headers.push(SectionHeader {
            category: cat,
            rel_y: cursor_y,
            total: cat_items.len(),
            selected: sel_in_cat,
        });
        cursor_y += hdr_h + 6.0;

        let mut first_sub = true;
        for &style in STYLE_ORDER {
            let sub: Vec<&MediaItem> = cat_items
                .iter()
                .copied()
                .filter(|i| i.style == style)
                .collect();
            if sub.is_empty() {
                continue;
            }
            if !first_sub {
                cursor_y += 10.0;
            }
            first_sub = false;
            place_style_run(&sub, style, &grid_dims, &mut cursor_y, &mut targets);
        }
    }

    let total_h = cursor_y + 12.0;
    st.gallery_scroll_max = (total_h - vp.h).max(0.0);
    st.gallery_scroll = st.gallery_scroll.clamp(0.0, st.gallery_scroll_max);

    let layout_sig = (portrait_cols << 8) | (wide_cols << 4) | sticker_cols;
    let cols_changed = st.last_gallery_cols != 0 && st.last_gallery_cols != layout_sig;
    let animate_reposition = st.gallery_layout_dirty || cols_changed;
    let had_prev_items = !st.prev_visible_uids.is_empty();
    let mut newly_added_count = 0usize;

    // Pre-update position, appear & check tweens for ALL visible cards
    let mut animated_cards: Vec<(Rect, f32, f32, f32)> = Vec::with_capacity(targets.len());
    for &(item, rel_x, rel_y, tw, th) in &targets {
        let prelim = Rect::new(
            vp.x + rel_x,
            vp.y + 3.0 + rel_y - st.gallery_scroll,
            tw,
            th,
        );

        // Viewport-based lazy loading (with 420px lookahead below viewport)
        if prelim.bottom() >= vp.y - 240.0
            && prelim.y <= vp.bottom() + 420.0
            && !item.only_video
            && !item.image_url.is_empty()
            && st.images.needs_fetch(&item.image_url)
        {
            let max_dim = match item.style {
                CardLayoutStyle::Wide => 720,
                CardLayoutStyle::Sticker => 280,
                _ => 520,
            };
            st.pending_lazy_urls.push((item.image_url.clone(), max_dim));
        }

        let card_hovered = !st.has_blocking_overlay()
            && st
                .mouse_pos
                .is_some_and(|(mx, my)| vp.contains(mx, my) && prelim.contains(mx, my));
        let is_selected = st.selected_uids.contains(&item.uid);

        let was_visible = st.prev_visible_uids.contains(&item.uid);
        let is_newly_revealed = st.gallery_layout_dirty && had_prev_items && !was_visible;

        let entry = st.card_pos_anims.entry(item.uid).or_insert_with(|| {
            CardPosAnim {
                x: Tween::settled(rel_x),
                y: Tween::settled(rel_y),
                w: Tween::settled(tw),
                h: th,
                hover_dy: Tween::settled(0.0),
                hover_t: Tween::settled(0.0),
                appear: Tween::settled(1.0),
                check_t: Tween::settled(if is_selected { 1.0 } else { 0.0 }),
                was_hovered: false,
                was_checked: is_selected,
            }
        });
        entry.h = th;

        if is_newly_revealed {
            let delay = (newly_added_count.min(12) as u64) * 16;
            newly_added_count += 1;
            entry.x = Tween::settled(rel_x);
            entry.y = Tween::settled(rel_y);
            entry.w = Tween::settled(tw);
            entry.appear = Tween::new(0.0, 1.0, delay, 240, Curve::FluentEaseOut);
        } else if animate_reposition {
            if (entry.x.to - rel_x).abs() > 0.5
                || (entry.y.to - rel_y).abs() > 0.5
                || (entry.w.to - tw).abs() > 0.5
            {
                let cx = entry.x.value(now);
                let cy = entry.y.value(now);
                let cw = entry.w.value(now);
                entry.x = Tween::new(cx, rel_x, 0, 280, Curve::FluentEaseOut);
                entry.y = Tween::new(cy, rel_y, 0, 280, Curve::FluentEaseOut);
                entry.w = Tween::new(cw, tw, 0, 280, Curve::FluentEaseOut);
            }
        } else {
            if !entry.x.is_active(now) {
                entry.x = Tween::settled(rel_x);
            } else {
                entry.x.to = rel_x;
            }
            if !entry.y.is_active(now) {
                entry.y = Tween::settled(rel_y);
            } else {
                entry.y.to = rel_y;
            }
            if !entry.w.is_active(now) {
                entry.w = Tween::settled(tw);
            } else {
                entry.w.to = tw;
            }
        }

        if entry.was_hovered != card_hovered {
            let cur_dy = entry.hover_dy.value(now);
            let cur_ht = entry.hover_t.value(now);
            entry.was_hovered = card_hovered;
            entry.hover_dy = Tween::new(
                cur_dy,
                if card_hovered { -2.0 } else { 0.0 },
                0,
                260,
                Curve::FluentEaseOut,
            );
            entry.hover_t = Tween::new(
                cur_ht,
                if card_hovered { 1.0 } else { 0.0 },
                0,
                200,
                Curve::EaseInOut,
            );
        }

        if entry.was_checked != is_selected {
            let cur = entry.check_t.value(now);
            entry.was_checked = is_selected;
            entry.check_t = Tween::new(
                cur,
                if is_selected { 1.0 } else { 0.0 },
                0,
                if is_selected { 210 } else { 140 },
                if is_selected {
                    Curve::FluentEaseOut
                } else {
                    Curve::FastExit
                },
            );
        }

        let ax = vp.x + entry.x.value(now);
        let ay = vp.y + 3.0 + entry.y.value(now) - st.gallery_scroll + entry.hover_dy.value(now);
        let aw = entry.w.value(now);
        let app = entry.appear.value(now).clamp(0.0, 1.0);
        let ct = entry.check_t.value(now).clamp(0.0, 1.0);
        let ht = entry.hover_t.value(now).clamp(0.0, 1.0);
        animated_cards.push((Rect::new(ax, ay + (1.0 - app) * 14.0, aw, th), app, ct, ht));
    }

    st.prev_visible_uids = visible_items.iter().map(|i| i.uid).collect();
    st.last_gallery_cols = layout_sig;
    st.gallery_layout_dirty = false;

    gfx.push_clip(vp);
    if ef_alpha > 0.01 {
        gfx.draw_text(
            "当前筛选条件下没有资源",
            vp,
            FontKind::Body,
            None,
            with_alpha(pal.text_secondary, ef_alpha),
            TextAlign::Center,
            VAlign::Center,
            false,
            true,
        );
    }

    // Disappearing cards (pure fade-out in place underneath gliding cards)
    for ec in &st.exiting_cards {
        let p = ec.progress.value(now).clamp(0.0, 1.0);
        if p <= 0.01 {
            continue;
        }
        let r = Rect::new(
            vp.x + ec.rel_x,
            vp.y + 3.0 + ec.rel_y - st.gallery_scroll,
            ec.w,
            ec.h,
        );
        if r.bottom() < vp.y - 40.0 || r.y > vp.bottom() + 40.0 {
            continue;
        }
        let g = gfx.push_transform_opacity(r, 0.0, 0.0, 1.0, 1.0, r.cx(), r.cy(), p);
        dispatch_card(
            gfx,
            st,
            hits,
            pal,
            &ec.item,
            r,
            1.0,
            if ec.was_selected { 1.0 } else { 0.0 },
            ec.was_selected,
            0.0,
            false,
            false,
            vp,
            now,
            false,
        );
        gfx.pop_transform_opacity(g);
    }

    // Section headers
    for hdr in &headers {
        let hy = vp.y + 3.0 + hdr.rel_y - st.gallery_scroll;
        if hy + hdr_h < vp.y - 10.0 || hy > vp.bottom() + 10.0 {
            continue;
        }
        let hdr_r = Rect::new(vp.x, hy, inner_w, hdr_h);
        let title = if hdr.selected > 0 {
            format!("{} · {}（已选 {}）", hdr.category.label(), hdr.total, hdr.selected)
        } else {
            format!("{} · {}", hdr.category.label(), hdr.total)
        };
        gfx.draw_text(
            &title,
            Rect::new(hdr_r.x + 2.0, hdr_r.y, (hdr_r.w - 76.0).max(80.0), hdr_r.h),
            FontKind::CaptionStrong,
            Some(12.5),
            pal.text_secondary,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        let all_sel = hdr.selected == hdr.total && hdr.total > 0;
        let btn_lbl = if all_sel { "取消全选" } else { "全选" };
        let bw = if all_sel { 64.0 } else { 44.0 };
        let btn_r = Rect::new(hdr_r.right() - bw, hdr_r.y + 2.0, bw, 24.0);
        if btn_r.y >= vp.y && btn_r.bottom() <= vp.bottom() {
            draw_button(
                gfx,
                hits,
                pal,
                btn_r,
                btn_lbl,
                None,
                BtnStyle::Subtle,
                true,
                st.hover_action.as_ref(),
                st.pressed_action.as_ref(),
                Action::ToggleSelectCategory(hdr.category),
                4.0,
            );
        }
    }

    // Live cards
    for (idx, &(item, _, _, _, _)) in targets.iter().enumerate() {
        let (mut r, app, ct, card_ht) = animated_cards[idx];
        let mut alpha = app;
        if st.card_enter_active {
            let elapsed = now.saturating_duration_since(st.card_enter_start).as_secs_f32();
            let delay = (idx.min(11) as f32) * 0.024;
            let p = ((elapsed - delay) / 0.24).clamp(0.0, 1.0);
            let ep = eval_curve(p, Curve::FluentEaseOut);
            alpha *= ep;
            r.y += (1.0 - ep) * 16.0;
        }
        if r.bottom() < vp.y - 40.0 || r.y > vp.bottom() + 40.0 || alpha <= 0.01 {
            continue;
        }
        let card_hovered = !st.has_blocking_overlay()
            && st
                .mouse_pos
                .is_some_and(|(mx, my)| vp.contains(mx, my) && r.contains(mx, my));
        let is_selected = st.selected_uids.contains(&item.uid);
        let is_inspected = st.inspected_uid == Some(item.uid);

        dispatch_card(
            gfx,
            st,
            hits,
            pal,
            item,
            r,
            alpha,
            ct,
            is_selected,
            card_ht,
            card_hovered,
            is_inspected,
            vp,
            now,
            true,
        );
    }
    gfx.pop_clip();

    draw_scrollbar(
        gfx,
        pal,
        vp,
        st.gallery_scroll,
        st.gallery_scroll_max,
        st.mouse_pos,
    );
}

#[allow(clippy::too_many_arguments)]
fn dispatch_card(
    gfx: &mut Gfx,
    st: &AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    item: &MediaItem,
    r: Rect,
    alpha: f32,
    ct: f32,
    is_selected: bool,
    card_ht: f32,
    card_hovered: bool,
    is_inspected: bool,
    vp: Rect,
    now: Instant,
    interactive: bool,
) {
    match item.style {
        CardLayoutStyle::Portrait => draw_portrait_card(
            gfx, st, hits, pal, item, r, alpha, ct, is_selected, card_ht, card_hovered,
            is_inspected, vp, now, interactive,
        ),
        CardLayoutStyle::Wide => draw_wide_card(
            gfx, st, hits, pal, item, r, alpha, ct, is_selected, card_ht, card_hovered,
            is_inspected, vp, now, interactive,
        ),
        CardLayoutStyle::Sticker => draw_sticker_card(
            gfx, st, hits, pal, item, r, alpha, ct, is_selected, card_ht, card_hovered,
            is_inspected, vp, now, interactive,
        ),
        CardLayoutStyle::Video => draw_video_card(
            gfx, st, hits, pal, item, r, alpha, ct, is_selected, card_ht, is_inspected, vp,
            interactive,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_card_checkbox(
    gfx: &Gfx,
    pal: &ThemePalette,
    chk_r: Rect,
    rad: f32,
    alpha: f32,
    ct: f32,
    is_selected: bool,
    bg_a: f32,
    border_a: f32,
    stroke_w: f32,
    scale_mark: f32,
) {
    let pop = if is_selected {
        1.0 + 0.14 * (std::f32::consts::PI * ct).sin()
    } else {
        1.0
    };
    let sz = chk_r.w * pop;
    let anim_chk = Rect::new(chk_r.cx() - sz * 0.5, chk_r.cy() - sz * 0.5, sz, sz);
    let unchecked_bg = with_alpha(rgba(24, 24, 24, 180), bg_a);
    let box_bg = lerp_color(unchecked_bg, pal.accent, ct);
    gfx.fill_round(anim_chk, rad * pop, with_alpha(box_bg, alpha));
    if ct < 0.99 {
        gfx.stroke_round(
            anim_chk,
            rad * pop,
            1.15,
            with_alpha(rgba(255, 255, 255, 235), alpha * border_a * (1.0 - ct)),
        );
    }
    let stroke_p = ((ct - 0.14) / 0.86).clamp(0.0, 1.0);
    if stroke_p > 0.01 {
        let cx = anim_chk.cx();
        let cy = anim_chk.cy();
        let mc = with_alpha(pal.accent_fg, alpha * stroke_p.min(0.35) / 0.35);
        let k = pop * scale_mark;
        let p0 = (cx - 4.0 * k, cy + 0.3 * k);
        let p1 = (cx - 1.1 * k, cy + 3.0 * k);
        let p2 = (cx + 4.3 * k, cy - 2.8 * k);
        let s1 = (stroke_p / 0.38).clamp(0.0, 1.0);
        let m1 = (p0.0 + (p1.0 - p0.0) * s1, p0.1 + (p1.1 - p0.1) * s1);
        gfx.draw_line_round(p0, m1, stroke_w, mc);
        if stroke_p > 0.38 {
            let s2 = ((stroke_p - 0.38) / 0.62).clamp(0.0, 1.0);
            let m2 = (p1.0 + (p2.0 - p1.0) * s2, p1.1 + (p2.1 - p1.1) * s2);
            gfx.draw_line_round(p1, m2, stroke_w, mc);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_media_pill(gfx: &mut Gfx, r: Rect, item: &MediaItem, alpha: f32) {
    if item.has_video {
        let lbl = if item.only_video { "仅视频" } else { "视频" };
        let bw = if item.only_video { 50.0 } else { 42.0 };
        let br = Rect::new(r.x + 7.0, r.y + 7.0, bw, 19.0);
        gfx.fill_round(br, 4.0, with_alpha(rgba(18, 18, 18, 195), alpha));
        gfx.draw_glyph(
            '\u{E768}',
            Rect::new(br.x + 4.0, br.y, 11.0, br.h),
            8.0,
            with_alpha(rgba(255, 255, 255, 245), alpha),
        );
        gfx.draw_text(
            lbl,
            Rect::new(br.x + 15.0, br.y, br.w - 17.0, br.h),
            FontKind::CaptionStrong,
            Some(10.0),
            with_alpha(rgba(255, 255, 255, 245), alpha),
            TextAlign::Left,
            VAlign::Center,
            false,
            false,
        );
    } else if item.is_animated {
        let br = Rect::new(r.x + 6.0, r.y + 6.0, 32.0, 17.0);
        gfx.fill_round(br, 4.0, with_alpha(rgba(18, 18, 18, 185), alpha));
        gfx.draw_text(
            "动图",
            br,
            FontKind::CaptionStrong,
            Some(9.5),
            with_alpha(rgba(255, 255, 255, 245), alpha),
            TextAlign::Center,
            VAlign::Center,
            false,
            false,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_zoom_btn(
    gfx: &mut Gfx,
    st: &AppState,
    hits: &HitRegistry,
    uid: usize,
    prev_r: Rect,
    icon_sz: f32,
    alpha: f32,
    card_ht: f32,
) {
    if card_ht <= 0.01 {
        return;
    }
    let pact = Action::CardPreview(uid);
    let pht = hits.hover_factor(st.hover_action.as_ref(), &pact);
    let p_scale = 0.88 + 0.12 * card_ht;
    let pg = gfx.push_transform_opacity(
        prev_r,
        0.0,
        0.0,
        p_scale,
        p_scale,
        prev_r.cx(),
        prev_r.cy(),
        alpha * card_ht,
    );
    gfx.fill_round(
        prev_r,
        4.5,
        rgba(18, 18, 18, (185.0 + 45.0 * pht).round() as u8),
    );
    gfx.draw_glyph('\u{E8A3}', prev_r, icon_sz, rgba(255, 255, 255, 245));
    gfx.pop_transform_opacity(pg);
}

fn draw_card_border(gfx: &Gfx, pal: &ThemePalette, r: Rect, alpha: f32, ct: f32, inspected: bool) {
    if ct > 0.01 {
        gfx.stroke_round(r, 8.0, 1.9, with_alpha(pal.accent, alpha * ct));
    } else if inspected {
        gfx.stroke_round(
            r,
            8.0,
            1.2,
            with_alpha(pal.control_strong_border, alpha * 0.65),
        );
    }
}

fn push_card_hits(
    hits: &mut HitRegistry,
    vp: Rect,
    r: Rect,
    chk_r: Rect,
    prev_r: Option<Rect>,
    uid: usize,
    card_hovered: bool,
) {
    let vis_top = r.y.max(vp.y);
    let vis_bot = r.bottom().min(vp.bottom());
    if vis_bot > vis_top + 4.0 {
        hits.push(
            Rect::new(r.x, vis_top, r.w, vis_bot - vis_top),
            Action::CardClick(uid),
        );
        if chk_r.y >= vp.y && chk_r.bottom() <= vp.bottom() {
            hits.push(chk_r.inset(-3.0), Action::CardToggleCheck(uid));
        }
        if card_hovered {
            if let Some(pr) = prev_r {
                if pr.y >= vp.y && pr.bottom() <= vp.bottom() {
                    hits.push(pr, Action::CardPreview(uid));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_portrait_card(
    gfx: &mut Gfx,
    st: &AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    item: &MediaItem,
    r: Rect,
    alpha: f32,
    ct: f32,
    is_selected: bool,
    card_ht: f32,
    card_hovered: bool,
    is_inspected: bool,
    vp: Rect,
    now: Instant,
    interactive: bool,
) {
    gfx.draw_card(r, 8.0, pal, true, alpha);
    let img_h = (r.h - 46.0).max(60.0);
    let img_rect = Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, img_h - 1.0);
    gfx.fill_round_corners(
        img_rect,
        7.0,
        7.0,
        0.0,
        0.0,
        with_alpha(pal.card_bg_secondary, alpha),
    );

    if item.only_video {
        if let Some(ref bmp) = st.no_image_bmp {
            gfx.draw_bitmap_contain_rounded(bmp, img_rect.inset(12.0), 4.0, alpha * 0.85);
        } else {
            gfx.draw_glyph('\u{E714}', img_rect, 28.0, with_alpha(pal.text_tertiary, alpha));
        }
    } else if let Some(cached) = st.images.get(&item.image_url) {
        let fade = (now
            .saturating_duration_since(cached.inserted_at)
            .as_secs_f32()
            / 0.18)
            .clamp(0.0, 1.0);
        gfx.draw_bitmap_cover_top_rounded(
            &cached.bmp,
            img_rect,
            7.0,
            alpha * eval_curve(fade, Curve::FluentEaseOut),
        );
    } else if st.images.is_failed(&item.image_url) {
        gfx.draw_glyph(
            '\u{EB9F}',
            img_rect,
            24.0,
            with_alpha(pal.text_tertiary, alpha * 0.6),
        );
    } else {
        gfx.draw_progress_ring(
            img_rect.cx(),
            img_rect.cy(),
            10.0,
            2.0,
            progress_ring_elapsed(now),
            with_alpha(pal.accent, alpha * 0.75),
        );
    }

    draw_media_pill(gfx, r, item, alpha);
    let chk_r = Rect::new(r.right() - 28.0, r.y + 7.0, 21.0, 21.0);
    draw_card_checkbox(
        gfx,
        pal,
        chk_r,
        5.0,
        alpha,
        ct,
        is_selected,
        0.50 + 0.38 * card_ht,
        0.55 + 0.45 * card_ht,
        1.85,
        1.0,
    );

    let prev_r = Rect::new(r.right() - 32.0, img_rect.bottom() - 30.0, 25.0, 25.0);
    if !item.only_video {
        draw_zoom_btn(gfx, st, hits, item.uid, prev_r, 11.5, alpha, card_ht);
    }

    let fx = r.x + 9.0;
    let fw = (r.w - 18.0).max(20.0);
    gfx.draw_text(
        &item.name,
        Rect::new(fx, img_rect.bottom() + 4.0, fw, 19.0),
        FontKind::BodyStrong,
        Some(12.5),
        with_alpha(pal.text_primary, alpha),
        TextAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    let dim_str = if item.width > 0 && item.height > 0 {
        format!("{} × {}", item.width, item.height)
    } else {
        item.category.label().to_string()
    };
    gfx.draw_text(
        &dim_str,
        Rect::new(fx, img_rect.bottom() + 24.0, fw, 16.0),
        FontKind::Caption,
        Some(11.0),
        with_alpha(pal.text_secondary, alpha),
        TextAlign::Left,
        VAlign::Center,
        false,
        true,
    );

    draw_card_border(gfx, pal, r, alpha, ct, is_inspected);
    if interactive {
        push_card_hits(
            hits,
            vp,
            r,
            chk_r,
            if !item.only_video { Some(prev_r) } else { None },
            item.uid,
            card_hovered,
        );
    }
}

/// Wide banner / strip card (comment bg, fan card, head_bg, tail_bg, loading sprite sheet)
#[allow(clippy::too_many_arguments)]
fn draw_wide_card(
    gfx: &mut Gfx,
    st: &AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    item: &MediaItem,
    r: Rect,
    alpha: f32,
    ct: f32,
    is_selected: bool,
    card_ht: f32,
    card_hovered: bool,
    is_inspected: bool,
    vp: Rect,
    now: Instant,
    interactive: bool,
) {
    gfx.draw_card(r, 8.0, pal, true, alpha);
    let img_h = (r.h - 36.0).max(48.0);
    let img_rect = Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, img_h - 1.0);
    gfx.fill_round_corners(
        img_rect,
        7.0,
        7.0,
        0.0,
        0.0,
        with_alpha(pal.card_bg_secondary, alpha * (0.82 + 0.18 * card_ht)),
    );

    if let Some(cached) = st.images.get(&item.image_url) {
        let fade = (now
            .saturating_duration_since(cached.inserted_at)
            .as_secs_f32()
            / 0.18)
            .clamp(0.0, 1.0);
        gfx.draw_bitmap_contain_rounded(
            &cached.bmp,
            img_rect.inset(8.0),
            4.0,
            alpha * eval_curve(fade, Curve::FluentEaseOut),
        );
    } else if st.images.is_failed(&item.image_url) {
        gfx.draw_glyph(
            '\u{EB9F}',
            img_rect,
            20.0,
            with_alpha(pal.text_tertiary, alpha * 0.6),
        );
    } else {
        gfx.draw_progress_ring(
            img_rect.cx(),
            img_rect.cy(),
            9.0,
            1.8,
            progress_ring_elapsed(now),
            with_alpha(pal.accent, alpha * 0.72),
        );
    }

    draw_media_pill(gfx, r, item, alpha);
    let chk_r = Rect::new(r.right() - 26.0, r.y + 6.0, 20.0, 20.0);
    draw_card_checkbox(
        gfx,
        pal,
        chk_r,
        5.0,
        alpha,
        ct,
        is_selected,
        0.48 + 0.40 * card_ht,
        0.55 + 0.45 * card_ht,
        1.75,
        0.95,
    );

    let prev_r = Rect::new(r.right() - 28.0, img_rect.bottom() - 26.0, 22.0, 22.0);
    draw_zoom_btn(gfx, st, hits, item.uid, prev_r, 10.5, alpha, card_ht);

    // Compact single-row footer: name on left, dimensions on right
    let fy = img_rect.bottom() + 1.0;
    let fh = (r.bottom() - fy - 1.0).max(20.0);
    let dim_str = if item.width > 0 && item.height > 0 {
        format!("{}×{}", item.width, item.height)
    } else {
        String::new()
    };
    let dw = if dim_str.is_empty() {
        0.0
    } else {
        gfx.measure_text(&dim_str, FontKind::Caption, Some(10.5), 90.0, false)
            .0
            .ceil()
            + 8.0
    };
    gfx.draw_text(
        &item.name,
        Rect::new(r.x + 10.0, fy, (r.w - 20.0 - dw).max(40.0), fh),
        FontKind::BodyStrong,
        Some(12.0),
        with_alpha(pal.text_primary, alpha),
        TextAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    if !dim_str.is_empty() {
        gfx.draw_text(
            &dim_str,
            Rect::new(r.right() - 10.0 - dw, fy, dw, fh),
            FontKind::Caption,
            Some(10.5),
            with_alpha(pal.text_secondary, alpha),
            TextAlign::Right,
            VAlign::Center,
            false,
            false,
        );
    }

    draw_card_border(gfx, pal, r, alpha, ct, is_inspected);
    if interactive {
        push_card_hits(hits, vp, r, chk_r, Some(prev_r), item.uid, card_hovered);
    }
}

/// Compact square sticker / icon card (emoji, pendant, loading webp, play_icon, thumbup, tail_icon)
#[allow(clippy::too_many_arguments)]
fn draw_sticker_card(
    gfx: &mut Gfx,
    st: &AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    item: &MediaItem,
    r: Rect,
    alpha: f32,
    ct: f32,
    is_selected: bool,
    card_ht: f32,
    card_hovered: bool,
    is_inspected: bool,
    vp: Rect,
    now: Instant,
    interactive: bool,
) {
    gfx.draw_card(r, 8.0, pal, true, alpha);
    let img_h = (r.h - 26.0).max(40.0);
    let img_rect = Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, img_h - 1.0);
    gfx.fill_round_corners(
        img_rect,
        7.0,
        7.0,
        0.0,
        0.0,
        with_alpha(pal.card_bg_secondary, alpha * (0.72 + 0.28 * card_ht)),
    );

    if let Some(cached) = st.images.get(&item.image_url) {
        let fade = (now
            .saturating_duration_since(cached.inserted_at)
            .as_secs_f32()
            / 0.18)
            .clamp(0.0, 1.0);
        gfx.draw_bitmap_contain_rounded(
            &cached.bmp,
            img_rect.inset(8.0),
            4.0,
            alpha * eval_curve(fade, Curve::FluentEaseOut),
        );
    } else if st.images.is_failed(&item.image_url) {
        gfx.draw_glyph(
            '\u{EB9F}',
            img_rect,
            18.0,
            with_alpha(pal.text_tertiary, alpha * 0.6),
        );
    } else {
        gfx.draw_progress_ring(
            img_rect.cx(),
            img_rect.cy(),
            8.0,
            1.6,
            progress_ring_elapsed(now),
            with_alpha(pal.accent, alpha * 0.7),
        );
    }

    draw_media_pill(gfx, r, item, alpha);

    let chk_r = Rect::new(r.right() - 23.0, r.y + 5.0, 18.0, 18.0);
    if card_ht.max(ct) > 0.01 {
        draw_card_checkbox(
            gfx,
            pal,
            chk_r,
            4.5,
            alpha,
            ct,
            is_selected,
            0.78 * card_ht,
            0.85 * card_ht,
            1.65,
            0.85,
        );
    }

    let prev_r = Rect::new(r.right() - 25.0, img_rect.bottom() - 24.0, 20.0, 20.0);
    draw_zoom_btn(gfx, st, hits, item.uid, prev_r, 9.5, alpha, card_ht);

    gfx.draw_text(
        &item.name,
        Rect::new(r.x + 5.0, img_rect.bottom() + 2.0, (r.w - 10.0).max(16.0), 22.0),
        FontKind::Caption,
        Some(11.5),
        with_alpha(pal.text_primary, alpha),
        TextAlign::Center,
        VAlign::Center,
        false,
        true,
    );

    draw_card_border(gfx, pal, r, alpha, ct, is_inspected);
    if interactive {
        push_card_hits(hits, vp, r, chk_r, Some(prev_r), item.uid, card_hovered);
    }
}

/// Pure video tile (draw animations / video-only assets)
#[allow(clippy::too_many_arguments)]
fn draw_video_card(
    gfx: &mut Gfx,
    _st: &AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    item: &MediaItem,
    r: Rect,
    alpha: f32,
    ct: f32,
    is_selected: bool,
    card_ht: f32,
    is_inspected: bool,
    vp: Rect,
    interactive: bool,
) {
    gfx.draw_card(r, 8.0, pal, true, alpha);
    let img_h = (r.h - 42.0).max(48.0);
    let img_rect = Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, img_h - 1.0);
    let tile_bg = if pal.is_dark {
        rgba(18, 22, 28, 210)
    } else {
        rgba(232, 238, 246, 220)
    };
    gfx.fill_round_corners(img_rect, 7.0, 7.0, 0.0, 0.0, with_alpha(tile_bg, alpha));

    gfx.fill_circle(
        img_rect.cx(),
        img_rect.cy(),
        18.0 + 1.5 * card_ht,
        with_alpha(pal.accent, alpha * (0.18 + 0.14 * card_ht)),
    );
    gfx.draw_glyph(
        '\u{E768}',
        Rect::new(img_rect.cx() - 8.0, img_rect.cy() - 9.0, 18.0, 18.0),
        14.0,
        with_alpha(pal.accent_text, alpha),
    );

    let br = Rect::new(r.x + 7.0, r.y + 7.0, 36.0, 18.0);
    gfx.fill_round(br, 4.0, with_alpha(rgba(18, 18, 18, 195), alpha));
    gfx.draw_text(
        "MP4",
        br,
        FontKind::CaptionStrong,
        Some(9.5),
        with_alpha(rgba(255, 255, 255, 245), alpha),
        TextAlign::Center,
        VAlign::Center,
        false,
        false,
    );

    let chk_r = Rect::new(r.right() - 26.0, r.y + 6.0, 20.0, 20.0);
    draw_card_checkbox(
        gfx,
        pal,
        chk_r,
        5.0,
        alpha,
        ct,
        is_selected,
        0.50 + 0.38 * card_ht,
        0.55 + 0.45 * card_ht,
        1.75,
        0.95,
    );

    gfx.draw_text(
        &item.name,
        Rect::new(r.x + 9.0, img_rect.bottom() + 4.0, (r.w - 18.0).max(20.0), 18.0),
        FontKind::BodyStrong,
        Some(12.0),
        with_alpha(pal.text_primary, alpha),
        TextAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    gfx.draw_text(
        item.category.label(),
        Rect::new(r.x + 9.0, img_rect.bottom() + 22.0, (r.w - 18.0).max(20.0), 15.0),
        FontKind::Caption,
        Some(10.5),
        with_alpha(pal.text_secondary, alpha),
        TextAlign::Left,
        VAlign::Center,
        false,
        true,
    );

    draw_card_border(gfx, pal, r, alpha, ct, is_inspected);
    if interactive {
        push_card_hits(hits, vp, r, chk_r, None, item.uid, false);
    }
}

fn draw_minimal_empty(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    area: Rect,
    now: Instant,
) {
    st.gallery_scroll_max = 0.0;
    st.gallery_scroll = 0.0;

    let shot_w = (area.w - 72.0).clamp(220.0, 330.0);
    let shot_h = (shot_w * (834.0 / 1199.0)).min((area.h - 178.0).max(120.0));
    let block_h = 26.0 + 8.0 + 22.0 + 18.0 + shot_h + 22.0 + 34.0;
    let top = area.y + ((area.h - block_h) * 0.5).max(16.0);

    gfx.draw_text(
        "搜索收藏集 / 个性装扮，或选择分享二维码",
        Rect::new(area.x + 20.0, top, area.w - 40.0, 26.0),
        FontKind::Subtitle,
        Some(16.5),
        pal.text_primary,
        TextAlign::Center,
        VAlign::Center,
        false,
        true,
    );
    gfx.draw_text(
        "支持直接拖入二维码图片或按 Ctrl+V 粘贴截图与链接",
        Rect::new(area.x + 20.0, top + 30.0, area.w - 40.0, 22.0),
        FontKind::Caption,
        Some(12.5),
        pal.text_secondary,
        TextAlign::Center,
        VAlign::Center,
        false,
        true,
    );

    let shot_r = Rect::new(area.cx() - shot_w * 0.5, top + 66.0, shot_w, shot_h);
    if let Some(ref bmp) = st.help_screenshot {
        gfx.draw_bitmap_cover_rounded(bmp, shot_r, 8.0, 1.0);

        // One-shot lively entrance arrow + pulse ring pointing at "保存至本地" icon
        let sz = unsafe { bmp.GetSize() };
        if sz.width > 1.0 && sz.height > 1.0 {
            let scale = (shot_r.w / sz.width).max(shot_r.h / sz.height);
            let ox = shot_r.x + (shot_r.w - sz.width * scale) * 0.5;
            let oy = shot_r.y + (shot_r.h - sz.height * scale) * 0.5;
            let icon_cx = ox + sz.width * 0.1168 * scale;
            let icon_cy = oy + sz.height * 0.4808 * scale;
            let icon_r = sz.width * 0.0580 * scale;

            let start = *st.empty_arrow_start.get_or_insert(now);
            let elapsed = now.saturating_duration_since(start).as_secs_f32();
            // 0.18s subtle delay after window reveal; total animation ends at 1.65s
            let t = (elapsed - 0.18).max(0.0);
            let arrow_alpha = (t / 0.24).clamp(0.0, 1.0);
            let travel = if t < 0.42 {
                // Glide in & tap toward the save button
                let u = crate::ui::anim::cubic_bezier_y(0.22, 1.0, 0.36, 1.0, t / 0.42);
                -18.0 + 21.5 * u // -18.0 -> +3.5
            } else if t < 0.88 {
                // Soft elastic settle back to crisp resting point (0.0)
                let u = crate::ui::anim::cubic_bezier_y(0.35, 0.0, 0.25, 1.0, (t - 0.42) / 0.46);
                3.5 * (1.0 - u)
            } else {
                0.0
            };

            gfx.push_clip(shot_r.inset(1.0));

            // One-shot subtle pulse ring triggered as the arrow taps the save icon
            let rt = (t - 0.32) / 0.90;
            if (0.0..1.0).contains(&rt) {
                let ease_r = 1.0 - (1.0 - rt).powi(3);
                let ring_r = icon_r + 1.5 + ease_r * 12.0;
                let ring_a = (1.0 - rt).powi(2) * 0.85;
                let ring_rect = Rect::new(
                    icon_cx - ring_r,
                    icon_cy - ring_r,
                    ring_r * 2.0,
                    ring_r * 2.0,
                );
                gfx.stroke_round(
                    ring_rect,
                    ring_r,
                    1.8,
                    with_alpha(rgba(0x70, 0xD3, 0xFF, 0xFF), ring_a),
                );
            }

            if arrow_alpha > 0.01 {
                // Sleek diagonal vector arrow (top-right -> bottom-left toward save icon)
                let ux = -0.7071f32;
                let uy = 0.7071f32;
                let base_dist = icon_r + 6.5;
                let tip_x = icon_cx - ux * (base_dist - travel);
                let tip_y = icon_cy - uy * (base_dist - travel);
                let shaft_len = (shot_r.w * 0.105).clamp(24.0, 34.0);
                let tail_x = tip_x - ux * shaft_len;
                let tail_y = tip_y - uy * shaft_len;

                let wing = (shot_r.w * 0.036).clamp(9.0, 12.5);
                let cos_a = 0.7431f32; // ~42 deg
                let sin_a = 0.6691f32;
                let bx = -ux;
                let by = -uy;
                let w1 = (
                    tip_x + (bx * cos_a - by * sin_a) * wing,
                    tip_y + (bx * sin_a + by * cos_a) * wing,
                );
                let w2 = (
                    tip_x + (bx * cos_a + by * sin_a) * wing,
                    tip_y + (-bx * sin_a + by * cos_a) * wing,
                );

                let stroke_w = (shot_r.w * 0.016).clamp(4.0, 5.4);
                let shadow_c = with_alpha(rgba(0x00, 0x00, 0x00, 0x9A), arrow_alpha);
                let arrow_c = with_alpha(rgba(0xFF, 0xFF, 0xFF, 0xF5), arrow_alpha);
                let sd = 2.0f32;

                gfx.draw_line_round((tail_x, tail_y + sd), (tip_x, tip_y + sd), stroke_w + 1.2, shadow_c);
                gfx.draw_line_round((tip_x, tip_y + sd), (w1.0, w1.1 + sd), stroke_w + 1.2, shadow_c);
                gfx.draw_line_round((tip_x, tip_y + sd), (w2.0, w2.1 + sd), stroke_w + 1.2, shadow_c);

                gfx.draw_line_round((tail_x, tail_y), (tip_x, tip_y), stroke_w, arrow_c);
                gfx.draw_line_round((tip_x, tip_y), w1, stroke_w, arrow_c);
                gfx.draw_line_round((tip_x, tip_y), w2, stroke_w, arrow_c);
            }

            gfx.pop_clip();
        }

        gfx.stroke_round(shot_r, 8.0, 1.0, pal.card_border);
    }

    let btn_y = shot_r.bottom() + 20.0;
    let bw = 122.0f32;
    let bgap = 12.0f32;
    let start_x = area.cx() - bw - bgap * 0.5;

    draw_button(
        gfx,
        hits,
        pal,
        Rect::new(start_x, btn_y, bw, 34.0),
        "站内搜索",
        Some('\u{E721}'),
        BtnStyle::Accent,
        true,
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::OpenSearchModal,
        4.0,
    );
    draw_button(
        gfx,
        hits,
        pal,
        Rect::new(start_x + bw + bgap, btn_y, bw, 34.0),
        "选择二维码",
        Some('\u{ED14}'),
        BtnStyle::Standard,
        true,
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::PickQrFile,
        4.0,
    );

    if let Some(ref err) = st.parse_error {
        let er = Rect::new(area.x + 24.0, area.bottom() - 44.0, area.w - 48.0, 30.0);
        gfx.fill_round(er, 6.0, pal.danger_bg);
        gfx.draw_text(
            err,
            er.inset(6.0),
            FontKind::CaptionStrong,
            None,
            pal.danger_fg,
            TextAlign::Center,
            VAlign::Center,
            false,
            true,
        );
    }
}

fn draw_right_sidebar(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    edit_host: &mut NativeEditHost,
    pal: &ThemePalette,
    area: Rect,
    now: Instant,
) {
    let gap = 10.0f32;

    // Card 1: Compact Inspector + Save Path + Options + Download Button
    let top_h = 246.0f32;
    let top_r = Rect::new(area.x, area.y, area.w, top_h);
    gfx.draw_card(top_r, 8.0, pal, true, 1.0);

    let ix = top_r.x + 12.0;
    let iw = top_r.w - 24.0;
    let inspected = st.inspected_uid.and_then(|uid| {
        st.parsed
            .as_ref()
            .and_then(|c| c.items.iter().find(|i| i.uid == uid))
    });

    if let Some(item) = inspected {
        gfx.draw_text(
            &item.name,
            Rect::new(ix, top_r.y + 10.0, iw, 22.0),
            FontKind::BodyStrong,
            Some(14.5),
            pal.text_primary,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        let type_lbl = item.type_label();
        let tw = (gfx
            .measure_text(type_lbl, FontKind::CaptionStrong, None, 90.0, false)
            .0
            + 12.0)
            .max(46.0);
        let (tbg, tfg) = if item.has_video || item.is_animated {
            (
                with_alpha(pal.accent, if pal.is_dark { 0.22 } else { 0.14 }),
                pal.accent_text,
            )
        } else {
            (pal.card_bg_secondary, pal.text_secondary)
        };
        draw_badge(
            gfx,
            Rect::new(ix, top_r.y + 36.0, tw, 19.0),
            type_lbl,
            tbg,
            tfg,
            4.0,
        );
        let dim = if item.width > 0 && item.height > 0 {
            format!("{} × {} px", item.width, item.height)
        } else {
            item.category.label().to_string()
        };
        gfx.draw_text(
            &dim,
            Rect::new(ix + tw + 8.0, top_r.y + 36.0, (iw - tw - 8.0).max(40.0), 19.0),
            FontKind::Caption,
            Some(11.5),
            pal.text_secondary,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
    } else {
        gfx.draw_text(
            "选择图片后显示信息",
            Rect::new(ix, top_r.y + 12.0, iw, 22.0),
            FontKind::BodyStrong,
            Some(14.0),
            pal.text_primary,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        gfx.draw_text(
            "宽 / 高 · 图片与视频类型",
            Rect::new(ix, top_r.y + 35.0, iw, 18.0),
            FontKind::Caption,
            Some(11.5),
            pal.text_tertiary,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
    }

    gfx.draw_line(
        (ix, top_r.y + 66.0),
        (top_r.right() - 12.0, top_r.y + 66.0),
        1.0,
        pal.divider,
        false,
    );

    gfx.draw_text(
        "保存目录",
        Rect::new(ix, top_r.y + 74.0, iw, 18.0),
        FontKind::CaptionStrong,
        None,
        pal.text_secondary,
        TextAlign::Left,
        VAlign::Center,
        false,
        false,
    );
    let pick_dir_r = Rect::new(top_r.right() - 12.0 - 32.0, top_r.y + 96.0, 32.0, 30.0);
    let path_r = Rect::new(ix, top_r.y + 96.0, (pick_dir_r.x - 6.0 - ix).max(60.0), 30.0);
    draw_text_box(
        gfx,
        hits,
        pal,
        edit_host,
        InputId::SavePath,
        path_r,
        &st.save_dir_text,
        "选择保存文件夹...",
        None,
        None,
        st.hover_action.as_ref(),
    );
    draw_button(
        gfx,
        hits,
        pal,
        pick_dir_r,
        "",
        Some('\u{E838}'),
        BtnStyle::Standard,
        true,
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::PickSaveDir,
        4.0,
    );

    let has_video = st.selected_has_any_video();
    let dl_vid_checked = st.download_video && has_video;
    let dl_vid_ct = st.checkbox_anim_value(CheckId::DownloadVideo, dl_vid_checked, now);
    draw_checkbox(
        gfx,
        hits,
        pal,
        Rect::new(ix, top_r.y + 136.0, iw, 26.0),
        dl_vid_checked,
        dl_vid_ct,
        has_video,
        "下载对应视频",
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::ToggleDownloadVideo,
    );
    let more_ct = st.checkbox_anim_value(CheckId::DisplayMore, st.display_more_resources, now);
    draw_checkbox(
        gfx,
        hits,
        pal,
        Rect::new(ix, top_r.y + 166.0, iw, 26.0),
        st.display_more_resources,
        more_ct,
        true,
        "显示更多类型资源",
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::ToggleDisplayMore,
    );

    let btn_r = Rect::new(ix, top_r.bottom() - 44.0, iw, 32.0);
    if st.downloading_batch {
        draw_button(
            gfx,
            hits,
            pal,
            btn_r,
            "取消下载",
            Some('\u{E711}'),
            BtnStyle::Danger,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::CancelDownload,
            4.0,
        );
    } else {
        let sel_n = st.selected_uids.len();
        let dl_lbl = if sel_n > 0 {
            format!("下载 ({sel_n})")
        } else {
            "下载".to_string()
        };
        draw_button(
            gfx,
            hits,
            pal,
            btn_r,
            &dl_lbl,
            Some('\u{E896}'),
            BtnStyle::Accent,
            sel_n > 0,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::StartDownload,
            4.0,
        );
    }

    // Card 2: Download Progress Queue (shows file extensions)
    let prog_y = top_r.bottom() + gap;
    let prog_h = (area.bottom() - prog_y).max(100.0);
    let prog_r = Rect::new(area.x, prog_y, area.w, prog_h);
    gfx.draw_card(prog_r, 8.0, pal, true, 1.0);

    let completed_n = st
        .download_tasks
        .iter()
        .filter(|t| t.status == DownloadStatus::Completed)
        .count();
    let total_n = st.download_tasks.len();
    let hdr_txt = if total_n > 0 {
        format!("下载进度 ({completed_n}/{total_n})")
    } else {
        "下载进度".to_string()
    };
    gfx.draw_text(
        &hdr_txt,
        Rect::new(prog_r.x + 12.0, prog_r.y + 9.0, prog_r.w - 72.0, 22.0),
        FontKind::BodyStrong,
        Some(13.5),
        pal.text_primary,
        TextAlign::Left,
        VAlign::Center,
        false,
        true,
    );

    let has_clearable = st.download_tasks.iter().any(|t| {
        matches!(
            t.status,
            DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Cancelled
        )
    });
    if has_clearable {
        draw_button(
            gfx,
            hits,
            pal,
            Rect::new(prog_r.right() - 12.0 - 46.0, prog_r.y + 8.0, 46.0, 24.0),
            "清理",
            None,
            BtnStyle::Subtle,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::DownloadClearFinished,
            4.0,
        );
    }

    let list_vp = Rect::new(
        prog_r.x + 6.0,
        prog_r.y + 36.0,
        prog_r.w - 12.0,
        (prog_r.h - 42.0).max(40.0),
    );
    hits.inspector_dl_viewport = list_vp;

    if st.download_tasks.is_empty() {
        st.inspector_dl_scroll_max = 0.0;
        st.inspector_dl_scroll = 0.0;
        gfx.draw_text(
            "暂无下载任务",
            list_vp,
            FontKind::Caption,
            None,
            pal.text_tertiary,
            TextAlign::Center,
            VAlign::Center,
            false,
            false,
        );
        return;
    }

    let row_h = 44.0f32;
    let total_h = st.download_tasks.len() as f32 * row_h + 4.0;
    st.inspector_dl_scroll_max = (total_h - list_vp.h).max(0.0);
    st.inspector_dl_scroll = st
        .inspector_dl_scroll
        .clamp(0.0, st.inspector_dl_scroll_max);

    let elapsed = progress_ring_elapsed(now);
    gfx.push_clip(list_vp);
    let mut ry = list_vp.y - st.inspector_dl_scroll;
    for task in st.download_tasks.iter().rev() {
        if ry + row_h >= list_vp.y && ry <= list_vp.bottom() {
            let row = Rect::new(list_vp.x + 6.0, ry, list_vp.w - 14.0, row_h - 4.0);
            let has_inline_btn = matches!(
                task.status,
                DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Cancelled
            );
            let act_w = if has_inline_btn { 24.0f32 } else { 0.0 };

            let status_txt = match task.status {
                DownloadStatus::Queued => "等待".to_string(),
                DownloadStatus::Downloading => {
                    let pct = (task.display_progress * 100.0).round() as u32;
                    let spd = format_speed(task.speed_bps);
                    if spd.is_empty() {
                        format!("{pct}%")
                    } else {
                        format!("{pct}% · {spd}")
                    }
                }
                DownloadStatus::Completed => "完成".to_string(),
                DownloadStatus::Failed => "失败".to_string(),
                DownloadStatus::Cancelled => "取消".to_string(),
            };
            let status_col = match task.status {
                DownloadStatus::Completed => pal.success_fg,
                DownloadStatus::Failed => pal.danger_fg,
                DownloadStatus::Downloading => pal.accent_text,
                _ => pal.text_tertiary,
            };
            let sw = gfx
                .measure_text(&status_txt, FontKind::Caption, Some(11.0), 100.0, false)
                .0
                .ceil();
            let text_right = row.right() - act_w;
            gfx.draw_text(
                &task.display_name,
                Rect::new(row.x, row.y + 2.0, (text_right - sw - 6.0 - row.x).max(36.0), 18.0),
                FontKind::CaptionStrong,
                Some(12.0),
                pal.text_primary,
                TextAlign::Left,
                VAlign::Center,
                false,
                true,
            );
            gfx.draw_text(
                &status_txt,
                Rect::new(text_right - sw - 2.0, row.y + 2.0, sw + 2.0, 18.0),
                FontKind::Caption,
                Some(11.0),
                status_col,
                TextAlign::Right,
                VAlign::Center,
                false,
                false,
            );
            let bar_col = match task.status {
                DownloadStatus::Completed => Some(pal.success_fg),
                DownloadStatus::Failed => Some(pal.danger_fg),
                _ => Some(pal.accent),
            };
            let prog = match task.status {
                DownloadStatus::Downloading if task.total.is_none() => None,
                _ => Some(task.display_progress),
            };
            draw_progress_bar(
                gfx,
                pal,
                Rect::new(row.x, row.y + 24.0, (text_right - row.x - 2.0).max(20.0), 8.0),
                prog,
                bar_col,
                elapsed,
            );

            if has_inline_btn && row.y >= list_vp.y - 2.0 && row.bottom() <= list_vp.bottom() + 2.0
            {
                let (glyph, act) = if task.status == DownloadStatus::Completed {
                    ('\u{E8A7}', Action::DownloadOpenFile(task.id))
                } else {
                    ('\u{E72C}', Action::DownloadRetryTask(task.id))
                };
                draw_button(
                    gfx,
                    hits,
                    pal,
                    Rect::new(row.right() - 21.0, row.y + 6.0, 21.0, 21.0),
                    "",
                    Some(glyph),
                    BtnStyle::Subtle,
                    true,
                    st.hover_action.as_ref(),
                    st.pressed_action.as_ref(),
                    act,
                    4.0,
                );
            }
        }
        ry += row_h;
    }
    gfx.pop_clip();
    draw_scrollbar(
        gfx,
        pal,
        list_vp,
        st.inspector_dl_scroll,
        st.inspector_dl_scroll_max,
        st.mouse_pos,
    );
}
