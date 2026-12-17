use crate::bili::api::MediaItem;
use crate::bili::downloader::DownloadStatus;
use crate::core::format_speed;
use crate::ui::anim::{eval_curve, Curve, Tween};
use crate::ui::gfx::{progress_ring_elapsed, FontKind, Gfx, Rect, TextAlign, VAlign};
use crate::ui::state::{Action, AppState, CardPosAnim, CheckId, ExitingCard, HitRegistry, MediaFilter};
use crate::ui::text_input::{InputId, NativeEditHost};
use crate::ui::theme::{lerp_color, rgba, with_alpha, ThemePalette};
use crate::ui::widgets::{
    draw_badge, draw_button, draw_checkbox, draw_progress_bar, draw_scrollbar,
    draw_segmented_control, draw_text_box, BtnStyle,
};
use std::time::Instant;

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
    let url_r = Rect::new(url_x, y + 1.0, url_w, bar_h - 2.0);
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
        draw_minimal_empty(gfx, st, hits, pal, area);
        return;
    }

    // Compact single toolbar strip above gallery
    let bar_h = 32.0f32;
    let bar = Rect::new(area.x, area.y, area.w, bar_h);

    let seg_w = 176.0f32;
    let filter_idx = match st.media_filter {
        MediaFilter::All => 0,
        MediaFilter::WithVideo => 1,
        MediaFilter::ImageOnly => 2,
    };
    draw_segmented_control(
        gfx,
        hits,
        pal,
        Rect::new(bar.x, bar.y, seg_w, bar_h),
        &["全部", "含视频", "仅图片"],
        filter_idx,
        st.media_filter_indicator.value(now),
        st.hover_action.as_ref(),
        &[
            Action::MediaFilterSelect(MediaFilter::All),
            Action::MediaFilterSelect(MediaFilter::WithVideo),
            Action::MediaFilterSelect(MediaFilter::ImageOnly),
        ],
    );

    let visible_items: Vec<MediaItem> = st.visible_media_items().into_iter().cloned().collect();
    let total_vis = visible_items.len();
    let sel_cnt = st.selected_uids.len();

    let btn_clear = Rect::new(bar.right() - 46.0, bar.y + 1.0, 46.0, 30.0);
    let btn_all = Rect::new(btn_clear.x - 50.0, bar.y + 1.0, 46.0, 30.0);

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

    // Collection title + selection count in middle
    let mid_x = bar.x + seg_w + 10.0;
    let mid_w = (btn_all.x - mid_x - 6.0).max(0.0);
    if mid_w > 60.0 {
        let title_prefix = st
            .parsed
            .as_ref()
            .map(|c| c.title.as_str())
            .unwrap_or("");
        let label = format!("{title_prefix}  ·  已选 {sel_cnt}/{total_vis}");
        gfx.draw_text(
            &label,
            Rect::new(mid_x, bar.y, mid_w, bar.h),
            FontKind::Caption,
            None,
            pal.text_secondary,
            TextAlign::Right,
            VAlign::Center,
            false,
            true,
        );
    }

    // Gallery Grid Viewport
    let vp = Rect::new(
        area.x,
        bar.bottom() + 8.0,
        area.w,
        (area.bottom() - bar.bottom() - 8.0).max(120.0),
    );
    hits.gallery_viewport = vp;

    let inner_w = vp.w - 10.0;
    let cols = if inner_w >= 820.0 {
        4
    } else if inner_w >= 540.0 {
        3
    } else {
        2
    };
    let cgap = 10.0f32;
    let card_w = (inner_w - cgap * (cols - 1) as f32) / cols as f32;
    let img_h = (card_w * 0.90).clamp(136.0, 200.0);
    let foot_h = 46.0f32;
    let card_h = img_h + foot_h;

    // When filter or emoji toggle changed, snapshot any previously visible cards that disappeared
    if st.gallery_layout_dirty && !st.prev_visible_uids.is_empty() {
        let new_set: std::collections::HashSet<usize> =
            visible_items.iter().map(|i| i.uid).collect();
        // Cancel exit for any card that just re-appeared
        st.exiting_cards.retain(|c| !new_set.contains(&c.item.uid));
        if let Some(ref col) = st.parsed {
            for &old_uid in &st.prev_visible_uids {
                if !new_set.contains(&old_uid) {
                    if let Some(item) = col.items.iter().find(|i| i.uid == old_uid) {
                        if let Some(anim) = st.card_pos_anims.get(&old_uid) {
                            let start_a = anim.appear.value(now).clamp(0.0, 1.0);
                            if start_a > 0.02 {
                                st.exiting_cards.retain(|c| c.item.uid != old_uid);
                                st.exiting_cards.push(ExitingCard {
                                    item: item.clone(),
                                    rel_x: anim.x.value(now),
                                    rel_y: anim.y.value(now) + anim.hover_dy.value(now),
                                    w: anim.w.value(now),
                                    h: card_h,
                                    was_selected: st.selected_uids.contains(&old_uid),
                                    progress: Tween::new(start_a, 0.0, 0, 190, Curve::FastExit),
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

    if visible_items.is_empty() {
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
            draw_media_card(
                gfx,
                st,
                hits,
                pal,
                &ec.item,
                r,
                ec.h - foot_h,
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
        gfx.draw_text(
            "当前筛选条件下没有资源",
            vp,
            FontKind::Body,
            None,
            pal.text_secondary,
            TextAlign::Center,
            VAlign::Center,
            false,
            true,
        );
        return;
    }

    let rows = total_vis.div_ceil(cols);
    let total_h = rows as f32 * (card_h + cgap) + 6.0;
    st.gallery_scroll_max = (total_h - vp.h).max(0.0);
    st.gallery_scroll = st.gallery_scroll.clamp(0.0, st.gallery_scroll_max);

    let cols_changed = st.last_gallery_cols != 0 && st.last_gallery_cols != cols;
    let animate_reposition = st.gallery_layout_dirty || cols_changed;
    let had_prev_items = !st.prev_visible_uids.is_empty();
    let mut newly_added_count = 0usize;

    // Pre-update position, appear & check tweens for ALL visible cards (even off-screen ones)
    // so gliding cards smoothly enter/exit the viewport without snapping.
    let mut animated_cards: Vec<(Rect, f32, f32, f32)> = Vec::with_capacity(visible_items.len());
    for (idx, item) in visible_items.iter().enumerate() {
        let row = idx / cols;
        let col = idx % cols;
        let rel_x = col as f32 * (card_w + cgap);
        let rel_y = row as f32 * (card_h + cgap);
        let prelim = Rect::new(
            vp.x + rel_x,
            vp.y + 3.0 + rel_y - st.gallery_scroll,
            card_w,
            card_h,
        );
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
                w: Tween::settled(card_w),
                hover_dy: Tween::settled(0.0),
                hover_t: Tween::settled(0.0),
                appear: Tween::settled(1.0),
                check_t: Tween::settled(if is_selected { 1.0 } else { 0.0 }),
                was_hovered: false,
                was_checked: is_selected,
            }
        });

        if is_newly_revealed {
            let delay = (newly_added_count.min(10) as u64) * 20;
            newly_added_count += 1;
            entry.x = Tween::settled(rel_x);
            entry.y = Tween::settled(rel_y);
            entry.w = Tween::settled(card_w);
            entry.appear = Tween::new(0.0, 1.0, delay, 260, Curve::FluentEaseOut);
        } else if animate_reposition {
            if (entry.x.to - rel_x).abs() > 0.5
                || (entry.y.to - rel_y).abs() > 0.5
                || (entry.w.to - card_w).abs() > 0.5
            {
                let cx = entry.x.value(now);
                let cy = entry.y.value(now);
                let cw = entry.w.value(now);
                entry.x = Tween::new(cx, rel_x, 0, 280, Curve::FluentEaseOut);
                entry.y = Tween::new(cy, rel_y, 0, 280, Curve::FluentEaseOut);
                entry.w = Tween::new(cw, card_w, 0, 280, Curve::FluentEaseOut);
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
                entry.w = Tween::settled(card_w);
            } else {
                entry.w.to = card_w;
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
        animated_cards.push((Rect::new(ax, ay + (1.0 - app) * 14.0, aw, card_h), app, ct, ht));
    }

    st.prev_visible_uids = visible_items.iter().map(|i| i.uid).collect();
    st.last_gallery_cols = cols;
    st.gallery_layout_dirty = false;

    gfx.push_clip(vp);
    // Render disappearing cards first (underneath gliding surviving cards)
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
        draw_media_card(
            gfx,
            st,
            hits,
            pal,
            &ec.item,
            r,
            ec.h - foot_h,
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

    for (idx, item) in visible_items.iter().enumerate() {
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

        draw_media_card(
            gfx,
            st,
            hits,
            pal,
            item,
            r,
            img_h,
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

    draw_scrollbar(gfx, pal, vp, st.gallery_scroll, st.gallery_scroll_max);
}

#[allow(clippy::too_many_arguments)]
fn draw_media_card(
    gfx: &mut Gfx,
    st: &AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    item: &MediaItem,
    r: Rect,
    img_h: f32,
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

        let img_rect = Rect::new(r.x + 1.0, r.y + 1.0, r.w - 2.0, img_h - 1.0);
        gfx.fill_round_corners(
            img_rect,
            7.0,
            7.0,
            0.0,
            0.0,
            with_alpha(pal.card_bg_secondary, alpha),
        );

        let is_small_emoji = item.category == crate::bili::api::MediaCategory::Emoji
            || (item.width > 0 && item.height > 0 && item.width <= 420 && item.height <= 420);

        if item.only_video {
            if let Some(ref bmp) = st.no_image_bmp {
                gfx.draw_bitmap_contain_rounded(bmp, img_rect.inset(12.0), 4.0, alpha * 0.85);
            } else {
                gfx.draw_glyph(
                    '\u{E714}',
                    img_rect,
                    28.0,
                    with_alpha(pal.text_tertiary, alpha),
                );
            }
        } else if let Some(cached) = st.images.get(&item.image_url) {
            let fade = (now
                .saturating_duration_since(cached.inserted_at)
                .as_secs_f32()
                / 0.18)
                .clamp(0.0, 1.0);
            let img_a = alpha * eval_curve(fade, Curve::FluentEaseOut);
            if is_small_emoji {
                gfx.draw_bitmap_contain_rounded(&cached.bmp, img_rect.inset(10.0), 6.0, img_a);
            } else {
                gfx.draw_bitmap_cover_top_rounded(&cached.bmp, img_rect, 7.0, img_a);
            }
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

        // Top-left video badge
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
        }

        // Top-right checkbox with smooth WinUI 3 pop + progressive checkmark stroke-draw
        let chk_r = Rect::new(r.right() - 28.0, r.y + 7.0, 21.0, 21.0);
        let pop = if is_selected {
            1.0 + 0.14 * (std::f32::consts::PI * ct).sin()
        } else {
            1.0
        };
        let draw_sz = chk_r.w * pop;
        let anim_chk = Rect::new(
            chk_r.cx() - draw_sz * 0.5,
            chk_r.cy() - draw_sz * 0.5,
            draw_sz,
            draw_sz,
        );
        let bg_a = 0.50 + 0.38 * card_ht;
        let unchecked_bg = with_alpha(rgba(24, 24, 24, 180), bg_a);
        let box_bg = lerp_color(unchecked_bg, pal.accent, ct);
        gfx.fill_round(anim_chk, 5.0 * pop, with_alpha(box_bg, alpha));
        if ct < 0.99 {
            let border_a = (0.55 + 0.45 * card_ht) * (1.0 - ct);
            gfx.stroke_round(
                anim_chk,
                5.0 * pop,
                1.2,
                with_alpha(rgba(255, 255, 255, 235), alpha * border_a),
            );
        }
        let stroke_p = ((ct - 0.14) / 0.86).clamp(0.0, 1.0);
        if stroke_p > 0.01 {
            let cx = anim_chk.cx();
            let cy = anim_chk.cy();
            let mc = with_alpha(pal.accent_fg, alpha * stroke_p.min(0.35) / 0.35);
            let p0 = (cx - 4.0 * pop, cy + 0.3 * pop);
            let p1 = (cx - 1.1 * pop, cy + 3.0 * pop);
            let p2 = (cx + 4.3 * pop, cy - 2.8 * pop);
            let s1 = (stroke_p / 0.38).clamp(0.0, 1.0);
            let m1 = (p0.0 + (p1.0 - p0.0) * s1, p0.1 + (p1.1 - p0.1) * s1);
            gfx.draw_line_round(p0, m1, 1.85, mc);
            if stroke_p > 0.38 {
                let s2 = ((stroke_p - 0.38) / 0.62).clamp(0.0, 1.0);
                let m2 = (p1.0 + (p2.0 - p1.0) * s2, p1.1 + (p2.1 - p1.1) * s2);
                gfx.draw_line_round(p1, m2, 1.85, mc);
            }
        }

        // Hover Lightbox preview icon with smooth ease-in-out fade & subtle scale
        let prev_r = Rect::new(r.right() - 32.0, img_rect.bottom() - 30.0, 25.0, 25.0);
        if card_ht > 0.01 && !item.only_video {
            let pact = Action::CardPreview(item.uid);
            let pht = hits.hover_factor(st.hover_action.as_ref(), &pact);
            let p_scale = 0.88 + 0.12 * card_ht;
            let p_alpha = alpha * card_ht;
            let pg = gfx.push_transform_opacity(
                prev_r,
                0.0,
                0.0,
                p_scale,
                p_scale,
                prev_r.cx(),
                prev_r.cy(),
                p_alpha,
            );
            let btn_bg_a = (185.0 + 45.0 * pht).round() as u8;
            gfx.fill_round(prev_r, 5.0, rgba(18, 18, 18, btn_bg_a));
            gfx.draw_glyph('\u{E8A3}', prev_r, 11.5, rgba(255, 255, 255, 245));
            gfx.pop_transform_opacity(pg);
        }

        // Minimal card footer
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

        if ct > 0.01 {
            gfx.stroke_round(r, 8.0, 2.0, with_alpha(pal.accent, alpha * ct));
        } else if is_inspected {
            gfx.stroke_round(
                r,
                8.0,
                1.2,
                with_alpha(pal.control_strong_border, alpha * 0.65),
            );
        }

        if interactive {
            let vis_top = r.y.max(vp.y);
            let vis_bot = r.bottom().min(vp.bottom());
            if vis_bot > vis_top + 4.0 {
                hits.push(
                    Rect::new(r.x, vis_top, r.w, vis_bot - vis_top),
                    Action::CardClick(item.uid),
                );
                if chk_r.y >= vp.y && chk_r.bottom() <= vp.bottom() {
                    hits.push(chk_r.inset(-4.0), Action::CardToggleCheck(item.uid));
                }
                if card_hovered
                    && !item.only_video
                    && prev_r.y >= vp.y
                    && prev_r.bottom() <= vp.bottom()
                {
                    hits.push(prev_r, Action::CardPreview(item.uid));
                }
            }
        }
}

fn draw_minimal_empty(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    area: Rect,
) {
    st.gallery_scroll_max = 0.0;
    st.gallery_scroll = 0.0;

    let shot_w = (area.w - 72.0).clamp(220.0, 320.0);
    let shot_h = (shot_w * 0.60).min((area.h - 190.0).max(110.0));
    let block_h = 26.0 + 8.0 + 22.0 + 18.0 + shot_h + 22.0 + 34.0;
    let top = area.y + ((area.h - block_h) * 0.5).max(20.0);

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
        let (tbg, tfg) = if item.has_video {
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

    // Subtle divider
    gfx.draw_line(
        (ix, top_r.y + 66.0),
        (top_r.right() - 12.0, top_r.y + 66.0),
        1.0,
        pal.divider,
        false,
    );

    // Save directory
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

    // 2 core checkboxes (with the exact same WinUI 3 pop + checkmark draw-in animation)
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
    let emoji_ct = st.checkbox_anim_value(CheckId::DisplayEmoji, st.display_emoji_cover, now);
    draw_checkbox(
        gfx,
        hits,
        pal,
        Rect::new(ix, top_r.y + 166.0, iw, 26.0),
        st.display_emoji_cover,
        emoji_ct,
        true,
        "显示表情包 / 封面图",
        st.hover_action.as_ref(),
        st.pressed_action.as_ref(),
        Action::ToggleDisplayEmoji,
    );

    // Primary Download / Cancel button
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

    // Card 2: Download Progress Queue (fills remaining height)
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
    );
}
