use crate::ui::gfx::{FontKind, Gfx, Rect, TextAlign, VAlign};
use crate::ui::state::{Action, HitRegistry};
use crate::ui::text_input::{InputId, NativeEditHost};
use crate::ui::theme::{lerp_color, rgba, with_alpha, ThemePalette};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnStyle {
    Standard,
    Accent,
    Subtle,
    Danger,
}

#[allow(clippy::too_many_arguments)]
pub fn draw_button(
    gfx: &mut Gfx,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    rect: Rect,
    label: &str,
    icon: Option<char>,
    style: BtnStyle,
    enabled: bool,
    hovered: Option<&Action>,
    pressed: Option<&Action>,
    action: Action,
    radius: f32,
) {
    draw_button_corners(
        gfx,
        hits,
        pal,
        rect,
        label,
        icon,
        style,
        enabled,
        hovered,
        pressed,
        action,
        (radius, radius, radius, radius),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_button_corners(
    gfx: &mut Gfx,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    rect: Rect,
    label: &str,
    icon: Option<char>,
    style: BtnStyle,
    enabled: bool,
    hovered: Option<&Action>,
    pressed: Option<&Action>,
    action: Action,
    corners: (f32, f32, f32, f32),
) {
    let is_prs = enabled && pressed == Some(&action);
    let ht = if enabled {
        hits.hover_factor(hovered, &action)
    } else {
        0.0
    };

    let (bg, fg) = match style {
        BtnStyle::Accent => {
            if !enabled {
                (pal.control_disabled, pal.text_disabled)
            } else if is_prs {
                (pal.accent_pressed, with_alpha(pal.accent_fg, 0.70))
            } else {
                (lerp_color(pal.accent, pal.accent_hover, ht), pal.accent_fg)
            }
        }
        BtnStyle::Subtle => {
            let b = if !enabled {
                with_alpha(pal.subtle_hover, 0.0)
            } else if is_prs {
                pal.subtle_pressed
            } else {
                with_alpha(pal.subtle_hover, ht)
            };
            (
                b,
                if !enabled {
                    pal.text_disabled
                } else if is_prs {
                    pal.text_secondary
                } else {
                    pal.text_primary
                },
            )
        }
        BtnStyle::Danger => (
            if !enabled {
                pal.control_disabled
            } else if is_prs {
                pal.control_pressed
            } else {
                lerp_color(pal.control_bg, pal.danger_bg, ht)
            },
            if !enabled {
                pal.text_disabled
            } else if is_prs {
                with_alpha(pal.danger_fg, 0.75)
            } else {
                pal.danger_fg
            },
        ),
        BtnStyle::Standard => (
            if !enabled {
                pal.control_disabled
            } else if is_prs {
                pal.control_pressed
            } else {
                lerp_color(pal.control_bg, pal.control_hover, ht)
            },
            if !enabled {
                pal.text_disabled
            } else if is_prs {
                pal.text_secondary
            } else {
                pal.text_primary
            },
        ),
    };

    let uniform_rad = (corners.0 - corners.1).abs() < 0.05
        && (corners.0 - corners.2).abs() < 0.05
        && (corners.0 - corners.3).abs() < 0.05;
    if style == BtnStyle::Subtle {
        if uniform_rad {
            gfx.fill_round(rect, corners.0, bg);
        } else {
            gfx.fill_round_corners(rect, corners.0, corners.1, corners.2, corners.3, bg);
        }
    } else if uniform_rad {
        let radius = corners.0;
        if style == BtnStyle::Accent {
            gfx.fill_round(rect, radius, bg);
            if enabled && !is_prs {
                gfx.stroke_accent_elevation(rect, radius, pal);
            } else if !enabled {
                gfx.stroke_round(rect, radius, 1.0, pal.control_border);
            }
        } else {
            gfx.fill_round(rect.inset(0.5), (radius - 0.5).max(0.0), bg);
            if is_prs || !enabled {
                gfx.stroke_round(rect, radius, 1.0, pal.control_border);
            } else {
                gfx.stroke_control_elevation(rect, radius, pal);
            }
        }
    } else if style == BtnStyle::Accent {
        gfx.fill_round_corners(rect, corners.0, corners.1, corners.2, corners.3, bg);
        if enabled && !is_prs {
            gfx.stroke_elevation_corners(rect, corners, true, pal);
        } else if !enabled {
            gfx.stroke_round_corners(
                rect,
                corners.0,
                corners.1,
                corners.2,
                corners.3,
                1.0,
                pal.control_border,
            );
        }
    } else {
        let il = if corners.0 > 0.05 || corners.3 > 0.05 {
            0.5
        } else {
            0.0
        };
        let ir_pad = if corners.1 > 0.05 || corners.2 > 0.05 {
            0.5
        } else {
            0.0
        };
        let ir = Rect::new(
            rect.x + il,
            rect.y + 0.5,
            (rect.w - il - ir_pad).max(0.0),
            (rect.h - 1.0).max(0.0),
        );
        gfx.fill_round_corners(
            ir,
            (corners.0 - 0.5).max(0.0),
            (corners.1 - 0.5).max(0.0),
            (corners.2 - 0.5).max(0.0),
            (corners.3 - 0.5).max(0.0),
            bg,
        );
        if is_prs || !enabled {
            gfx.stroke_round_corners(
                rect,
                corners.0,
                corners.1,
                corners.2,
                corners.3,
                1.0,
                pal.control_border,
            );
        } else {
            gfx.stroke_elevation_corners(rect, corners, false, pal);
        }
    }

    match (icon, label.is_empty()) {
        (Some(ch), true) => {
            gfx.draw_glyph(ch, rect, 14.0, fg);
        }
        (Some(ch), false) => {
            let (tw, _) = gfx.measure_text(label, FontKind::Body, None, rect.w - 28.0, false);
            let total = 14.0 + 8.0 + tw;
            let start_x = rect.x + ((rect.w - total) * 0.5).max(10.0);
            gfx.draw_glyph(ch, Rect::new(start_x, rect.y, 14.0, rect.h), 13.0, fg);
            gfx.draw_text(
                label,
                Rect::new(
                    start_x + 22.0,
                    rect.y,
                    (rect.right() - start_x - 26.0).max(10.0),
                    rect.h,
                ),
                FontKind::Body,
                None,
                fg,
                TextAlign::Left,
                VAlign::Center,
                false,
                true,
            );
        }
        (None, false) => {
            gfx.draw_text(
                label,
                rect.inset(4.0),
                FontKind::Body,
                None,
                fg,
                TextAlign::Center,
                VAlign::Center,
                false,
                true,
            );
        }
        (None, true) => {}
    }

    if enabled {
        hits.push(rect, action);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_toggle_switch(
    gfx: &mut Gfx,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    rect: Rect,
    pos: f32,
    hover_t: f32,
    label: &str,
    enabled: bool,
    pressed: Option<&Action>,
    action: Action,
) {
    let pos = pos.clamp(0.0, 1.0);
    let hover_t = if enabled { hover_t.clamp(0.0, 1.0) } else { 0.0 };
    let is_prs = enabled && pressed == Some(&action);
    let track_w = 40.0;
    let track_h = 20.0;
    let track = Rect::new(
        rect.right() - track_w,
        rect.y + (rect.h - track_h) * 0.5,
        track_w,
        track_h,
    );
    if !label.is_empty() {
        gfx.draw_text(
            label,
            Rect::new(rect.x, rect.y, (track.x - rect.x - 12.0).max(20.0), rect.h),
            FontKind::Body,
            None,
            if enabled {
                pal.text_primary
            } else {
                pal.text_disabled
            },
            TextAlign::Right,
            VAlign::Center,
            false,
            false,
        );
    }

    let off_bg = if !enabled {
        pal.control_disabled
    } else if is_prs {
        pal.control_pressed
    } else {
        lerp_color(pal.control_alt_bg, pal.subtle_hover, hover_t)
    };
    let on_bg = if !enabled {
        pal.control_disabled
    } else if is_prs {
        pal.accent_pressed
    } else {
        lerp_color(pal.accent, pal.accent_hover, hover_t)
    };
    let track_bg = lerp_color(off_bg, on_bg, pos);
    gfx.fill_round(track.inset(0.5), 9.5, track_bg);
    if pos < 0.999 || !enabled {
        let border_c = if enabled {
            with_alpha(pal.control_strong_border, 1.0 - pos)
        } else {
            pal.text_disabled
        };
        gfx.stroke_round(track, 10.0, 1.0, border_c);
    }

    let cy = track.y + 10.0;
    let off_knob = lerp_color(pal.text_secondary, pal.text_primary, hover_t * 0.5);
    let knob_col = if enabled {
        lerp_color(off_knob, pal.accent_fg, pos)
    } else {
        pal.text_disabled
    };
    if is_prs {
        let w = 17.0f32;
        let h = 14.0f32;
        let min_x = track.x + 3.0;
        let max_x = track.right() - 3.0 - w;
        let kx = min_x + (max_x - min_x) * pos;
        gfx.fill_round(Rect::new(kx, cy - h * 0.5, w, h), h * 0.5, knob_col);
    } else {
        let rad = 6.0 + 1.0 * hover_t;
        let cx = (track.x + 10.0) + (track.w - 20.0) * pos;
        gfx.fill_circle(cx, cy, rad, knob_col);
    }

    if enabled {
        hits.push(rect, action);
    }
}

/// WinUI 3 CheckBox (20x20 rounded 4px box + pop + progressive vector checkmark + label)
#[allow(clippy::too_many_arguments)]
pub fn draw_checkbox(
    gfx: &mut Gfx,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    rect: Rect,
    checked: bool,
    check_t: f32,
    enabled: bool,
    label: &str,
    hovered: Option<&Action>,
    pressed: Option<&Action>,
    action: Action,
) {
    let ht = if enabled {
        hits.hover_factor(hovered, &action)
    } else {
        0.0
    };
    let is_prs = enabled && pressed == Some(&action);
    let ct = check_t.clamp(0.0, 1.0);

    let box_sz = 20.0f32;
    let base_cx = rect.x + box_sz * 0.5;
    let base_cy = rect.y + rect.h * 0.5;
    let pop = if enabled && checked {
        1.0 + 0.12 * (std::f32::consts::PI * ct).sin()
    } else {
        1.0
    };
    let sz = box_sz * pop;
    let bx = Rect::new(base_cx - sz * 0.5, base_cy - sz * 0.5, sz, sz);

    let alt_hover = if pal.is_dark {
        rgba(0xFF, 0xFF, 0xFF, 0x0B)
    } else {
        rgba(0x00, 0x00, 0x00, 0x09)
    };
    let alt_pressed = if pal.is_dark {
        rgba(0xFF, 0xFF, 0xFF, 0x12)
    } else {
        rgba(0x00, 0x00, 0x00, 0x0E)
    };
    let unchecked_bg = if !enabled {
        pal.control_disabled
    } else if is_prs {
        alt_pressed
    } else {
        lerp_color(pal.control_alt_bg, alt_hover, ht)
    };
    let checked_bg = if !enabled {
        pal.control_disabled
    } else if is_prs {
        pal.accent_pressed
    } else {
        lerp_color(pal.accent, pal.accent_hover, ht)
    };
    gfx.fill_round(bx.inset(0.5), (4.0 * pop - 0.5).max(0.0), lerp_color(unchecked_bg, checked_bg, ct));

    if ct < 0.99 || (!enabled && !checked) {
        let bd_base = if !enabled {
            pal.text_disabled
        } else if is_prs {
            with_alpha(pal.control_strong_border, 0.75)
        } else {
            lerp_color(pal.control_strong_border, pal.text_primary, ht * 0.35)
        };
        let bd_a = if enabled { 1.0 - ct } else { 1.0 };
        gfx.stroke_round(bx, 4.0 * pop, 1.0, with_alpha(bd_base, bd_a));
    }

    let stroke_p = ((ct - 0.14) / 0.86).clamp(0.0, 1.0);
    if stroke_p > 0.01 {
        let mark_base = if !enabled {
            pal.text_disabled
        } else if is_prs {
            with_alpha(pal.accent_fg, 0.70)
        } else {
            pal.accent_fg
        };
        let mark_c = with_alpha(mark_base, stroke_p.min(0.35) / 0.35);
        let p0 = (base_cx - 4.4 * pop, base_cy + 0.2 * pop);
        let p1 = (base_cx - 1.3 * pop, base_cy + 3.3 * pop);
        let p2 = (base_cx + 4.7 * pop, base_cy - 3.1 * pop);
        let s1 = (stroke_p / 0.38).clamp(0.0, 1.0);
        let m1 = (p0.0 + (p1.0 - p0.0) * s1, p0.1 + (p1.1 - p0.1) * s1);
        gfx.draw_line_round(p0, m1, 1.8, mark_c);
        if stroke_p > 0.38 {
            let s2 = ((stroke_p - 0.38) / 0.62).clamp(0.0, 1.0);
            let m2 = (p1.0 + (p2.0 - p1.0) * s2, p1.1 + (p2.1 - p1.1) * s2);
            gfx.draw_line_round(p1, m2, 1.8, mark_c);
        }
    }

    if !label.is_empty() {
        gfx.draw_text(
            label,
            Rect::new(
                rect.x + box_sz + 8.0,
                rect.y - 1.5,
                (rect.w - box_sz - 8.0).max(16.0),
                rect.h,
            ),
            FontKind::Body,
            None,
            if enabled {
                pal.text_primary
            } else {
                pal.text_disabled
            },
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
    }

    if enabled {
        hits.push(rect, action);
    }
}

/// WinUI 3 ProgressBar (1px subtle rail + 3px rounded accent fill pill)
pub fn draw_progress_bar(
    gfx: &Gfx,
    pal: &ThemePalette,
    rect: Rect,
    progress: Option<f32>,
    accent_color: Option<D2D1_COLOR_F>,
    elapsed_sec: f32,
) {
    let rail_y = rect.y + (rect.h - 1.0) * 0.5;
    gfx.fill_round(
        Rect::new(rect.x, rail_y, rect.w, 1.0),
        0.5,
        with_alpha(pal.control_strong_border, 0.45),
    );
    let track_h = 3.0f32;
    let ty = rect.y + (rect.h - track_h) * 0.5;

    let fill_col = accent_color.unwrap_or(pal.accent);
    if let Some(p) = progress {
        let p = p.clamp(0.0, 1.0);
        if p > 0.002 {
            let fill = Rect::new(rect.x, ty, (rect.w * p).max(3.0), track_h);
            gfx.fill_round(fill, 1.5, fill_col);
        }
    } else {
        // Indeterminate WinUI 3 sweeping pill
        let t = (elapsed_sec * 0.85).fract();
        let seg_w = (rect.w * 0.34).max(28.0);
        let x0 = rect.x - seg_w + (rect.w + seg_w) * t;
        let clamped_l = x0.max(rect.x);
        let clamped_r = (x0 + seg_w).min(rect.right());
        if clamped_r > clamped_l + 1.0 {
            gfx.fill_round(
                Rect::new(clamped_l, ty, clamped_r - clamped_l, track_h),
                1.5,
                fill_col,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text_box(
    gfx: &mut Gfx,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    edit_host: &mut NativeEditHost,
    id: InputId,
    rect: Rect,
    text: &str,
    placeholder: &str,
    right_icon: Option<char>,
    clear_action: Option<Action>,
    hovered: Option<&Action>,
) {
    let focused = edit_host.active == Some(id);
    let focus_act = Action::FocusInput(id);
    let ht = hits.hover_factor(hovered, &focus_act);

    let bg = if focused {
        if pal.is_dark {
            rgba(0x1E, 0x1E, 0x1E, 0xB3)
        } else {
            rgba(0xFF, 0xFF, 0xFF, 0xFF)
        }
    } else {
        lerp_color(pal.control_bg, pal.control_hover, ht)
    };

    gfx.fill_round(rect.inset(0.5), 3.5, bg);

    if focused {
        gfx.stroke_round(rect, 4.0, 1.0, pal.control_border);
        let bar = Rect::new(rect.x + 0.5, rect.bottom() - 2.0, rect.w - 1.0, 2.0);
        gfx.fill_round_corners(bar, 0.0, 0.0, 3.5, 3.5, pal.accent);
    } else {
        gfx.stroke_textbox_elevation(rect, 4.0, pal);
    }

    let mut right_reserve = 8.0f32;
    if let Some(icon_ch) = right_icon {
        let ir = Rect::new(rect.right() - right_reserve - 18.0, rect.y, 18.0, rect.h);
        gfx.draw_glyph(icon_ch, ir, 12.0, pal.text_secondary);
        right_reserve += 22.0;
    }

    let live_focused_txt = if focused {
        Some(edit_host.get_text())
    } else {
        None
    };
    let display_src: &str = live_focused_txt.as_deref().unwrap_or(text);
    if focused && !display_src.is_empty() {
        if let Some(c_act) = clear_action {
            let cr = Rect::new(
                rect.right() - right_reserve - 22.0,
                rect.y + 3.0,
                22.0,
                rect.h - 6.0,
            );
            let c_ht = hits.hover_factor(hovered, &c_act);
            if c_ht > 0.005 {
                gfx.fill_round(cr, 3.0, with_alpha(pal.subtle_hover, c_ht));
            }
            gfx.draw_glyph('\u{E711}', cr, 10.0, pal.text_secondary);
            hits.push(cr, c_act);
            right_reserve += 24.0;
        }
    }

    let inner = Rect::new(
        rect.x + 10.0,
        rect.y + 4.0,
        (rect.w - 10.0 - right_reserve).max(12.0),
        (rect.h - 8.0).max(16.0),
    );
    hits.input_rects.insert(id, inner);

    if focused {
        edit_host.position_only(Rect::new(
            inner.x,
            rect.y + (rect.h - 19.0) * 0.5,
            inner.w,
            19.0,
        ));
        let (sel_s, sel_e) = edit_host.get_selection();
        edit_host.last_scroll_x = gfx.draw_editable_text(
            display_src,
            placeholder,
            inner,
            sel_s,
            sel_e,
            edit_host.caret_visible,
            pal,
        );
    } else if text.is_empty() {
        gfx.draw_text(
            placeholder,
            inner,
            FontKind::Body,
            None,
            pal.text_secondary,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
    } else {
        gfx.draw_text(
            text,
            inner,
            FontKind::Body,
            None,
            pal.text_primary,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
    }

    hits.push(
        Rect::new(
            rect.x,
            rect.y,
            (rect.w - right_reserve - 2.0).max(10.0),
            rect.h,
        ),
        focus_act,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_settings_card_frame(
    gfx: &mut Gfx,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    rect: Rect,
    icon: char,
    title: &str,
    desc: &str,
    control_w: f32,
    click_action: Option<Action>,
    hovered: Option<&Action>,
) {
    let ht = click_action
        .as_ref()
        .map(|a| hits.hover_factor(hovered, a))
        .unwrap_or(0.0);
    let bg = lerp_color(pal.card_bg, pal.control_hover, ht);
    gfx.fill_round(rect.inset(0.5), 3.5, bg);
    gfx.stroke_round(rect, 4.0, 1.0, pal.card_border);

    gfx.draw_glyph(
        icon,
        Rect::new(rect.x + 16.0, rect.y, 20.0, rect.h),
        18.0,
        pal.text_primary,
    );
    let text_x = rect.x + 52.0;
    let text_w = (rect.w - 52.0 - control_w - 20.0).max(60.0);
    if desc.is_empty() {
        gfx.draw_text(
            title,
            Rect::new(text_x, rect.y, text_w, rect.h),
            FontKind::Body,
            None,
            pal.text_primary,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
    } else {
        let pair_top = rect.y + (rect.h - 38.0) * 0.5;
        gfx.draw_text(
            title,
            Rect::new(text_x, pair_top, text_w, 20.0),
            FontKind::Body,
            None,
            pal.text_primary,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        gfx.draw_text(
            desc,
            Rect::new(text_x, pair_top + 21.0, text_w, 17.0),
            FontKind::Caption,
            None,
            pal.text_secondary,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
    }
    if let Some(act) = click_action {
        gfx.draw_glyph(
            '\u{E76C}',
            Rect::new(rect.right() - 28.0, rect.y, 16.0, rect.h),
            11.0,
            pal.text_secondary,
        );
        hits.push(rect, act);
    }
}

pub fn draw_badge(
    gfx: &mut Gfx,
    rect: Rect,
    text: &str,
    bg: D2D1_COLOR_F,
    fg: D2D1_COLOR_F,
    radius: f32,
) {
    gfx.fill_round(rect, radius, bg);
    gfx.draw_text(
        text,
        rect.inset(2.0),
        FontKind::CaptionStrong,
        None,
        fg,
        TextAlign::Center,
        VAlign::Center,
        false,
        false,
    );
}

/// Authentic WinUI 3 thin overlay scrollbar thumb (expands on gutter hover)
pub fn draw_scrollbar(
    gfx: &Gfx,
    pal: &ThemePalette,
    viewport: Rect,
    scroll: f32,
    scroll_max: f32,
    mouse_pos: Option<(f32, f32)>,
) {
    if scroll_max <= 1.0 || viewport.h <= 40.0 {
        return;
    }
    let gutter = Rect::new(viewport.right() - 14.0, viewport.y, 14.0, viewport.h);
    let hovered = mouse_pos.is_some_and(|(mx, my)| gutter.contains(mx, my));
    let track_h = (viewport.h - 12.0).max(20.0);
    let total_h = viewport.h + scroll_max;
    let thumb_h = ((viewport.h / total_h) * track_h).clamp(28.0, track_h);
    let ratio = (scroll / scroll_max).clamp(0.0, 1.0);
    let thumb_y = viewport.y + 6.0 + ratio * (track_h - thumb_h);
    if hovered {
        let track = Rect::new(viewport.right() - 10.0, viewport.y + 4.0, 8.0, viewport.h - 8.0);
        let track_col = if pal.is_dark {
            rgba(0xFF, 0xFF, 0xFF, 0x0C)
        } else {
            rgba(0x00, 0x00, 0x00, 0x08)
        };
        gfx.fill_round(track, 4.0, track_col);
        let thumb = Rect::new(viewport.right() - 9.0, thumb_y, 6.0, thumb_h);
        gfx.fill_round(thumb, 3.0, with_alpha(pal.text_secondary, 0.72));
    } else {
        let thumb = Rect::new(viewport.right() - 5.5, thumb_y, 3.0, thumb_h);
        gfx.fill_round(thumb, 1.5, with_alpha(pal.text_tertiary, 0.50));
    }
}

/// WinUI 3 Segmented Control with sliding active indicator + bottom accent pill
#[allow(clippy::too_many_arguments)]
pub fn draw_segmented_control(
    gfx: &mut Gfx,
    hits: &mut HitRegistry,
    pal: &ThemePalette,
    rect: Rect,
    labels: &[&str],
    active_idx: usize,
    indicator_pos: f32,
    hovered: Option<&Action>,
    actions: &[Action],
) {
    let n = labels.len().max(1);
    gfx.fill_round(rect.inset(0.5), 3.5, pal.control_alt_bg);
    gfx.stroke_round(rect, 4.0, 1.0, pal.seg_border);

    let seg_w = rect.w / n as f32;
    for (i, act) in actions.iter().enumerate().take(n) {
        if i != active_idx {
            let ht = hits.hover_factor(hovered, act);
            if ht > 0.005 {
                let sr = Rect::new(rect.x + i as f32 * seg_w, rect.y, seg_w, rect.h);
                gfx.fill_round(sr.inset(3.0), 3.0, with_alpha(pal.subtle_hover, ht));
            }
        }
    }

    let sel_r = Rect::new(
        rect.x + indicator_pos.clamp(0.0, (n - 1) as f32) * seg_w,
        rect.y,
        seg_w,
        rect.h,
    );
    let sel_bg = if pal.is_dark {
        pal.control_bg
    } else {
        rgba(0xFF, 0xFF, 0xFF, 0xF0)
    };
    gfx.fill_round(sel_r.inset(0.5), 3.5, sel_bg);
    gfx.stroke_control_elevation(sel_r, 4.0, pal);

    let pill_w = 16.0f32;
    let pill_r = Rect::new(sel_r.cx() - pill_w * 0.5, rect.bottom() - 3.5, pill_w, 3.0);
    gfx.fill_round(pill_r, 1.5, pal.accent);

    for (i, (&lbl, act)) in labels.iter().zip(actions.iter()).enumerate() {
        let sr = Rect::new(rect.x + i as f32 * seg_w, rect.y, seg_w, rect.h);
        let is_act = i == active_idx;
        let ht = if is_act {
            1.0
        } else {
            hits.hover_factor(hovered, act)
        };
        let fg = lerp_color(pal.text_secondary, pal.text_primary, ht);
        gfx.draw_text(
            lbl,
            sr.inset(4.0),
            FontKind::CaptionStrong,
            Some(12.5),
            fg,
            TextAlign::Center,
            VAlign::Center,
            false,
            true,
        );
        hits.push(sr, act.clone());
    }
}
