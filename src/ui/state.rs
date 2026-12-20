use crate::bili::api::{
    CollectionKind, MediaCategory, MediaGroup, MediaItem, ParsedCollection, SearchResultItem,
};
use crate::bili::downloader::{DownloadProgressUpdate, DownloadStatus};
use crate::core::settings;
use crate::ui::anim::{Curve, GrowlStack, PopupAnim, Tween};
use crate::ui::gfx::{DecodedImage, ImageCache, Rect};
use crate::ui::text_input::InputId;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaFilter {
    All,
    Image,
    More,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchFilter {
    All,
    Collection,
    Suit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComboKind {
    Theme,
    Concurrency,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToggleId {
    SettingDownloadVideo,
    SettingDisplayMore,
    SettingCreateSubfolder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CheckId {
    DownloadVideo,
    DisplayMore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalKind {
    Search,
    Settings,
    Lightbox(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    TitleMin,
    TitleMax,
    TitleClose,
    OpenSearchModal,
    OpenSettingsModal,
    CloseModal,
    CloseModalFooter,
    ModalBackdropDismiss,
    FocusInput(InputId),
    ClearInput(InputId),
    PickQrFile,
    ParseUrl,
    MediaFilterSelect(MediaFilter),
    CardClick(usize),
    CardToggleCheck(usize),
    CardPreview(usize),
    SelectAllVisible,
    ToggleSelectCategory(MediaCategory),
    InvertSelection,
    ClearSelection,
    PickSaveDir,
    OpenSaveDir,
    ToggleDownloadVideo,
    ToggleDisplayMore,
    ToggleCreateSubfolder,
    StartDownload,
    CancelDownload,
    // Inline download list actions
    DownloadRetryTask(u64),
    DownloadOpenFile(u64),
    DownloadClearFinished,
    // Search modal actions
    SearchSubmit,
    SearchFilterSelect(SearchFilter),
    SearchRecentClick(String),
    SearchClearRecents,
    SearchPickResult(usize),
    SearchLoadMore,
    SearchBackToTop,
    // Settings modal actions
    OpenCombo(ComboKind),
    SelectCombo(ComboKind, u8),
    SettingPickDefaultDir,
    SettingToggle(ToggleId),
    SettingClearCache,
    // Lightbox actions
    LightboxPrev,
    LightboxNext,
    LightboxToggleSelect,
    // Overlays
    GrowlDismiss(u64),
    BackdropDismiss,
    Noop,
}

#[derive(Clone, Debug)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: Action,
    pub block_scroll: bool,
}

#[derive(Default)]
pub struct HitRegistry {
    pub regions: Vec<HitRegion>,
    pub input_rects: HashMap<InputId, Rect>,
    pub hover_factors: HashMap<Action, f32>,
    pub gallery_viewport: Rect,
    pub inspector_dl_viewport: Rect,
    pub search_modal_viewport: Rect,
    pub settings_modal_viewport: Rect,
}

impl HitRegistry {
    pub fn clear(&mut self) {
        self.regions.clear();
        self.input_rects.clear();
        self.hover_factors.clear();
        self.gallery_viewport = Rect::default();
        self.inspector_dl_viewport = Rect::default();
        self.search_modal_viewport = Rect::default();
        self.settings_modal_viewport = Rect::default();
    }

    pub fn sync_hover_factors(&mut self, tweens: &HashMap<Action, Tween>, now: Instant) {
        for (act, tw) in tweens {
            let v = tw.value(now);
            if v > 0.001 || tw.is_active(now) {
                self.hover_factors.insert(act.clone(), v.clamp(0.0, 1.0));
            }
        }
    }

    pub fn hover_factor(&self, hovered: Option<&Action>, act: &Action) -> f32 {
        if let Some(&v) = self.hover_factors.get(act) {
            v
        } else if hovered == Some(act) {
            1.0
        } else {
            0.0
        }
    }

    pub fn push(&mut self, rect: Rect, action: Action) {
        self.regions.push(HitRegion {
            rect,
            action,
            block_scroll: false,
        });
    }

    pub fn push_blocking(&mut self, rect: Rect, action: Action) {
        self.regions.push(HitRegion {
            rect,
            action,
            block_scroll: true,
        });
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<&Action> {
        for r in self.regions.iter().rev() {
            if r.rect.contains(x, y) {
                return Some(&r.action);
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ToggleAnim {
    pub on: bool,
    pub knob_pos: Tween,
    pub hover_t: Tween,
    pub was_hovered: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CardLiftAnim {
    pub dy: Tween,
    pub was_hovered: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CardPosAnim {
    pub x: Tween,
    pub y: Tween,
    pub w: Tween,
    pub h: f32,
    pub hover_dy: Tween,
    pub hover_t: Tween,
    pub appear: Tween,
    pub check_t: Tween,
    pub was_hovered: bool,
    pub was_checked: bool,
}

#[derive(Clone, Debug)]
pub struct ExitingCard {
    pub item: MediaItem,
    pub rel_x: f32,
    pub rel_y: f32,
    pub w: f32,
    pub h: f32,
    pub was_selected: bool,
    pub progress: Tween,
}

#[derive(Clone, Debug)]
pub struct DownloadTaskItem {
    pub id: u64,
    pub display_name: String,
    pub url: String,
    pub dest_path: PathBuf,
    pub is_video: bool,
    pub status: DownloadStatus,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed_bps: f64,
    pub error: Option<String>,
    pub display_progress: f32,
}

impl DownloadTaskItem {
    pub fn target_progress(&self) -> f32 {
        match self.status {
            DownloadStatus::Completed => 1.0,
            DownloadStatus::Queued | DownloadStatus::Cancelled => 0.0,
            DownloadStatus::Downloading | DownloadStatus::Failed => {
                if let Some(tot) = self.total {
                    if tot > 0 {
                        (self.downloaded as f32 / tot as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                } else {
                    0.0
                }
            }
        }
    }
}

pub struct ComboPopupState {
    pub open: Option<ComboKind>,
    pub last_kind: Option<ComboKind>,
    pub anchor: Rect,
    pub locked_active_idx: Option<usize>,
    pub anim: PopupAnim,
}

impl Default for ComboPopupState {
    fn default() -> Self {
        Self {
            open: None,
            last_kind: None,
            anchor: Rect::default(),
            locked_active_idx: None,
            anim: PopupAnim::default(),
        }
    }
}

impl ComboPopupState {
    pub fn set_open(&mut self, kind: Option<ComboKind>) {
        let now = Instant::now();
        self.open = kind;
        if let Some(k) = kind {
            self.last_kind = Some(k);
            self.locked_active_idx = None;
            self.anim.open_now(now);
        } else {
            self.anim.close_now(now);
        }
    }
}

pub enum AppEvent {
    QrDecoded(Result<String, String>),
    UrlParsed {
        version: u64,
        res: Result<ParsedCollection, String>,
    },
    SearchFinished {
        version: u64,
        page: u32,
        res: Result<Vec<SearchResultItem>, String>,
    },
    ImageReady(DecodedImage),
    ImageFailed(String),
    DownloadProgress(DownloadProgressUpdate),
    DownloadBatchFinished {
        total: usize,
        completed: usize,
        failed: usize,
        cancelled: bool,
    },
}

pub struct AppState {
    pub rt: tokio::runtime::Handle,
    pub evt_tx: Sender<AppEvent>,
    pub hwnd: windows::Win32::Foundation::HWND,
    pub is_dark: bool,
    pub window_active: bool,

    // Startup & UI animations
    pub page_enter_y: Tween,
    pub page_enter_alpha: Tween,
    pub startup_anim_start: Option<Instant>,
    pub toggles: HashMap<ToggleId, ToggleAnim>,
    pub checkboxes: HashMap<CheckId, (bool, Tween)>,

    // Pointer state
    pub hover_action: Option<Action>,
    pub hover_tweens: HashMap<Action, Tween>,
    pub pressed_action: Option<Action>,
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub mouse_pos: Option<(f32, f32)>,

    // Smooth scroll states
    pub gallery_scroll: f32,
    pub gallery_scroll_target: f32,
    pub gallery_scroll_max: f32,
    pub inspector_dl_scroll: f32,
    pub inspector_dl_scroll_target: f32,
    pub inspector_dl_scroll_max: f32,
    pub search_scroll: f32,
    pub search_scroll_target: f32,
    pub search_scroll_max: f32,
    pub settings_scroll: f32,
    pub settings_scroll_target: f32,
    pub settings_scroll_max: f32,

    // Parse & Download state
    pub url_text: String,
    pub save_dir_text: String,
    pub parsed: Option<ParsedCollection>,
    pub parsing: bool,
    pub parse_version: u64,
    pub parse_error: Option<String>,
    pub selected_uids: HashSet<usize>,
    pub inspected_uid: Option<usize>,
    pub display_more_resources: bool,
    pub download_video: bool,
    pub create_subfolder: bool,
    pub media_filter: MediaFilter,
    pub media_filter_indicator: Tween,
    pub pending_lazy_urls: Vec<(String, u32)>,
    pub card_pos_anims: HashMap<usize, CardPosAnim>,
    pub exiting_cards: Vec<ExitingCard>,
    pub prev_visible_uids: HashSet<usize>,
    pub last_gallery_cols: usize,
    pub gallery_layout_dirty: bool,
    pub card_enter_start: Instant,
    pub card_enter_active: bool,
    pub ring_opacity: Tween,
    pub ring_scale: Tween,
    pub empty_filter_alpha: Tween,
    pub empty_filter_was_empty: bool,
    pub empty_arrow_start: Option<Instant>,
    pub summary_text_w: Tween,
    pub summary_text_w_init: bool,

    // Embedded assets
    pub help_screenshot: Option<ID2D1Bitmap>,
    pub no_image_bmp: Option<ID2D1Bitmap>,

    // Search dialog state
    pub search_keyword: String,
    pub search_results: Vec<SearchResultItem>,
    pub search_page: u32,
    pub search_loading: bool,
    pub search_has_more: bool,
    pub search_version: u64,
    pub search_filter: SearchFilter,
    pub search_filter_indicator: Tween,
    pub search_card_pos_anims: HashMap<usize, CardPosAnim>,
    pub search_prev_visible_idxs: HashSet<usize>,
    pub search_last_cols: usize,
    pub search_layout_dirty: bool,
    pub search_enter_start: Instant,
    pub search_enter_active: bool,

    // Downloads state
    pub download_tasks: Vec<DownloadTaskItem>,
    pub downloading_batch: bool,
    pub download_cancel: Option<Arc<AtomicBool>>,
    pub next_task_id: u64,
    pub last_download_dir: PathBuf,

    // Image cache
    pub images: ImageCache,

    // Overlays
    pub modal: Option<ModalKind>,
    pub closing_modal: Option<ModalKind>,
    pub modal_anim: PopupAnim,
    pub lightbox_prev_uid: Option<usize>,
    pub lightbox_slide_dir: f32,
    pub lightbox_slide: Tween,
    pub combo_popup: ComboPopupState,
    pub growl: GrowlStack,
}

impl AppState {
    pub fn new(
        rt: tokio::runtime::Handle,
        evt_tx: Sender<AppEvent>,
        hwnd: windows::Win32::Foundation::HWND,
    ) -> Self {
        let cfg = settings::get();
        let now = Instant::now();
        Self {
            rt,
            evt_tx,
            hwnd,
            is_dark: crate::ui::theme::resolve_is_dark(),
            window_active: true,
            page_enter_y: Tween::settled(0.0),
            page_enter_alpha: Tween::settled(1.0),
            startup_anim_start: None,
            toggles: HashMap::new(),
            checkboxes: HashMap::new(),
            hover_action: None,
            hover_tweens: HashMap::new(),
            pressed_action: None,
            pointer_x: -1000.0,
            pointer_y: -1000.0,
            mouse_pos: None,
            gallery_scroll: 0.0,
            gallery_scroll_target: 0.0,
            gallery_scroll_max: 0.0,
            inspector_dl_scroll: 0.0,
            inspector_dl_scroll_target: 0.0,
            inspector_dl_scroll_max: 0.0,
            search_scroll: 0.0,
            search_scroll_target: 0.0,
            search_scroll_max: 0.0,
            settings_scroll: 0.0,
            settings_scroll_target: 0.0,
            settings_scroll_max: 0.0,
            url_text: String::new(),
            save_dir_text: cfg.save_dir.clone(),
            parsed: None,
            parsing: false,
            parse_version: 0,
            parse_error: None,
            selected_uids: HashSet::new(),
            inspected_uid: None,
            display_more_resources: cfg.display_more_default,
            download_video: cfg.download_video_default,
            create_subfolder: cfg.create_subfolder,
            media_filter: MediaFilter::All,
            media_filter_indicator: Tween::settled(0.0),
            pending_lazy_urls: Vec::new(),
            card_pos_anims: HashMap::new(),
            exiting_cards: Vec::new(),
            prev_visible_uids: HashSet::new(),
            last_gallery_cols: 0,
            gallery_layout_dirty: false,
            card_enter_start: now - Duration::from_secs(2),
            card_enter_active: false,
            ring_opacity: Tween::settled(0.0),
            ring_scale: Tween::settled(0.86),
            empty_filter_alpha: Tween::settled(0.0),
            empty_filter_was_empty: false,
            empty_arrow_start: None,
            summary_text_w: Tween::settled(0.0),
            summary_text_w_init: false,
            help_screenshot: None,
            no_image_bmp: None,
            search_keyword: String::new(),
            search_results: Vec::new(),
            search_page: 0,
            search_loading: false,
            search_has_more: true,
            search_version: 0,
            search_filter: SearchFilter::All,
            search_filter_indicator: Tween::settled(0.0),
            search_card_pos_anims: HashMap::new(),
            search_prev_visible_idxs: HashSet::new(),
            search_last_cols: 0,
            search_layout_dirty: false,
            search_enter_start: now - Duration::from_secs(2),
            search_enter_active: false,
            download_tasks: Vec::new(),
            downloading_batch: false,
            download_cancel: None,
            next_task_id: 1,
            last_download_dir: PathBuf::from(cfg.save_dir),
            images: ImageCache::new(360),
            modal: None,
            closing_modal: None,
            modal_anim: PopupAnim::default(),
            lightbox_prev_uid: None,
            lightbox_slide_dir: 1.0,
            lightbox_slide: Tween::settled(1.0),
            combo_popup: ComboPopupState::default(),
            growl: GrowlStack::default(),
        }
    }

    pub fn visible_media_items(&self) -> Vec<&MediaItem> {
        let Some(ref col) = self.parsed else {
            return Vec::new();
        };
        col.items
            .iter()
            .filter(|item| match self.media_filter {
                MediaFilter::All => self.display_more_resources || !item.category.is_more(),
                MediaFilter::Image => item.category.group() == MediaGroup::Image,
                MediaFilter::More => item.category.group() == MediaGroup::More,
            })
            .collect()
    }

    pub fn visible_search_results(&self) -> Vec<(usize, &SearchResultItem)> {
        self.search_results
            .iter()
            .enumerate()
            .filter(|(_, item)| match self.search_filter {
                SearchFilter::All => true,
                SearchFilter::Collection => item.kind == CollectionKind::Collection,
                SearchFilter::Suit => item.kind == CollectionKind::Suit,
            })
            .collect()
    }

    pub fn selected_has_any_video(&self) -> bool {
        let Some(ref col) = self.parsed else {
            return false;
        };
        col.items
            .iter()
            .any(|i| self.selected_uids.contains(&i.uid) && i.has_video && i.video_url.is_some())
    }

    pub fn step_smooth_scroll_and_bars(&mut self, dt_sec: f32) -> bool {
        let dt = dt_sec.clamp(0.001, 0.05);
        let factor = 1.0 - (-18.0 * dt).exp();
        let mut active = false;

        for (cur, target, max_v) in [
            (&mut self.gallery_scroll, &mut self.gallery_scroll_target, self.gallery_scroll_max),
            (
                &mut self.inspector_dl_scroll,
                &mut self.inspector_dl_scroll_target,
                self.inspector_dl_scroll_max,
            ),
            (&mut self.search_scroll, &mut self.search_scroll_target, self.search_scroll_max),
            (
                &mut self.settings_scroll,
                &mut self.settings_scroll_target,
                self.settings_scroll_max,
            ),
        ] {
            *target = target.clamp(0.0, max_v);
            let diff = *target - *cur;
            if diff.abs() <= 0.35 {
                *cur = *target;
            } else {
                *cur = (*cur + diff * factor).clamp(0.0, max_v);
                active = true;
            }
        }

        let bar_factor = 1.0 - (-14.0 * dt).exp();
        for t in &mut self.download_tasks {
            let tgt = t.target_progress();
            let diff = tgt - t.display_progress;
            if diff.abs() <= 0.002 {
                t.display_progress = tgt;
            } else {
                t.display_progress += diff * bar_factor;
                active = true;
            }
        }

        active
    }

    pub fn show_modal(&mut self, kind: ModalKind) {
        let now = Instant::now();
        self.closing_modal = None;
        self.modal = Some(kind);
        self.modal_anim.open_now(now);
        self.combo_popup.set_open(None);
    }

    pub fn close_modal(&mut self) {
        if let Some(prev) = self.modal.take() {
            self.closing_modal = Some(prev);
            self.modal_anim.close_now(Instant::now());
            self.combo_popup.set_open(None);
        }
    }

    pub fn toggle_anim_values(
        &mut self,
        id: ToggleId,
        on: bool,
        hovered: bool,
        now: Instant,
    ) -> (f32, f32) {
        let entry = self.toggles.entry(id).or_insert_with(|| ToggleAnim {
            on,
            knob_pos: Tween::settled(if on { 1.0 } else { 0.0 }),
            hover_t: Tween::settled(if hovered { 1.0 } else { 0.0 }),
            was_hovered: hovered,
        });
        if entry.on != on {
            let cur = entry.knob_pos.value(now);
            entry.on = on;
            entry.knob_pos =
                Tween::new(cur, if on { 1.0 } else { 0.0 }, 0, 170, Curve::FluentEaseOut);
        }
        if entry.was_hovered != hovered {
            let cur = entry.hover_t.value(now);
            entry.was_hovered = hovered;
            entry.hover_t = Tween::new(
                cur,
                if hovered { 1.0 } else { 0.0 },
                0,
                120,
                Curve::FluentEaseOut,
            );
        }
        (entry.knob_pos.value(now), entry.hover_t.value(now))
    }

    pub fn set_hover_action(&mut self, next: Option<Action>, now: Instant) {
        if self.hover_action == next {
            return;
        }
        if let Some(prev) = self.hover_action.take() {
            if prev != Action::Noop {
                let cur = self
                    .hover_tweens
                    .get(&prev)
                    .map(|t| t.value(now))
                    .unwrap_or(1.0);
                self.hover_tweens
                    .insert(prev, Tween::new(cur, 0.0, 0, 120, Curve::EaseInOut));
            }
        }
        if let Some(ref act) = next {
            if *act != Action::Noop {
                let cur = self
                    .hover_tweens
                    .get(act)
                    .map(|t| t.value(now))
                    .unwrap_or(0.0);
                self.hover_tweens
                    .insert(act.clone(), Tween::new(cur, 1.0, 0, 120, Curve::EaseInOut));
            }
        }
        self.hover_action = next;
    }

    pub fn prune_settled_hover_tweens(&mut self, now: Instant) {
        self.hover_tweens.retain(|act, tw| {
            tw.is_active(now) || (tw.to > 0.5 && self.hover_action.as_ref() == Some(act))
        });
    }

    pub fn has_blocking_overlay(&self) -> bool {
        self.modal.is_some() || self.combo_popup.open.is_some()
    }

    pub fn any_startup_animating(&self, now: Instant) -> bool {
        self.startup_anim_start
            .is_some_and(|t0| now.saturating_duration_since(t0) < Duration::from_millis(600))
    }

    pub fn any_hover_animating(&self, now: Instant) -> bool {
        self.hover_tweens.values().any(|t| t.is_active(now))
    }

    pub fn any_toggle_animating(&self, now: Instant) -> bool {
        self.toggles
            .values()
            .any(|t| t.knob_pos.is_active(now) || t.hover_t.is_active(now))
    }

    pub fn checkbox_anim_value(&mut self, id: CheckId, checked: bool, now: Instant) -> f32 {
        let entry = self
            .checkboxes
            .entry(id)
            .or_insert_with(|| (checked, Tween::settled(if checked { 1.0 } else { 0.0 })));
        if entry.0 != checked {
            let cur = entry.1.value(now);
            entry.0 = checked;
            entry.1 = Tween::new(
                cur,
                if checked { 1.0 } else { 0.0 },
                0,
                if checked { 210 } else { 140 },
                if checked {
                    Curve::FluentEaseOut
                } else {
                    Curve::FastExit
                },
            );
        }
        entry.1.value(now).clamp(0.0, 1.0)
    }

    pub fn any_checkbox_animating(&self, now: Instant) -> bool {
        self.checkboxes.values().any(|(_, tw)| tw.is_active(now))
    }

    pub fn any_card_lift_animating(&self, now: Instant) -> bool {
        let is_pos_active = |c: &CardPosAnim| {
            c.x.is_active(now)
                || c.y.is_active(now)
                || c.w.is_active(now)
                || c.hover_dy.is_active(now)
                || c.hover_t.is_active(now)
                || c.appear.is_active(now)
                || c.check_t.is_active(now)
        };
        self.card_pos_anims.values().any(is_pos_active)
            || self.search_card_pos_anims.values().any(is_pos_active)
            || self.exiting_cards.iter().any(|c| c.progress.is_active(now))
    }
}
