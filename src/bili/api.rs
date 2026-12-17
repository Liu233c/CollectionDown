use crate::bili::http_client;
use futures_util::future::join_all;
use serde_json::Value;
use std::collections::HashSet;
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectionKind {
    Collection, // 收藏集
    Suit,       // 个性装扮
}

impl CollectionKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Collection => "收藏集",
            Self::Suit => "个性装扮",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardLayoutStyle {
    Portrait, // 标准竖图 / 方形主图 (2-4 列, cover)
    Wide,     // 横幅 / 条状图 (1-2 列, contain)
    Sticker,  // 紧凑方形贴纸 / 图标 (4-7 列, contain)
    Video,    // 纯视频 (抽卡动画等)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaGroup {
    Image, // 默认主图（典藏卡/奖励/封面/空间头图/主页背景）
    Emoji, // 表情包（默认展示）
    More,  // 更多类型资源（勾选或切到「更多」标签后展示，滚动懒加载）
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaCategory {
    Card,          // 典藏卡
    Reward,        // 集齐奖励卡
    Cover,         // 封面图
    SpaceBg,       // 空间头图（竖屏 + 横屏）
    Skin,          // 个人主页背景
    Emoji,         // 表情包
    // 更多 - 个性装扮
    FanCard,       // 粉丝卡片
    CardBg,        // 评论背景
    Pendant,       // 头像挂件
    Loading,       // 加载动画
    PlayIcon,      // 进度条图标
    Thumbup,       // 点赞动画
    SkinUi,        // 主题全套 UI
    // 更多 - 收藏集
    CollectChain,  // 阶梯 / 连携集齐奖励
    CollectReward, // 集齐奖励非卡片项
    SplashBg,      // 开屏与奖励空间背景
    UpgradeCover,  // 进阶 / 升级卡封面
    DrawAnim,      // 抽卡动画
}

impl MediaCategory {
    pub fn group(self) -> MediaGroup {
        match self {
            Self::Card | Self::Reward | Self::Cover | Self::SpaceBg | Self::Skin => {
                MediaGroup::Image
            }
            Self::Emoji => MediaGroup::Emoji,
            _ => MediaGroup::More,
        }
    }

    pub fn is_more(self) -> bool {
        self.group() == MediaGroup::More
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Card => "典藏卡",
            Self::Reward => "集齐奖励",
            Self::Cover => "封面图",
            Self::SpaceBg => "空间头图",
            Self::Skin => "主页背景",
            Self::Emoji => "表情包",
            Self::FanCard => "粉丝卡片",
            Self::CardBg => "评论背景",
            Self::Pendant => "头像挂件",
            Self::Loading => "加载动画",
            Self::PlayIcon => "进度条",
            Self::Thumbup => "点赞动画",
            Self::SkinUi => "主题 UI",
            Self::CollectChain => "阶梯奖励",
            Self::CollectReward => "集齐奖励项",
            Self::SplashBg => "开屏 / 空间背景",
            Self::UpgradeCover => "进阶卡封面",
            Self::DrawAnim => "抽卡动画",
        }
    }
}

#[derive(Clone, Debug)]
pub struct MediaItem {
    pub uid: usize,
    pub name: String,
    pub image_url: String,
    pub width: u32,
    pub height: u32,
    pub has_video: bool,
    pub video_url: Option<String>,
    pub only_video: bool,
    pub is_animated: bool,
    pub category: MediaCategory,
    pub style: CardLayoutStyle,
}

impl MediaItem {
    pub fn type_label(&self) -> &'static str {
        if self.only_video {
            "仅视频"
        } else if self.has_video {
            "图片和视频"
        } else if self.is_animated {
            "动图"
        } else {
            "仅图片"
        }
    }
}

#[derive(Clone, Debug)]
pub struct ParsedCollection {
    pub title: String,
    pub kind: CollectionKind,
    pub source_id: String,
    pub resolved_url: String,
    pub items: Vec<MediaItem>,
}

#[derive(Clone, Debug)]
pub struct SearchResultItem {
    pub name: String,
    pub cover_url: String,
    pub kind: CollectionKind,
    pub jump_link: String,
    pub item_id: i64,
}

pub async fn search_mall(keyword: &str, page: u32) -> Result<Vec<SearchResultItem>, String> {
    let kw = keyword.trim();
    if kw.is_empty() {
        return Ok(Vec::new());
    }
    let mut api = Url::parse("https://api.bilibili.com/x/garb/v2/mall/home/search")
        .map_err(|e| e.to_string())?;
    api.query_pairs_mut()
        .append_pair("key_word", kw)
        .append_pair("pn", &page.to_string());

    let resp = http_client()
        .get(api)
        .send()
        .await
        .map_err(|e| format!("搜索请求失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("搜索接口返回 HTTP {}", resp.status()));
    }
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析搜索结果失败: {e}"))?;

    let mut out = Vec::new();
    if let Some(list) = json
        .get("data")
        .and_then(|d| d.get("list"))
        .and_then(|l| l.as_array())
    {
        for info in list {
            let name = info
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let cover_url = info
                .get("properties")
                .and_then(|p| p.get("image_cover"))
                .and_then(|v| v.as_str())
                .map(normalize_bili_url)
                .unwrap_or_default();
            let jump_link = info
                .get("jump_link")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let item_id = info
                .get("item_id")
                .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                .unwrap_or(0);
            let part_id = info
                .get("part_id")
                .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                .unwrap_or(0);
            let prop_type = info
                .get("properties")
                .and_then(|p| p.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let kind = if prop_type == "dlc_act"
                || jump_link.contains("digital-card")
                || jump_link.contains("act_id=")
            {
                CollectionKind::Collection
            } else if part_id != 0
                || prop_type == "ip"
                || jump_link.contains("/suit/")
                || jump_link.contains("item_id=")
            {
                CollectionKind::Suit
            } else if item_id == 0 {
                CollectionKind::Collection
            } else {
                CollectionKind::Suit
            };
            if !name.is_empty() && !jump_link.is_empty() {
                out.push(SearchResultItem {
                    name,
                    cover_url,
                    kind,
                    jump_link,
                    item_id,
                });
            }
        }
    }
    Ok(out)
}

pub async fn parse_url(raw_input: &str) -> Result<ParsedCollection, String> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return Err("请输入链接、ID 或选择二维码图片".into());
    }

    let (resolved_url, id) = if trimmed.chars().all(|c| c.is_ascii_digit()) {
        (trimmed.to_string(), trimmed.to_string())
    } else {
        let target_url = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            trimmed.to_string()
        } else if let Some(idx) = trimmed.find("http://").or_else(|| trimmed.find("https://")) {
            trimmed[idx..]
                .split_whitespace()
                .next()
                .unwrap_or(trimmed)
                .to_string()
        } else {
            format!("https://{trimmed}")
        };

        let final_url = if extract_id_from_url(&target_url).is_some()
            && !target_url.contains("b23.tv")
            && !target_url.contains("bili2233.cn")
        {
            target_url
        } else {
            let resp = http_client()
                .get(&target_url)
                .send()
                .await
                .map_err(|e| format!("无法访问链接: {e}"))?;
            resp.url().to_string()
        };

        let id = extract_id_from_url(&final_url)
            .ok_or_else(|| "链接中未找到有效的收藏集或装扮 ID".to_string())?;
        (final_url, id)
    };

    let looks_like_suit = (resolved_url.contains("/suit/") || resolved_url.contains("item_id="))
        && !resolved_url.contains("act_id=")
        && !resolved_url.contains("digital-card");

    if looks_like_suit {
        if let Ok(suit) = parse_suit_data(&id, &resolved_url).await {
            return Ok(suit);
        }
    }

    let basic_url = format!("https://api.bilibili.com/x/vas/dlc_act/act/basic?act_id={id}");
    let resp = http_client()
        .get(&basic_url)
        .send()
        .await
        .map_err(|e| format!("请求收藏集 API 失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("访问 API 出错: HTTP {}", resp.status()));
    }
    let basic_json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 API 响应失败: {e}"))?;

    let is_valid_collection = basic_json.get("code").and_then(|v| v.as_i64()) == Some(0)
        && basic_json
            .get("data")
            .and_then(|d| d.get("lottery_list"))
            .and_then(|l| l.as_array())
            .is_some_and(|arr| !arr.is_empty());

    if is_valid_collection {
        return parse_collection_data(&id, &resolved_url, &basic_json).await;
    }

    parse_suit_data(&id, &resolved_url).await
}

struct PendingItem {
    name: String,
    image_url: String,
    width: u32,
    height: u32,
    video_candidates: Vec<String>,
    direct_video: Option<String>,
    only_video: bool,
    is_animated: bool,
    category: MediaCategory,
    style: CardLayoutStyle,
}

async fn parse_collection_data(
    id: &str,
    resolved_url: &str,
    basic_json: &Value,
) -> Result<ParsedCollection, String> {
    let data = basic_json
        .get("data")
        .ok_or_else(|| "收藏集数据为空".to_string())?;
    let title = data
        .get("act_title")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("B站收藏集")
        .trim()
        .to_string();

    let lottery_list = data
        .get("lottery_list")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut pending: Vec<PendingItem> = Vec::new();
    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut push_unique = |p: PendingItem| {
        let key = if !p.image_url.is_empty() {
            p.image_url.clone()
        } else if let Some(ref dv) = p.direct_video {
            dv.clone()
        } else if let Some(fv) = p.video_candidates.first() {
            fv.clone()
        } else {
            return;
        };
        if seen_urls.insert(key) {
            pending.push(p);
        }
    };

    let detail_futs = lottery_list.iter().map(|lottery| {
        let lid = value_to_string(lottery.get("lottery_id"));
        let cover = lottery
            .get("lottery_image")
            .and_then(|v| v.as_str())
            .map(normalize_bili_url)
            .unwrap_or_default();
        let act_id = id.to_string();
        async move {
            let detail_url = format!(
                "https://api.bilibili.com/x/vas/dlc_act/lottery_home_detail?act_id={act_id}&lottery_id={lid}"
            );
            let detail = match http_client().get(&detail_url).send().await {
                Ok(r) if r.status().is_success() => r.json::<Value>().await.ok(),
                _ => None,
            };
            (cover, detail)
        }
    });

    let details = join_all(detail_futs).await;
    let mut cover_idx = 0usize;

    for (cover, detail_opt) in details {
        if !cover.is_empty() {
            cover_idx += 1;
            let cover_name = if cover_idx == 1 {
                "封面图".to_string()
            } else {
                format!("封面图{cover_idx}")
            };
            push_unique(PendingItem {
                name: cover_name,
                image_url: cover,
                width: 0,
                height: 0,
                video_candidates: Vec::new(),
                direct_video: None,
                only_video: false,
                is_animated: false,
                category: MediaCategory::Cover,
                style: CardLayoutStyle::Portrait,
            });
        }

        let Some(detail_json) = detail_opt else {
            continue;
        };
        let Some(d) = detail_json.get("data") else {
            continue;
        };

        // 1. 收藏集卡片 (item_list)
        if let Some(item_list) = d.get("item_list").and_then(|v| v.as_array()) {
            for item in item_list {
                if let Some(ci) = item.get("card_info") {
                    let img = ci
                        .get("card_img")
                        .and_then(|v| v.as_str())
                        .map(normalize_bili_url)
                        .unwrap_or_default();
                    let name = ci
                        .get("card_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("未命名卡片")
                        .trim()
                        .to_string();
                    if !img.is_empty() {
                        let width = value_to_u32(ci.get("width"));
                        let height = value_to_u32(ci.get("height"));
                        let video_candidates = ci
                            .get("video_list")
                            .and_then(|v| v.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| x.as_str())
                                    .map(normalize_bili_url)
                                    .filter(|s| !s.is_empty())
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        push_unique(PendingItem {
                            name: name.clone(),
                            image_url: img,
                            width,
                            height,
                            video_candidates,
                            direct_video: None,
                            only_video: false,
                            is_animated: false,
                            category: MediaCategory::Card,
                            style: CardLayoutStyle::Portrait,
                        });
                    }
                    // 进阶 / 升级卡封面
                    if let Some(up_cover) = ci
                        .get("meta_info")
                        .and_then(|m| m.get("upgrade_cover_url"))
                        .and_then(|v| v.as_str())
                        .map(normalize_bili_url)
                        .filter(|s| !s.is_empty())
                    {
                        push_unique(PendingItem {
                            name: format!("{name}·进阶封面"),
                            image_url: up_cover,
                            width: 0,
                            height: 0,
                            video_candidates: Vec::new(),
                            direct_video: None,
                            only_video: false,
                            is_animated: false,
                            category: MediaCategory::UpgradeCover,
                            style: CardLayoutStyle::Portrait,
                        });
                    }
                }
            }
        }

        // 2. 集齐奖励 (collect_infos)
        if let Some(collect_infos) = d
            .get("collect_list")
            .and_then(|v| v.get("collect_infos"))
            .and_then(|v| v.as_array())
        {
            for info in collect_infos {
                let cti = info.get("card_item").and_then(|v| v.get("card_type_info"));
                let overview = cti
                    .and_then(|c| c.get("overview_image"))
                    .and_then(|v| v.as_str())
                    .map(normalize_bili_url)
                    .unwrap_or_default();

                if !overview.is_empty() {
                    let cti = cti.unwrap();
                    let name = cti
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("任务奖励")
                        .trim()
                        .to_string();
                    let width = value_to_u32(cti.get("width"));
                    let height = value_to_u32(cti.get("height"));
                    let video_candidates = cti
                        .get("content")
                        .and_then(|v| v.get("animation"))
                        .and_then(|v| v.get("animation_video_urls"))
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str())
                                .map(normalize_bili_url)
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    push_unique(PendingItem {
                        name: name.clone(),
                        image_url: overview,
                        width,
                        height,
                        video_candidates,
                        direct_video: None,
                        only_video: false,
                        is_animated: false,
                        category: MediaCategory::Reward,
                        style: CardLayoutStyle::Portrait,
                    });

                    // 开屏与奖励空间背景
                    if let Some(sp) = cti
                        .get("splash")
                        .and_then(|s| s.get("resource"))
                        .and_then(|r| r.get("full_size"))
                        .and_then(|f| f.get("thumb"))
                        .and_then(|v| v.as_str())
                        .map(normalize_bili_url)
                        .filter(|s| !s.is_empty())
                    {
                        push_unique(PendingItem {
                            name: format!("{name}·开屏图"),
                            image_url: sp,
                            width: 0,
                            height: 0,
                            video_candidates: Vec::new(),
                            direct_video: None,
                            only_video: false,
                            is_animated: false,
                            category: MediaCategory::SplashBg,
                            style: CardLayoutStyle::Portrait,
                        });
                    }
                    if let Some(sb) = cti
                        .get("space_background")
                        .and_then(|s| s.get("image"))
                        .and_then(|i| i.get("default_image"))
                        .and_then(|v| v.as_str())
                        .map(normalize_bili_url)
                        .filter(|s| !s.is_empty())
                    {
                        push_unique(PendingItem {
                            name: format!("{name}·空间背景"),
                            image_url: sb,
                            width: 0,
                            height: 0,
                            video_candidates: Vec::new(),
                            direct_video: None,
                            only_video: false,
                            is_animated: false,
                            category: MediaCategory::SplashBg,
                            style: CardLayoutStyle::Portrait,
                        });
                    }
                } else {
                    // 非卡片集齐奖励（头像框/勋章/表情包封面/动态表情包封面/主题四件套等）
                    let rname = info
                        .get("redeem_item_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("集齐奖励")
                        .trim()
                        .to_string();
                    let rtype = info
                        .get("redeem_item_type")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    let detail_img = info
                        .get("redeem_detail_image")
                        .and_then(|v| v.as_str())
                        .map(normalize_bili_url)
                        .filter(|s| !s.is_empty())
                        .or_else(|| {
                            info.get("redeem_item_image")
                                .and_then(|v| v.as_str())
                                .map(normalize_bili_url)
                                .filter(|s| !s.is_empty())
                        })
                        .unwrap_or_default();
                    let direct_video = info
                        .get("redeem_detail_videos")
                        .and_then(|v| v.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|x| x.as_str())
                        .map(normalize_bili_url)
                        .filter(|s| !s.is_empty());
                    if !detail_img.is_empty() || direct_video.is_some() {
                        let is_anim = rtype == 15 || detail_img.contains(".webp");
                        let style = if rtype == 3 {
                            CardLayoutStyle::Sticker
                        } else {
                            CardLayoutStyle::Portrait
                        };
                        push_unique(PendingItem {
                            name: rname,
                            only_video: detail_img.is_empty() && direct_video.is_some(),
                            image_url: detail_img,
                            width: 0,
                            height: 0,
                            video_candidates: Vec::new(),
                            direct_video,
                            is_animated: is_anim,
                            category: MediaCategory::CollectReward,
                            style,
                        });
                    }
                }
            }
        }

        // 3. 阶梯 / 连携集齐奖励 (collect_chain)
        if let Some(chain) = d
            .get("collect_list")
            .and_then(|v| v.get("collect_chain"))
            .and_then(|v| v.as_array())
        {
            for cc in chain {
                let rname = cc
                    .get("redeem_item_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("阶梯奖励")
                    .trim()
                    .to_string();
                let rtype = cc
                    .get("redeem_item_type")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                let detail_img = cc
                    .get("redeem_detail_image")
                    .and_then(|v| v.as_str())
                    .map(normalize_bili_url)
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        cc.get("redeem_item_image")
                            .and_then(|v| v.as_str())
                            .map(normalize_bili_url)
                            .filter(|s| !s.is_empty())
                    })
                    .unwrap_or_default();
                let direct_video = cc
                    .get("redeem_detail_videos")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|x| x.as_str())
                    .map(normalize_bili_url)
                    .filter(|s| !s.is_empty());
                if !detail_img.is_empty() || direct_video.is_some() {
                    let is_anim = rtype == 15 || detail_img.contains(".webp");
                    push_unique(PendingItem {
                        name: rname,
                        only_video: detail_img.is_empty() && direct_video.is_some(),
                        image_url: detail_img,
                        width: 0,
                        height: 0,
                        video_candidates: Vec::new(),
                        direct_video,
                        is_animated: is_anim,
                        category: MediaCategory::CollectChain,
                        style: CardLayoutStyle::Portrait,
                    });
                }
            }
        }
    }

    // 4. 抽卡动画 (animation_info)
    if let Some(ai) = data.get("animation_info") {
        for (field, label) in [
            ("animation_entry_url", "抽卡入场动画"),
            ("animation_draw_url", "抽卡翻牌动画"),
        ] {
            if let Some(obj) = ai.get(field).and_then(|v| v.as_object()) {
                let mut keys: Vec<&String> = obj.keys().collect();
                keys.sort();
                for k in keys {
                    if let Some(u) = obj
                        .get(k)
                        .and_then(|v| v.as_str())
                        .map(normalize_bili_url)
                        .filter(|s| !s.is_empty())
                    {
                        push_unique(PendingItem {
                            name: format!("{label} ({k})"),
                            image_url: String::new(),
                            width: 0,
                            height: 0,
                            video_candidates: Vec::new(),
                            direct_video: Some(u),
                            only_video: true,
                            is_animated: false,
                            category: MediaCategory::DrawAnim,
                            style: CardLayoutStyle::Video,
                        });
                    }
                }
            }
        }
    }

    // Probe only dynamic card/reward candidate video lists concurrently
    let probe_futs = pending.iter().map(|p| {
        let cands = p.video_candidates.clone();
        async move {
            if cands.is_empty() {
                None
            } else {
                probe_first_working_video(&cands).await
            }
        }
    });
    let probed_videos = join_all(probe_futs).await;

    let mut items = Vec::with_capacity(pending.len());
    for (idx, (p, probed)) in pending.into_iter().zip(probed_videos).enumerate() {
        let vid = p
            .direct_video
            .or(probed)
            .or_else(|| p.video_candidates.into_iter().next());
        let has_video = vid.is_some();
        items.push(MediaItem {
            uid: idx,
            name: p.name,
            image_url: p.image_url,
            width: p.width,
            height: p.height,
            has_video,
            video_url: vid,
            only_video: p.only_video,
            is_animated: p.is_animated,
            category: p.category,
            style: p.style,
        });
    }

    if items.is_empty() {
        return Err("未解析到任何图片或视频资源".into());
    }

    Ok(ParsedCollection {
        title,
        kind: CollectionKind::Collection,
        source_id: id.to_string(),
        resolved_url: resolved_url.to_string(),
        items,
    })
}

async fn parse_suit_data(id: &str, resolved_url: &str) -> Result<ParsedCollection, String> {
    let suit_url = format!("https://api.bilibili.com/x/garb/v2/mall/suit/detail?item_id={id}");
    let resp = http_client()
        .get(&suit_url)
        .send()
        .await
        .map_err(|e| format!("请求个性装扮 API 失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("访问装扮 API 出错: HTTP {}", resp.status()));
    }
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析装扮 API 响应失败: {e}"))?;
    if json.get("code").and_then(|v| v.as_i64()) != Some(0) {
        let msg = json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("无效的收藏集或装扮链接");
        return Err(format!("解析失败: {msg}"));
    }

    let data = json
        .get("data")
        .ok_or_else(|| "装扮数据为空".to_string())?;
    let title = data
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("个性装扮")
        .trim()
        .to_string();

    let suit_items = data.get("suit_items");
    let mut items = Vec::new();
    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut add_item = |name: String,
                        image_url: String,
                        video_url: Option<String>,
                        only_video: bool,
                        is_animated: bool,
                        category: MediaCategory,
                        style: CardLayoutStyle| {
        let key = if !image_url.is_empty() {
            image_url.clone()
        } else if let Some(ref v) = video_url {
            v.clone()
        } else {
            return;
        };
        if !seen_urls.insert(key) {
            return;
        }
        let uid = items.len();
        items.push(MediaItem {
            uid,
            name,
            image_url,
            width: 0,
            height: 0,
            has_video: video_url.is_some(),
            video_url,
            only_video,
            is_animated,
            category,
            style,
        });
    };

    // 1. 空间头图 (space_bg: 竖屏 + 横屏，均默认展示)
    if let Some(space_bgs) = suit_items
        .and_then(|s| s.get("space_bg"))
        .and_then(|v| v.as_array())
    {
        for item in space_bgs {
            if let Some(props) = item.get("properties").and_then(|v| v.as_object()) {
                let mut pairs: Vec<(String, bool, String)> = props
                    .iter()
                    .filter_map(|(k, v)| {
                        let url = normalize_bili_url(v.as_str()?);
                        if url.is_empty() {
                            return None;
                        }
                        if let Some(suf) = k
                            .strip_prefix("image")
                            .and_then(|s| s.strip_suffix("_portrait"))
                        {
                            Some((suf.to_string(), false, url))
                        } else if let Some(suf) = k
                            .strip_prefix("image")
                            .and_then(|s| s.strip_suffix("_landscape"))
                        {
                            Some((suf.to_string(), true, url))
                        } else {
                            None
                        }
                    })
                    .collect();
                pairs.sort_by(|a, b| {
                    a.0.len()
                        .cmp(&b.0.len())
                        .then_with(|| a.0.cmp(&b.0))
                        .then_with(|| a.1.cmp(&b.1))
                });
                for (suffix, is_land, url) in pairs {
                    let name = if is_land {
                        format!("空间头图{suffix}·横屏")
                    } else {
                        format!("空间头图{suffix}")
                    };
                    add_item(
                        name,
                        url,
                        None,
                        false,
                        false,
                        MediaCategory::SpaceBg,
                        CardLayoutStyle::Portrait,
                    );
                }
            }
        }
    }

    // 2. 个人主页背景 (skin main, 默认展示)
    if let Some(skins) = suit_items
        .and_then(|s| s.get("skin"))
        .and_then(|v| v.as_array())
    {
        for skin in skins {
            if let Some(props) = skin.get("properties").and_then(|v| v.as_object()) {
                let sq_bg = prop_url(props, "head_myself_squared_bg");
                let mp4_bg = prop_url(props, "head_myself_mp4_bg");
                if !sq_bg.is_empty() || !mp4_bg.is_empty() {
                    let only_vid = sq_bg.is_empty();
                    let vid = if mp4_bg.is_empty() { None } else { Some(mp4_bg) };
                    add_item(
                        "个人主页背景".to_string(),
                        sq_bg,
                        vid,
                        only_vid,
                        false,
                        MediaCategory::Skin,
                        CardLayoutStyle::Portrait,
                    );
                }
            }
        }
    }

    // 3. 表情包 (emoji_package, 默认展示)
    if let Some(pkgs) = suit_items
        .and_then(|s| s.get("emoji_package"))
        .and_then(|v| v.as_array())
    {
        for pkg in pkgs {
            if let Some(emoji_items) = pkg.get("items").and_then(|v| v.as_array()) {
                for item in emoji_items {
                    let img = item
                        .get("properties")
                        .and_then(|p| p.get("image"))
                        .and_then(|v| v.as_str())
                        .map(normalize_bili_url)
                        .unwrap_or_default();
                    if img.is_empty() {
                        continue;
                    }
                    let raw_name = item.get("name").and_then(|v| v.as_str()).unwrap_or("表情");
                    let name = clean_emoji_name(raw_name);
                    let is_anim = img.contains(".webp") || img.contains(".gif");
                    add_item(
                        name,
                        img,
                        None,
                        false,
                        is_anim,
                        MediaCategory::Emoji,
                        CardLayoutStyle::Sticker,
                    );
                }
            }
        }
    }

    // 4. 更多 - 粉丝卡片 (card)
    if let Some(cards) = suit_items
        .and_then(|s| s.get("card"))
        .and_then(|v| v.as_array())
    {
        for (idx, c) in cards.iter().enumerate() {
            let cname = c
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("粉丝卡片{}", idx + 1));
            if let Some(props) = c.get("properties").and_then(|v| v.as_object()) {
                let img = prop_url(props, "image");
                if !img.is_empty() {
                    add_item(
                        cname.clone(),
                        img,
                        None,
                        false,
                        false,
                        MediaCategory::FanCard,
                        CardLayoutStyle::Wide,
                    );
                }
                let enh = prop_url(props, "image_enhance");
                if !enh.is_empty() {
                    add_item(
                        format!("{cname}·动图"),
                        enh,
                        None,
                        false,
                        true,
                        MediaCategory::FanCard,
                        CardLayoutStyle::Wide,
                    );
                }
            }
        }
    }

    // 5. 更多 - 评论背景 (card_bg)
    if let Some(bgs) = suit_items
        .and_then(|s| s.get("card_bg"))
        .and_then(|v| v.as_array())
    {
        for (idx, c) in bgs.iter().enumerate() {
            let cname = if bgs.len() == 1 {
                "评论背景".to_string()
            } else {
                format!("评论背景{}", idx + 1)
            };
            if let Some(props) = c.get("properties").and_then(|v| v.as_object()) {
                let img = prop_url(props, "image");
                if !img.is_empty() {
                    add_item(
                        cname,
                        img,
                        None,
                        false,
                        false,
                        MediaCategory::CardBg,
                        CardLayoutStyle::Wide,
                    );
                }
            }
        }
    }

    // 6. 更多 - 头像挂件 (pendant)
    if let Some(pends) = suit_items
        .and_then(|s| s.get("pendant"))
        .and_then(|v| v.as_array())
    {
        for (idx, p) in pends.iter().enumerate() {
            let pname = if pends.len() == 1 {
                "头像挂件".to_string()
            } else {
                format!("头像挂件{}", idx + 1)
            };
            if let Some(props) = p.get("properties").and_then(|v| v.as_object()) {
                let img = prop_url(props, "image");
                if !img.is_empty() {
                    add_item(
                        pname.clone(),
                        img,
                        None,
                        false,
                        false,
                        MediaCategory::Pendant,
                        CardLayoutStyle::Sticker,
                    );
                }
                let enh = prop_url(props, "image_enhance");
                if !enh.is_empty() {
                    add_item(
                        format!("{pname}·动图"),
                        enh,
                        None,
                        false,
                        true,
                        MediaCategory::Pendant,
                        CardLayoutStyle::Sticker,
                    );
                }
                let gav = prop_url(props, "garb_avatar");
                if !gav.is_empty() {
                    add_item(
                        "挂件示例头像".to_string(),
                        gav,
                        None,
                        false,
                        false,
                        MediaCategory::Pendant,
                        CardLayoutStyle::Sticker,
                    );
                }
            }
        }
    }

    // 7. 更多 - 加载动画 (loading)
    if let Some(loads) = suit_items
        .and_then(|s| s.get("loading"))
        .and_then(|v| v.as_array())
    {
        for l in loads {
            if let Some(props) = l.get("properties").and_then(|v| v.as_object()) {
                let anim = prop_url(props, "loading_url");
                if !anim.is_empty() {
                    add_item(
                        "加载动画".to_string(),
                        anim,
                        None,
                        false,
                        true,
                        MediaCategory::Loading,
                        CardLayoutStyle::Sticker,
                    );
                }
                let frame = prop_url(props, "loading_frame_url");
                if !frame.is_empty() {
                    add_item(
                        "加载动画·序列帧".to_string(),
                        frame,
                        None,
                        false,
                        false,
                        MediaCategory::Loading,
                        CardLayoutStyle::Wide,
                    );
                }
            }
        }
    }

    // 8. 更多 - 进度条图标 (play_icon)
    if let Some(pis) = suit_items
        .and_then(|s| s.get("play_icon"))
        .and_then(|v| v.as_array())
    {
        for p in pis {
            if let Some(props) = p.get("properties").and_then(|v| v.as_object()) {
                for (key, lbl) in [
                    ("static_icon_image", "进度条图标"),
                    ("squared_image", "进度条方形图"),
                    ("drag_left_png", "进度条·左拖"),
                    ("middle_png", "进度条·居中"),
                    ("drag_right_png", "进度条·右拖"),
                ] {
                    let u = prop_url(props, key);
                    if !u.is_empty() {
                        add_item(
                            lbl.to_string(),
                            u,
                            None,
                            false,
                            false,
                            MediaCategory::PlayIcon,
                            CardLayoutStyle::Sticker,
                        );
                    }
                }
            }
        }
    }

    // 9. 更多 - 点赞动画 (thumbup)
    if let Some(thumbs) = suit_items
        .and_then(|s| s.get("thumbup"))
        .and_then(|v| v.as_array())
    {
        for t in thumbs {
            if let Some(props) = t.get("properties").and_then(|v| v.as_object()) {
                let prev = prop_url(props, "image_preview");
                if !prev.is_empty() {
                    add_item(
                        "点赞动画预览".to_string(),
                        prev,
                        None,
                        false,
                        false,
                        MediaCategory::Thumbup,
                        CardLayoutStyle::Sticker,
                    );
                }
            }
        }
    }

    // 10. 更多 - 主题全套 UI (skin extra)
    if let Some(skins) = suit_items
        .and_then(|s| s.get("skin"))
        .and_then(|v| v.as_array())
    {
        for skin in skins {
            if let Some(props) = skin.get("properties").and_then(|v| v.as_object()) {
                let cov = prop_url(props, "image_cover");
                if !cov.is_empty() {
                    add_item(
                        "主题封面".to_string(),
                        cov,
                        None,
                        false,
                        false,
                        MediaCategory::SkinUi,
                        CardLayoutStyle::Portrait,
                    );
                }
                for (key, lbl) in [
                    ("head_bg", "顶栏背景"),
                    ("head_tab_bg", "顶栏 Tab 背景"),
                    ("head_myself_bg", "我的页背景"),
                    ("side_bg", "侧边栏背景"),
                    ("side_bg_bottom", "侧边栏底图"),
                    ("tail_bg", "底栏背景"),
                ] {
                    let u = prop_url(props, key);
                    if !u.is_empty() {
                        add_item(
                            lbl.to_string(),
                            u,
                            None,
                            false,
                            false,
                            MediaCategory::SkinUi,
                            CardLayoutStyle::Wide,
                        );
                    }
                }
                for (key, lbl) in [
                    ("tail_icon_main", "底栏·首页"),
                    ("tail_icon_selected_main", "底栏·首页选中"),
                    ("tail_icon_channel", "底栏·分区"),
                    ("tail_icon_selected_channel", "底栏·分区选中"),
                    ("tail_icon_dynamic", "底栏·动态"),
                    ("tail_icon_selected_dynamic", "底栏·动态选中"),
                    ("tail_icon_myself", "底栏·我的"),
                    ("tail_icon_selected_myself", "底栏·我的选中"),
                    ("tail_icon_shop", "底栏·会员购"),
                    ("tail_icon_selected_shop", "底栏·会员购选中"),
                    ("tail_icon_pub_btn_bg", "底栏·投稿"),
                    ("tail_icon_selected_pub_btn_bg", "底栏·投稿选中"),
                ] {
                    let u = prop_url(props, key);
                    if is_decodable_image_url(&u) {
                        add_item(
                            lbl.to_string(),
                            u,
                            None,
                            false,
                            false,
                            MediaCategory::SkinUi,
                            CardLayoutStyle::Sticker,
                        );
                    }
                }
            }
        }
    }

    if items.is_empty() {
        return Err("该装扮中未找到可下载的图片或视频资源".into());
    }

    Ok(ParsedCollection {
        title,
        kind: CollectionKind::Suit,
        source_id: id.to_string(),
        resolved_url: resolved_url.to_string(),
        items,
    })
}

fn is_decodable_image_url(u: &str) -> bool {
    if u.is_empty() {
        return false;
    }
    let path = u.split('?').next().unwrap_or(u).to_ascii_lowercase();
    !path.ends_with(".bin")
        && !path.ends_with(".svga")
        && !path.ends_with(".json")
        && !path.ends_with(".zip")
        && !path.ends_with(".mp4")
}

fn prop_url(props: &serde_json::Map<String, Value>, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| v.as_str())
        .map(normalize_bili_url)
        .unwrap_or_default()
}

async fn probe_first_working_video(urls: &[String]) -> Option<String> {
    for u in urls {
        if let Ok(resp) = http_client().head(u).send().await {
            if resp.status().is_success() {
                return Some(u.clone());
            }
        }
        if let Ok(resp) = http_client()
            .get(u)
            .header(reqwest::header::RANGE, "bytes=0-0")
            .send()
            .await
        {
            if resp.status().is_success() || resp.status().as_u16() == 206 {
                return Some(u.clone());
            }
        }
    }
    None
}

fn extract_id_from_url(url_str: &str) -> Option<String> {
    if let Ok(parsed) = Url::parse(url_str) {
        for target_key in ["act_id", "item_id", "id"] {
            for (k, v) in parsed.query_pairs() {
                if k == target_key && !v.trim().is_empty() {
                    return Some(v.trim().to_string());
                }
            }
        }
        if let Some(frag) = parsed.fragment() {
            if let Some(id) = extract_id_from_query_slice(frag) {
                return Some(id);
            }
        }
    }
    extract_id_from_query_slice(url_str)
}

fn extract_id_from_query_slice(s: &str) -> Option<String> {
    for marker in ["act_id=", "item_id=", "id="] {
        if let Some(pos) = s.find(marker) {
            let rest = &s[pos + marker.len()..];
            let val: String = rest
                .chars()
                .take_while(|&c| c != '&' && c != '#' && !c.is_whitespace())
                .collect();
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    None
}

fn normalize_bili_url(u: &str) -> String {
    let t = u.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.starts_with("//") {
        format!("https:{t}")
    } else if t.starts_with("http://") {
        format!("https://{}", &t[7..])
    } else {
        t.to_string()
    }
}

fn value_to_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn clean_emoji_name(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches('[').trim_end_matches(']');
    if let Some((_, after)) = trimmed.rsplit_once('_') {
        let a = after.trim();
        if !a.is_empty() {
            return a.to_string();
        }
    }
    if trimmed.is_empty() {
        "表情".to_string()
    } else {
        trimmed.to_string()
    }
}

fn value_to_u32(v: Option<&Value>) -> u32 {
    match v {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0) as u32,
        Some(Value::String(s)) => s.trim().parse::<u32>().unwrap_or(0),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_ids_from_various_bili_urls() {
        assert_eq!(
            extract_id_from_url(
                "https://www.bilibili.com/h5/mall/digital-card/home?act_id=103055&from=share"
            ),
            Some("103055".to_string())
        );
        assert_eq!(
            extract_id_from_url("https://www.bilibili.com/h5/mall/suit/detail?id=38091&navhide=1"),
            Some("38091".to_string())
        );
        assert_eq!(
            extract_id_from_url("https://www.bilibili.com/blackboard/x/foo#/detail?item_id=998877"),
            Some("998877".to_string())
        );
    }

    #[test]
    fn cleans_emoji_names() {
        assert_eq!(clean_emoji_name("[酸柚粥_幸福]"), "幸福");
        assert_eq!(clean_emoji_name("[明日方舟_摸鱼]"), "摸鱼");
        assert_eq!(clean_emoji_name("[开心]"), "开心");
    }
}
