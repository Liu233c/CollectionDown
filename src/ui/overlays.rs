use crate::bili::api::CollectionKind;
use crate::core::settings;
use crate::ui::anim::{cubic_bezier_y, eval_curve, Curve, GrowlKind, Tween};
use crate::ui::gfx::{progress_ring_elapsed, FontKind, Gfx, Rect, TextAlign, VAlign};
use crate::ui::state::{
    Action, AppState, CardPosAnim, ComboKind, HitRegistry, ModalKind, SearchFilter, ToggleId,
};
use crate::ui::text_input::{InputId, NativeEditHost};
use crate::ui::theme::{lerp_color, rgba, with_alpha, ThemePalette};
use crate::ui::widgets::{
    draw_badge, draw_button, draw_scrollbar, draw_segmented_control, draw_settings_card_frame,
    draw_text_box, draw_toggle_switch, BtnStyle,
};
use std::time::Instant;

pub fn draw(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    edit_host: &mut NativeEditHost,
    pal: &ThemePalette,
    client: Rect,
    now: Instant,
) {
    if st.modal.is_some() || (st.closing_modal.is_some() && st.modal_anim.is_visible(now)) {
        draw_modal(gfx, st, hits, edit_host, pal, client, now);
    } else if st.modal.is_none() {
        st.closing_modal = None;
    }

    // ComboBox popup rendered ABOVE modals (so Settings ComboBoxes work seamlessly!)
    if st.combo_popup.anim.is_visible(now) {
        if let Some(kind) = st.combo_popup.open.or(st.combo_popup.last_kind) {
            draw_combo_popup(gfx, st, hits, pal, client, kind, now);
        }
    }

    draw_growl_stack(gfx, st, hits, pal, client, now);
}

fn draw_modal(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    edit_host: &mut NativeEditHost,
    pal: &ThemePalette,
    client: Rect,
    now: Instant,
) {
    let Some(kind) = st.modal.or(st.closing_modal) else {
        return;
    };
    let op = st.modal_anim.opacity.value(now).clamp(0.0, 1.0);
    let p = st.modal_anim.progress.value(now).clamp(0.0, 1.0);
    if op <= 0.01 {
        return;
    }
    let active = st.modal.is_some();

    gfx.fill_rect(client, with_alpha(pal.dialog_scrim, op));
    if active {
        hits.push_blocking(client, Action::ModalBackdropDismiss);
    }

    match kind {
        ModalKind::Search => draw_search_modal(gfx, st, hits, edit_host, pal, client, op, p, active, now),
        ModalKind::Settings => draw_settings_modal(gfx, st, hits, pal, client, op, p, active, now),
        ModalKind::Lightbox(uid) => draw_lightbox_modal(gfx, st, hits, pal, client, uid, op, p, active, now),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_search_modal(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    edit_host: &mut NativeEditHost,
    pal: &ThemePalette,
    client: Rect,
    op: f32,
    p: f32,
    active: bool,
    now: Instant,
) {
    let dlg_w = (client.w - 64.0).clamp(440.0, 680.0);
    let dlg_h = (client.h - 68.0).clamp(380.0, 520.0);
    let dlg = Rect::new(
        client.cx() - dlg_w * 0.5,
        client.cy() - dlg_h * 0.5,
        dlg_w,
        dlg_h,
    );
    if active {
        hits.push_blocking(dlg, Action::Noop);
    }

    let scale = if active { 1.05 - 0.05 * p } else { 0.97 + 0.03 * p };
    let guard = gfx.push_transform_opacity(dlg, 0.0, 0.0, scale, scale, dlg.cx(), dlg.cy(), op);
    gfx.draw_popup_shadow(dlg, 8.0, pal, op);
    gfx.fill_round(dlg.inset(0.5), 7.5, pal.dialog_bg);
    gfx.stroke_round(dlg, 8.0, 1.0, pal.flyout_border);

    let px = dlg.x + 18.0;
    let pw = dlg.w - 36.0;
    let mut y = dlg.y + 14.0;

    // Header: Title + Segmented Type Filter + Close button
    gfx.draw_text(
        "搜索收藏集 / 装扮",
        Rect::new(px, y, 180.0, 32.0),
        FontKind::Subtitle,
        Some(16.5),
        pal.text_primary,
        TextAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    let close_r = Rect::new(dlg.right() - 18.0 - 32.0, y, 32.0, 32.0);
    if active {
        draw_button(
            gfx,
            hits,
            pal,
            close_r,
            "",
            Some('\u{E711}'),
            BtnStyle::Subtle,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::CloseModal,
            4.0,
        );
    }

    let seg_w = 196.0f32;
    let f_idx = match st.search_filter {
        SearchFilter::All => 0,
        SearchFilter::Collection => 1,
        SearchFilter::Suit => 2,
    };
    draw_segmented_control(
        gfx,
        hits,
        pal,
        Rect::new(close_r.x - 12.0 - seg_w, y, seg_w, 32.0),
        &["全部", "收藏集", "装扮"],
        f_idx,
        st.search_filter_indicator.value(now),
        st.hover_action.as_ref(),
        &[
            Action::SearchFilterSelect(SearchFilter::All),
            Action::SearchFilterSelect(SearchFilter::Collection),
            Action::SearchFilterSelect(SearchFilter::Suit),
        ],
    );

    y += 42.0;

    // Search Box + Submit button
    let btn_w = 78.0f32;
    let inp_r = Rect::new(px, y, (pw - btn_w - 8.0).max(120.0), 32.0);
    if active {
        draw_text_box(
            gfx,
            hits,
            pal,
            edit_host,
            InputId::SearchKeyword,
            inp_r,
            &st.search_keyword,
            "输入装扮或收藏集名称，按 Enter 搜索...",
            Some('\u{E721}'),
            Some(Action::ClearInput(InputId::SearchKeyword)),
            st.hover_action.as_ref(),
        );
        let is_initial_search = st.search_loading && st.search_results.is_empty();
        draw_button(
            gfx,
            hits,
            pal,
            Rect::new(inp_r.right() + 8.0, y, btn_w, 32.0),
            if is_initial_search {
                "搜索中"
            } else {
                "搜索"
            },
            None,
            BtnStyle::Accent,
            !is_initial_search,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::SearchSubmit,
            4.0,
        );
    }

    y += 42.0;

    // Recent searches chips when idle
    let recents = settings::get().recent_searches;
    if !recents.is_empty() && st.search_results.is_empty() && !st.search_loading {
        let mut cx = px;
        for kw in recents.iter().take(6) {
            let cw = (gfx
                .measure_text(kw, FontKind::Caption, None, 130.0, false)
                .0
                + 20.0)
                .clamp(42.0, 140.0);
            if cx + cw > px + pw - 44.0 {
                break;
            }
            if active {
                draw_button(
                    gfx,
                    hits,
                    pal,
                    Rect::new(cx, y, cw, 26.0),
                    kw,
                    None,
                    BtnStyle::Standard,
                    true,
                    st.hover_action.as_ref(),
                    st.pressed_action.as_ref(),
                    Action::SearchRecentClick(kw.clone()),
                    13.0,
                );
            }
            cx += cw + 6.0;
        }
        if active {
            draw_button(
                gfx,
                hits,
                pal,
                Rect::new(px + pw - 42.0, y, 42.0, 26.0),
                "清空",
                None,
                BtnStyle::Subtle,
                true,
                st.hover_action.as_ref(),
                st.pressed_action.as_ref(),
                Action::SearchClearRecents,
                4.0,
            );
        }
        y += 34.0;
    }

    let vp = Rect::new(px, y, pw, (dlg.bottom() - 16.0 - y).max(120.0));
    hits.search_modal_viewport = vp;

    if st.search_loading && st.search_results.is_empty() {
        st.search_scroll_max = 0.0;
        st.search_scroll = 0.0;
        gfx.draw_progress_ring(
            vp.cx(),
            vp.cy() - 12.0,
            16.0,
            2.6,
            progress_ring_elapsed(now),
            pal.accent,
        );
        gfx.draw_text(
            "正在搜索...",
            Rect::new(vp.x, vp.cy() + 14.0, vp.w, 22.0),
            FontKind::Caption,
            None,
            pal.text_secondary,
            TextAlign::Center,
            VAlign::Center,
            false,
            false,
        );
        gfx.pop_transform_opacity(guard);
        return;
    }

    let visible: Vec<(usize, crate::bili::api::SearchResultItem)> = st
        .visible_search_results()
        .into_iter()
        .map(|(i, item)| (i, item.clone()))
        .collect();

    if visible.is_empty() {
        st.search_scroll_max = 0.0;
        st.search_scroll = 0.0;
        st.search_prev_visible_idxs.clear();
        st.search_layout_dirty = false;
        let hint = if st.search_page == 0 {
            "输入关键词搜索，点击结果自动解析"
        } else {
            "未找到匹配的收藏集或装扮"
        };
        gfx.draw_text(
            hint,
            vp,
            FontKind::Body,
            None,
            pal.text_secondary,
            TextAlign::Center,
            VAlign::Center,
            false,
            true,
        );
        gfx.pop_transform_opacity(guard);
        return;
    }

    let inner_w = vp.w - 10.0;
    let cols = if inner_w >= 460.0 { 2 } else { 1 };
    let cgap = 10.0f32;
    let card_w = (inner_w - cgap * (cols - 1) as f32) / cols as f32;
    let card_h = 88.0f32;
    let rows = visible.len().div_ceil(cols);
    let total_h = rows as f32 * (card_h + cgap) + 46.0;
    st.search_scroll_max = (total_h - vp.h).max(0.0);
    st.search_scroll = st.search_scroll.clamp(0.0, st.search_scroll_max);

    let cols_changed = st.search_last_cols != 0 && st.search_last_cols != cols;
    let animate_reposition = st.search_layout_dirty || cols_changed;
    let had_prev = !st.search_prev_visible_idxs.is_empty();
    let mut newly_added = 0usize;

    let mut animated_cards: Vec<(Rect, f32)> = Vec::with_capacity(visible.len());
    for (vis_idx, (orig_idx, _)) in visible.iter().enumerate() {
        let row = vis_idx / cols;
        let col = vis_idx % cols;
        let rel_x = col as f32 * (card_w + cgap);
        let rel_y = row as f32 * (card_h + cgap);
        let prelim = Rect::new(
            vp.x + rel_x,
            vp.y + 2.0 + rel_y - st.search_scroll,
            card_w,
            card_h,
        );
        let card_hov = active
            && st
                .mouse_pos
                .is_some_and(|(mx, my)| vp.contains(mx, my) && prelim.contains(mx, my));
        let was_visible = st.search_prev_visible_idxs.contains(orig_idx);
        let is_newly_revealed = st.search_layout_dirty && had_prev && !was_visible;

        let entry = st
            .search_card_pos_anims
            .entry(*orig_idx)
            .or_insert_with(|| CardPosAnim {
                x: Tween::settled(rel_x),
                y: Tween::settled(rel_y),
                w: Tween::settled(card_w),
                h: card_h,
                hover_dy: Tween::settled(0.0),
                hover_t: Tween::settled(0.0),
                appear: Tween::settled(1.0),
                check_t: Tween::settled(0.0),
                was_hovered: false,
                was_checked: false,
            });

        if is_newly_revealed {
            let delay = (newly_added.min(10) as u64) * 18;
            newly_added += 1;
            entry.x = Tween::settled(rel_x);
            entry.y = Tween::settled(rel_y);
            entry.w = Tween::settled(card_w);
            entry.appear = Tween::new(0.0, 1.0, delay, 240, Curve::FluentEaseOut);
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

        if entry.was_hovered != card_hov {
            let cur = entry.hover_dy.value(now);
            entry.was_hovered = card_hov;
            entry.hover_dy = Tween::new(
                cur,
                if card_hov { -1.5 } else { 0.0 },
                0,
                140,
                Curve::FluentEaseOut,
            );
        }

        let ax = vp.x + entry.x.value(now);
        let ay = vp.y + 2.0 + entry.y.value(now) - st.search_scroll + entry.hover_dy.value(now);
        let aw = entry.w.value(now);
        let app = entry.appear.value(now).clamp(0.0, 1.0);
        animated_cards.push((Rect::new(ax, ay + (1.0 - app) * 12.0, aw, card_h), app));
    }

    st.search_prev_visible_idxs = visible.iter().map(|(i, _)| *i).collect();
    st.search_last_cols = cols;
    st.search_layout_dirty = false;

    gfx.push_clip(vp);
    for (vis_idx, (orig_idx, item)) in visible.iter().enumerate() {
        let (r, alpha) = animated_cards[vis_idx];
        if r.bottom() < vp.y - 24.0 || r.y > vp.bottom() + 24.0 || alpha <= 0.01 {
            continue;
        }
        let card_hov = active
            && st
                .mouse_pos
                .is_some_and(|(mx, my)| vp.contains(mx, my) && r.contains(mx, my));

        gfx.fill_round(r, 6.0, with_alpha(pal.card_bg, alpha));
        gfx.stroke_round(
            r,
            6.0,
            1.0,
            if card_hov {
                with_alpha(pal.accent, 0.7 * alpha)
            } else {
                with_alpha(pal.card_border, alpha)
            },
        );

        let img_r = Rect::new(r.x + 8.0, r.y + 8.0, 56.0, r.h - 16.0);
        gfx.fill_round(img_r, 5.0, with_alpha(pal.card_bg_secondary, alpha));
        if let Some(cached) = st.images.get(&item.cover_url) {
            let fade = (now
                .saturating_duration_since(cached.inserted_at)
                .as_secs_f32()
                / 0.18)
                .clamp(0.0, 1.0);
            gfx.draw_bitmap_cover_rounded(
                &cached.bmp,
                img_r,
                5.0,
                alpha * eval_curve(fade, Curve::FluentEaseOut),
            );
        } else {
            gfx.draw_progress_ring(
                img_r.cx(),
                img_r.cy(),
                8.0,
                1.6,
                progress_ring_elapsed(now),
                with_alpha(pal.accent, 0.7 * alpha),
            );
        }

        let tx = img_r.right() + 10.0;
        let tw = (r.right() - 10.0 - tx).max(40.0);
        gfx.draw_text(
            &item.name,
            Rect::new(tx, r.y + 10.0, tw, 36.0),
            FontKind::BodyStrong,
            Some(13.0),
            with_alpha(pal.text_primary, alpha),
            TextAlign::Left,
            VAlign::Top,
            true,
            true,
        );

        let kind_lbl = item.kind.label();
        let (kbg, kfg) = match item.kind {
            CollectionKind::Collection => (
                with_alpha(pal.accent, if pal.is_dark { 0.22 } else { 0.14 }),
                pal.accent_text,
            ),
            CollectionKind::Suit => (pal.success_bg, pal.success_fg),
        };
        let bw = (gfx
            .measure_text(kind_lbl, FontKind::CaptionStrong, None, 72.0, false)
            .0
            + 12.0)
            .max(48.0);
        draw_badge(
            gfx,
            Rect::new(tx, r.bottom() - 26.0, bw, 18.0),
            kind_lbl,
            with_alpha(kbg, alpha),
            with_alpha(kfg, alpha),
            4.0,
        );

        if active {
            let vis_top = r.y.max(vp.y);
            let vis_bot = r.bottom().min(vp.bottom());
            if vis_bot > vis_top + 4.0 {
                hits.push(
                    Rect::new(r.x, vis_top, r.w, vis_bot - vis_top),
                    Action::SearchPickResult(*orig_idx),
                );
            }
        }
    }

    let foot_y = vp.y + 2.0 + rows as f32 * (card_h + cgap) - st.search_scroll;
    if foot_y < vp.bottom() + 20.0 {
        if st.search_loading {
            gfx.draw_progress_ring(
                vp.cx(),
                foot_y + 18.0,
                9.0,
                1.8,
                progress_ring_elapsed(now),
                pal.accent,
            );
        } else if st.search_has_more && active {
            let bw = 108.0f32;
            draw_button(
                gfx,
                hits,
                pal,
                Rect::new(vp.cx() - bw * 0.5, foot_y + 4.0, bw, 28.0),
                "加载更多",
                None,
                BtnStyle::Standard,
                true,
                st.hover_action.as_ref(),
                st.pressed_action.as_ref(),
                Action::SearchLoadMore,
                4.0,
            );
        } else if !st.search_has_more {
            gfx.draw_text(
                "已显示全部结果",
                Rect::new(vp.x, foot_y + 6.0, vp.w, 22.0),
                FontKind::Caption,
                None,
                pal.text_tertiary,
                TextAlign::Center,
                VAlign::Center,
                false,
                false,
            );
        }
    }
    gfx.pop_clip();

    if active && st.search_scroll > 180.0 {
        let top_btn = Rect::new(vp.right() - 48.0, vp.bottom() - 42.0, 34.0, 34.0);
        gfx.draw_popup_shadow(top_btn, 17.0, pal, 0.65);
        draw_button(
            gfx,
            hits,
            pal,
            top_btn,
            "",
            Some('\u{E70E}'),
            BtnStyle::Standard,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::SearchBackToTop,
            17.0,
        );
    }

    draw_scrollbar(
        gfx,
        pal,
        vp,
        st.search_scroll,
        st.search_scroll_max,
        st.mouse_pos,
    );
    gfx.pop_transform_opacity(guard);
}

#[allow(clippy::too_many_arguments)]
fn draw_settings_modal(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    client: Rect,
    op: f32,
    p: f32,
    active: bool,
    now: Instant,
) {
    let dlg_w = (client.w - 72.0).clamp(420.0, 560.0);
    let dlg_h = (client.h - 72.0).clamp(360.0, 440.0);
    let dlg = Rect::new(
        client.cx() - dlg_w * 0.5,
        client.cy() - dlg_h * 0.5,
        dlg_w,
        dlg_h,
    );
    if active {
        hits.push_blocking(dlg, Action::Noop);
    }

    let scale = if active { 1.05 - 0.05 * p } else { 0.97 + 0.03 * p };
    let guard = gfx.push_transform_opacity(dlg, 0.0, 0.0, scale, scale, dlg.cx(), dlg.cy(), op);
    gfx.draw_popup_shadow(dlg, 8.0, pal, op);
    gfx.fill_round(dlg.inset(0.5), 7.5, pal.dialog_bg);
    gfx.stroke_round(dlg, 8.0, 1.0, pal.flyout_border);

    let px = dlg.x + 18.0;
    let pw = dlg.w - 36.0;

    gfx.draw_text(
        "设置",
        Rect::new(px, dlg.y + 14.0, 120.0, 30.0),
        FontKind::Subtitle,
        Some(17.0),
        pal.text_primary,
        TextAlign::Left,
        VAlign::Center,
        false,
        false,
    );
    if active {
        draw_button(
            gfx,
            hits,
            pal,
            Rect::new(dlg.right() - 18.0 - 32.0, dlg.y + 13.0, 32.0, 32.0),
            "",
            Some('\u{E711}'),
            BtnStyle::Subtle,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::CloseModal,
            4.0,
        );
    }

    let vp = Rect::new(px, dlg.y + 52.0, pw, (dlg.h - 68.0).max(140.0));
    hits.settings_modal_viewport = vp;

    let cfg = settings::get();
    let card_h = 58.0f32;
    let gap = 3.0f32;
    let total_h = 6.0 * card_h + 5.0 * gap + 4.0;
    st.settings_scroll_max = (total_h - vp.h).max(0.0);
    st.settings_scroll = st.settings_scroll.clamp(0.0, st.settings_scroll_max);

    let cw = if st.settings_scroll_max > 1.0 {
        vp.w - 10.0
    } else {
        vp.w
    };
    gfx.push_clip(vp);
    let mut y = vp.y + 2.0 - st.settings_scroll;

    // 1. Theme
    let theme_lbl = match cfg.theme.as_str() {
        "Light" => "浅色",
        "Dark" => "深色",
        _ => "跟随系统",
    };
    draw_modal_combo_row(
        gfx,
        st,
        hits,
        pal,
        Rect::new(vp.x, y, cw, card_h),
        '\u{E790}',
        "应用主题",
        "切换应用所使用的颜色主题",
        theme_lbl,
        ComboKind::Theme,
        active,
    );
    y += card_h + gap;

    // 2. Concurrency
    let conc_lbl = format!("{} 并发", cfg.max_concurrent_downloads.clamp(1, 8));
    draw_modal_combo_row(
        gfx,
        st,
        hits,
        pal,
        Rect::new(vp.x, y, cw, card_h),
        '\u{E9D9}',
        "最大并发下载数",
        "同时下载多个图片与 MP4 视频",
        &conc_lbl,
        ComboKind::Concurrency,
        active,
    );
    y += card_h + gap;

    // 3. Default save dir
    let dir_r = Rect::new(vp.x, y, cw, card_h);
    draw_settings_card_frame(
        gfx,
        hits,
        pal,
        dir_r,
        '\u{E8B7}',
        "默认保存目录",
        if cfg.save_dir.is_empty() {
            "未设置"
        } else {
            &cfg.save_dir
        },
        92.0,
        None,
        st.hover_action.as_ref(),
    );
    if active {
        draw_button(
            gfx,
            hits,
            pal,
            Rect::new(dir_r.right() - 14.0 - 80.0, dir_r.cy() - 16.0, 80.0, 32.0),
            "更改",
            None,
            BtnStyle::Standard,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::SettingPickDefaultDir,
            4.0,
        );
    }
    y += card_h + gap;

    // 4. Create subfolder toggle
    draw_modal_toggle_row(
        gfx,
        st,
        hits,
        pal,
        Rect::new(vp.x, y, cw, card_h),
        '\u{E8F4}',
        "按名称创建子文件夹",
        "以收藏集或装扮标题自动归类保存",
        cfg.create_subfolder,
        ToggleId::SettingCreateSubfolder,
        active,
        now,
    );
    y += card_h + gap;

    // 5. Default video toggle
    draw_modal_toggle_row(
        gfx,
        st,
        hits,
        pal,
        Rect::new(vp.x, y, cw, card_h),
        '\u{E714}',
        "默认勾选下载视频",
        "选中含动态视频的卡片时自动下载 MP4",
        cfg.download_video_default,
        ToggleId::SettingDownloadVideo,
        active,
        now,
    );
    y += card_h + gap;

    // 6. Thumbnail cache
    let cache_r = Rect::new(vp.x, y, cw, card_h);
    let cache_desc = format!("当前已缓存 {} 张缩略图纹理", st.images.len());
    draw_settings_card_frame(
        gfx,
        hits,
        pal,
        cache_r,
        '\u{E74D}',
        "缩略图缓存",
        &cache_desc,
        92.0,
        None,
        st.hover_action.as_ref(),
    );
    if active {
        draw_button(
            gfx,
            hits,
            pal,
            Rect::new(cache_r.right() - 14.0 - 80.0, cache_r.cy() - 16.0, 80.0, 32.0),
            "清理",
            None,
            BtnStyle::Standard,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::SettingClearCache,
            4.0,
        );
    }
    gfx.pop_clip();
    draw_scrollbar(
        gfx,
        pal,
        vp,
        st.settings_scroll,
        st.settings_scroll_max,
        st.mouse_pos,
    );
    gfx.pop_transform_opacity(guard);
}

#[allow(clippy::too_many_arguments)]
fn draw_modal_combo_row(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    r: Rect,
    icon: char,
    title: &str,
    desc: &str,
    val: &str,
    kind: ComboKind,
    active: bool,
) {
    draw_settings_card_frame(
        gfx,
        hits,
        pal,
        r,
        icon,
        title,
        desc,
        136.0,
        None,
        st.hover_action.as_ref(),
    );
    let cr = Rect::new(r.right() - 14.0 - 124.0, r.cy() - 16.0, 124.0, 32.0);
    let act = Action::OpenCombo(kind);
    let is_open = st.combo_popup.open == Some(kind);
    let is_prs = active && st.pressed_action.as_ref() == Some(&act);
    let ht = hits.hover_factor(st.hover_action.as_ref(), &act);
    let bg = if is_prs || is_open {
        pal.control_pressed
    } else {
        lerp_color(pal.control_bg, pal.control_hover, ht)
    };
    gfx.fill_round(cr.inset(0.5), 3.5, bg);
    if is_prs || is_open {
        gfx.stroke_round(cr, 4.0, 1.0, pal.control_border);
    } else {
        gfx.stroke_control_elevation(cr, 4.0, pal);
    }
    let text_col = if is_prs {
        pal.text_secondary
    } else {
        pal.text_primary
    };
    gfx.draw_text(
        val,
        Rect::new(cr.x + 11.0, cr.y, cr.w - 32.0, cr.h),
        FontKind::Body,
        Some(14.0),
        text_col,
        TextAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    let chev_dy = if is_prs { 1.0 } else { 0.0 };
    gfx.draw_glyph(
        '\u{E70D}',
        Rect::new(cr.right() - 24.0, cr.y + chev_dy, 14.0, cr.h),
        10.0,
        if is_prs {
            pal.text_tertiary
        } else {
            pal.text_secondary
        },
    );
    if active {
        hits.push(cr, act);
    }
    if st.combo_popup.open == Some(kind) {
        st.combo_popup.anchor = cr;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_modal_toggle_row(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    r: Rect,
    icon: char,
    title: &str,
    desc: &str,
    on: bool,
    tid: ToggleId,
    active: bool,
    now: Instant,
) {
    draw_settings_card_frame(
        gfx,
        hits,
        pal,
        r,
        icon,
        title,
        desc,
        96.0,
        None,
        st.hover_action.as_ref(),
    );
    let act = Action::SettingToggle(tid);
    let is_hov = active && st.hover_action.as_ref() == Some(&act);
    let (pos, ht) = st.toggle_anim_values(tid, on, is_hov, now);
    draw_toggle_switch(
        gfx,
        hits,
        pal,
        Rect::new(r.right() - 14.0 - 82.0, r.cy() - 15.0, 82.0, 30.0),
        pos,
        ht,
        if on { "开" } else { "关" },
        active,
        st.pressed_action.as_ref(),
        act,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_lightbox_modal(
    gfx: &mut Gfx,
    st: &AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    client: Rect,
    uid: usize,
    op: f32,
    p: f32,
    active: bool,
    now: Instant,
) {
    let Some(item) = st
        .parsed
        .as_ref()
        .and_then(|c| c.items.iter().find(|i| i.uid == uid))
    else {
        return;
    };

    let dlg_w = (client.w - 84.0).clamp(420.0, 780.0);
    let dlg_h = (client.h - 76.0).clamp(340.0, 620.0);
    let dlg = Rect::new(
        client.cx() - dlg_w * 0.5,
        client.cy() - dlg_h * 0.5,
        dlg_w,
        dlg_h,
    );
    if active {
        hits.push_blocking(dlg, Action::Noop);
    }

    let scale = if active { 1.05 - 0.05 * p } else { 0.97 + 0.03 * p };
    let guard = gfx.push_transform_opacity(dlg, 0.0, 0.0, scale, scale, dlg.cx(), dlg.cy(), op);
    gfx.draw_popup_shadow(dlg, 8.0, pal, op);
    gfx.fill_round(dlg.inset(0.5), 7.5, pal.dialog_bg);
    gfx.stroke_round(dlg, 8.0, 1.0, pal.flyout_border);

    let hdr = Rect::new(dlg.x + 18.0, dlg.y + 12.0, dlg.w - 36.0, 30.0);
    let sub = if item.width > 0 && item.height > 0 {
        format!(
            "{}  ·  {} × {}  ·  {}",
            item.name,
            item.width,
            item.height,
            item.type_label()
        )
    } else {
        format!("{}  ·  {}", item.name, item.type_label())
    };
    gfx.draw_text(
        &sub,
        Rect::new(hdr.x, hdr.y, hdr.w - 36.0, hdr.h),
        FontKind::BodyStrong,
        Some(14.5),
        pal.text_primary,
        TextAlign::Left,
        VAlign::Center,
        false,
        true,
    );
    if active {
        draw_button(
            gfx,
            hits,
            pal,
            Rect::new(hdr.right() - 30.0, hdr.y, 30.0, 30.0),
            "",
            Some('\u{E711}'),
            BtnStyle::Subtle,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::CloseModal,
            4.0,
        );
    }

    let stage = Rect::new(dlg.x + 18.0, dlg.y + 48.0, dlg.w - 36.0, dlg.h - 110.0);
    gfx.fill_round(stage, 8.0, pal.card_bg_secondary);

    let slide_t = st.lightbox_slide.value(now).clamp(0.0, 1.0);
    let travel = (stage.w * 0.28).clamp(80.0, 220.0);
    let inner_stage = stage.inset(10.0);

    gfx.push_clip(stage);
    if slide_t < 0.999 {
        if let Some(prev_uid) = st.lightbox_prev_uid {
            if let Some(prev_item) = st
                .parsed
                .as_ref()
                .and_then(|c| c.items.iter().find(|i| i.uid == prev_uid))
            {
                let prev_full = format!("full:{}", prev_item.image_url);
                if let Some(cached) = st
                    .images
                    .get(&prev_full)
                    .or_else(|| st.images.get(&prev_item.image_url))
                {
                    let dx = -st.lightbox_slide_dir * travel * slide_t;
                    let dst = Rect::new(inner_stage.x + dx, inner_stage.y, inner_stage.w, inner_stage.h);
                    gfx.draw_bitmap_contain_rounded(&cached.bmp, dst, 6.0, 1.0 - slide_t);
                }
            }
        }
    }

    let cur_dx = st.lightbox_slide_dir * travel * (1.0 - slide_t);
    let cur_dst = Rect::new(
        inner_stage.x + cur_dx,
        inner_stage.y,
        inner_stage.w,
        inner_stage.h,
    );
    let full_key = format!("full:{}", item.image_url);
    if let Some(cached) = st
        .images
        .get(&full_key)
        .or_else(|| st.images.get(&item.image_url))
    {
        gfx.draw_bitmap_contain_rounded(&cached.bmp, cur_dst, 6.0, slide_t);
    } else {
        gfx.draw_progress_ring(
            stage.cx(),
            stage.cy(),
            16.0,
            2.6,
            progress_ring_elapsed(now),
            pal.accent,
        );
    }
    gfx.pop_clip();

    if active {
        draw_button(
            gfx,
            hits,
            pal,
            Rect::new(stage.x + 10.0, stage.cy() - 19.0, 36.0, 38.0),
            "",
            Some('\u{E76B}'),
            BtnStyle::Standard,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::LightboxPrev,
            6.0,
        );
        draw_button(
            gfx,
            hits,
            pal,
            Rect::new(stage.right() - 46.0, stage.cy() - 19.0, 36.0, 38.0),
            "",
            Some('\u{E76C}'),
            BtnStyle::Standard,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::LightboxNext,
            6.0,
        );
    }

    let foot = Rect::new(dlg.x + 1.0, dlg.bottom() - 54.0, dlg.w - 2.0, 53.0);
    gfx.fill_round_corners(foot, 0.0, 0.0, 9.0, 9.0, pal.card_bg_secondary);
    gfx.draw_line((foot.x, foot.y), (foot.right(), foot.y), 1.0, pal.divider, false);

    if active {
        let is_sel = st.selected_uids.contains(&uid);
        draw_button(
            gfx,
            hits,
            pal,
            Rect::new(foot.x + 18.0, foot.y + 11.0, 118.0, 31.0),
            if is_sel { "取消选中" } else { "加入下载" },
            Some(if is_sel { '\u{E73E}' } else { '\u{E710}' }),
            if is_sel {
                BtnStyle::Standard
            } else {
                BtnStyle::Accent
            },
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::LightboxToggleSelect,
            4.0,
        );
        draw_button(
            gfx,
            hits,
            pal,
            Rect::new(foot.right() - 100.0, foot.y + 11.0, 82.0, 31.0),
            "关闭",
            None,
            BtnStyle::Standard,
            true,
            st.hover_action.as_ref(),
            st.pressed_action.as_ref(),
            Action::CloseModalFooter,
            4.0,
        );
    }

    gfx.pop_transform_opacity(guard);
}

fn draw_combo_popup(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    client: Rect,
    kind: ComboKind,
    now: Instant,
) {
    let cfg = settings::get();
    let (items, active_idx): (Vec<&'static str>, usize) = match kind {
        ComboKind::Theme => (
            vec!["跟随系统", "浅色", "深色"],
            match cfg.theme.as_str() {
                "Light" => 1,
                "Dark" => 2,
                _ => 0,
            },
        ),
        ComboKind::Concurrency => (
            vec!["1 并发", "2 并发", "4 并发", "6 并发", "8 并发"],
            match cfg.max_concurrent_downloads {
                1 => 0,
                2 => 1,
                6 => 3,
                8 => 4,
                _ => 2,
            },
        ),
    };

    let a = st.combo_popup.anchor;
    let pad_y = 4.0f32;
    let pad_x = 4.0f32;
    let row_h = 32.0f32;
    let row_gap = 2.0f32;
    let n = items.len().max(1);
    let raw_h = pad_y * 2.0 + n as f32 * row_h + (n.saturating_sub(1)) as f32 * row_gap;
    // WinUI 3 ComboBox popup is 8px wider than trigger (4px each side) so item text aligns with button text
    let pw = (a.w + pad_x * 2.0).max(128.0).min(client.w - 16.0);
    let ph = raw_h.min((client.h - 80.0).max(110.0));
    let px = (a.x - pad_x).clamp(client.x + 8.0, (client.right() - pw - 8.0).max(client.x + 8.0));

    // Lock the layout anchor index on open so selecting a new item never shifts the popup while closing
    let anchor_idx = *st.combo_popup.locked_active_idx.get_or_insert(active_idx);
    let sel_offset_y = pad_y + anchor_idx as f32 * (row_h + row_gap);
    let py = (a.y - sel_offset_y).clamp(
        client.y + 46.0,
        (client.bottom() - ph - 8.0).max(client.y + 46.0),
    );
    let card = Rect::new(px, py, pw, ph);

    let op = st.combo_popup.anim.opacity.value(now);
    let p = st.combo_popup.anim.progress.value(now).clamp(0.0, 1.0);

    // Authentic WinUI 3 SplitOpenThemeAnimation: expands upward & downward from the anchored item
    let start_top = a.y.clamp(card.y, card.bottom());
    let start_bot = a.bottom().clamp(start_top, card.bottom());
    let cur_top = start_top + (card.y - start_top) * p;
    let cur_bot = start_bot + (card.bottom() - start_bot) * p;
    let cur_card = Rect::new(card.x, cur_top, card.w, (cur_bot - cur_top).max(a.h.min(card.h)));
    let pivot_y = card.y + sel_offset_y + row_h * 0.5;

    if st.combo_popup.anim.open {
        hits.push_blocking(client, Action::BackdropDismiss);
        hits.push_blocking(card, Action::Noop);
    }

    let guard = gfx.push_transform_opacity(cur_card, 0.0, 0.0, 1.0, 1.0, cur_card.cx(), pivot_y, op);
    gfx.fill_solid_popup(cur_card, 8.0, pal, 1.0);

    gfx.push_clip(cur_card.inset(2.0));
    let avail_h = (card.h - pad_y * 2.0 - (n.saturating_sub(1)) as f32 * row_gap).max(20.0);
    let eff_row_h = (avail_h / n as f32).min(row_h);
    let mut y = card.y + pad_y;
    for (idx, lbl) in items.iter().enumerate() {
        let item_cy = y + eff_row_h * 0.5;
        let split_dy = (item_cy - pivot_y) * 0.14 * (1.0 - p);
        let row = Rect::new(card.x + pad_x, y - split_dy, card.w - pad_x * 2.0, eff_row_h);
        let act = Action::SelectCombo(kind, idx as u8);
        let is_sel = idx == active_idx;
        let is_prs = st.pressed_action.as_ref() == Some(&act);
        let ht = hits.hover_factor(st.hover_action.as_ref(), &act);

        if is_prs {
            gfx.fill_round(row, 4.0, pal.subtle_pressed);
        } else if is_sel {
            let bg = lerp_color(pal.subtle_hover, pal.subtle_pressed, ht * 0.65);
            gfx.fill_round(row, 4.0, bg);
        } else if ht > 0.005 {
            gfx.fill_round(row, 4.0, with_alpha(pal.subtle_hover, ht));
        }

        if is_sel {
            // WinUI 3 ComboBoxItem selection indicator pill: 3x16px (shrinks to 10px on press)
            let pill_h = if is_prs { 10.0 } else { 16.0 };
            gfx.fill_round(
                Rect::new(row.x + 0.5, row.cy() - pill_h * 0.5, 3.0, pill_h),
                1.5,
                pal.accent,
            );
        }

        gfx.draw_text(
            lbl,
            Rect::new(row.x + 11.0, row.y, row.w - 20.0, row.h),
            FontKind::Body,
            Some(14.0),
            if is_prs {
                pal.text_secondary
            } else {
                pal.text_primary
            },
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        if st.combo_popup.anim.open {
            hits.push(row, act);
        }
        y += eff_row_h + row_gap;
    }
    gfx.pop_clip();
    gfx.pop_transform_opacity(guard);
}

fn draw_growl_stack(
    gfx: &mut Gfx,
    st: &mut AppState,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    client: Rect,
    now: Instant,
) {
    if st.growl.items.is_empty() {
        return;
    }
    let max_gw = 320.0f32.min((client.w - 40.0).max(200.0));
    let min_gw = 240.0f32.min(max_gw);
    let mut active_y = client.y + 46.0 + 12.0;
    let accent_for = |kind: GrowlKind| match kind {
        GrowlKind::Info => pal.accent,
        GrowlKind::Success => pal.success_fg,
        GrowlKind::Warning => pal.caution_fg,
        GrowlKind::Error => pal.danger_fg,
    };
    let draw_growl_mark = |gfx: &mut Gfx,
                           kind: GrowlKind,
                           cx: f32,
                           cy: f32,
                           mark_c: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F| {
        match kind {
            GrowlKind::Success => {
                gfx.draw_line_round((cx - 3.6, cy + 0.3), (cx - 1.1, cy + 2.8), 1.85, mark_c);
                gfx.draw_line_round((cx - 1.1, cy + 2.8), (cx + 3.8, cy - 2.6), 1.85, mark_c);
            }
            GrowlKind::Warning => {
                gfx.draw_line_round((cx, cy - 4.2), (cx, cy + 1.0), 1.85, mark_c);
                gfx.fill_circle(cx, cy + 3.9, 1.05, mark_c);
            }
            GrowlKind::Error => {
                gfx.draw_line_round((cx - 3.0, cy - 3.0), (cx + 3.0, cy + 3.0), 1.85, mark_c);
                gfx.draw_line_round((cx + 3.0, cy - 3.0), (cx - 3.0, cy + 3.0), 1.85, mark_c);
            }
            GrowlKind::Info => {
                gfx.draw_line_round((cx, cy - 0.8), (cx, cy + 4.0), 1.85, mark_c);
                gfx.fill_circle(cx, cy - 3.8, 1.05, mark_c);
            }
        }
    };

    for t in &mut st.growl.items {
        let chrome_w = 90.0f32;
        let raw_tw = if t.title.is_empty() {
            0.0
        } else {
            gfx.measure_text(&t.title, FontKind::BodyStrong, None, 500.0, false)
                .0
        };
        let raw_mw = if t.message.is_empty() {
            0.0
        } else {
            gfx.measure_text(&t.message, FontKind::Caption, None, 500.0, false)
                .0
        };
        let gw = (chrome_w + raw_tw.max(raw_mw) + 6.0).clamp(min_gw, max_gw);

        let close_secs = (t.close_duration_ms.max(1) as f32) / 1000.0;
        let (dx, alpha) = if t.closing {
            let p = (now.saturating_duration_since(t.close_start).as_secs_f32() / close_secs)
                .clamp(0.0, 1.0);
            let fade = cubic_bezier_y(0.4, 0.0, 0.2, 1.0, p);
            (0.0f32, (1.0 - fade).clamp(0.0, 1.0))
        } else {
            let p =
                (now.saturating_duration_since(t.created).as_secs_f32() / 0.30).clamp(0.0, 1.0);
            let slide = cubic_bezier_y(0.16, 1.0, 0.3, 1.0, p);
            let fade = cubic_bezier_y(0.4, 0.0, 0.2, 1.0, p);
            ((gw + 20.0) * (1.0 - slide), fade.clamp(0.0, 1.0))
        };
        if alpha <= 0.01 {
            continue;
        }

        let gx = client.right() - gw - 18.0 + dx;
        let text_w = (gw - chrome_w).max(80.0);
        let (_, th) = if t.title.is_empty() {
            (0.0, 0.0)
        } else {
            gfx.measure_text(&t.title, FontKind::BodyStrong, None, text_w, true)
        };
        let (_, mh) = if t.message.is_empty() {
            (0.0, 0.0)
        } else {
            gfx.measure_text(&t.message, FontKind::Caption, None, text_w, true)
        };
        let gap = if !t.title.is_empty() && !t.message.is_empty() {
            2.0
        } else {
            0.0
        };
        let content_h = (th + gap + mh).max(20.0);
        let gh = 24.0 + content_h;
        let card = Rect::new(gx, active_y, gw, gh);
        if !t.closing {
            t.last_rect = Some((card.x, card.y, card.w, card.h));
        }

        let sw_raw = t
            .switch_at
            .map(|s| (now.saturating_duration_since(s).as_secs_f32() / 0.26).clamp(0.0, 1.0))
            .unwrap_or(1.0);
        let sw_t = cubic_bezier_y(0.16, 1.0, 0.3, 1.0, sw_raw);
        let new_accent = accent_for(t.kind);
        let accent = if let (true, Some(pk)) = (sw_t < 0.999, t.prev_kind) {
            lerp_color(accent_for(pk), new_accent, sw_t)
        } else {
            new_accent
        };

        gfx.draw_popup_shadow(card, 8.0, pal, alpha);
        let card_bg = if pal.is_dark {
            rgba(44, 44, 44, 255)
        } else {
            rgba(255, 255, 255, 255)
        };
        gfx.fill_round(card.inset(0.5), 7.5, with_alpha(card_bg, alpha));
        let border_c = if pal.is_dark {
            rgba(255, 255, 255, 20)
        } else {
            rgba(0, 0, 0, 18)
        };
        gfx.stroke_round(card.inset(0.5), 7.5, 1.0, with_alpha(border_c, alpha));

        let badge_cx = card.x + 24.0;
        let badge_cy = card.y + gh * 0.5;
        gfx.fill_circle(badge_cx, badge_cy, 9.5, with_alpha(accent, alpha));

        let text_x = card.x + 44.0;
        let scroll_clip = Rect::new(card.x + 12.0, card.y + 4.0, card.w - 48.0, card.h - 8.0);
        gfx.push_clip(scroll_clip);

        let cur_a = alpha * sw_t;
        let cur_dy = if sw_t < 0.999 {
            12.0 * (1.0 - sw_t)
        } else {
            0.0
        };
        draw_growl_mark(
            gfx,
            t.kind,
            badge_cx,
            badge_cy + cur_dy,
            with_alpha(pal.accent_fg, cur_a),
        );
        let pair_h = th + gap + mh;
        let text_top = card.y + ((gh - pair_h) * 0.5).max(8.0) + cur_dy;
        if !t.title.is_empty() {
            gfx.draw_text(
                &t.title,
                Rect::new(text_x, text_top, text_w, th.max(18.0)),
                FontKind::BodyStrong,
                None,
                with_alpha(pal.text_primary, cur_a),
                TextAlign::Left,
                VAlign::Top,
                true,
                false,
            );
        }
        if !t.message.is_empty() {
            gfx.draw_text(
                &t.message,
                Rect::new(text_x, text_top + th + gap, text_w, mh.max(16.0)),
                FontKind::Caption,
                None,
                with_alpha(pal.text_secondary, cur_a),
                TextAlign::Left,
                VAlign::Top,
                true,
                false,
            );
        }
        gfx.pop_clip();

        let close_r = Rect::new(card.right() - 34.0, card.y + (gh - 26.0) * 0.5, 26.0, 26.0);
        let act = Action::GrowlDismiss(t.id);
        let ht = hits.hover_factor(st.hover_action.as_ref(), &act);
        if ht > 0.005 {
            gfx.fill_round(close_r, 4.0, with_alpha(pal.subtle_hover, alpha * ht));
        }
        gfx.draw_glyph('\u{E711}', close_r, 10.0, with_alpha(pal.text_secondary, alpha));
        if !t.closing {
            hits.push(close_r, act);
            active_y += gh + 8.0;
        }
    }
}
