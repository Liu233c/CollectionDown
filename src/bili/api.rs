use crate::bili::http_client;
use futures_util::future::join_all;
use serde_json::Value;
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
pub enum MediaCategory {
    Card,    // 收藏集卡片
    Reward,  // 任务奖励 / 隐藏
    Cover,   // 封面图
    SpaceBg, // 空间头图
    Skin,    // 个人主页背景
    Emoji,   // 表情包
}

impl MediaCategory {
    pub fn is_extra(self) -> bool {
        matches!(self, Self::Cover | Self::Emoji)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Card => "典藏卡",
            Self::Reward => "集齐奖励",
            Self::Cover => "封面图",
            Self::SpaceBg => "空间头图",
            Self::Skin => "主页背景",
            Self::Emoji => "表情包",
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
    pub category: MediaCategory,
}

impl MediaItem {
    pub fn type_label(&self) -> &'static str {
        if self.only_video {
            "仅视频"
        } else if self.has_video {
            "图片和视频"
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

    // Support direct numeric ID or URL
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

        // Resolve redirects (e.g. b23.tv short links) without downloading full body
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

    // Try Digital Collection API (收藏集)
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

    // Fallback to Personalization Suit API (个性装扮)
    parse_suit_data(&id, &resolved_url).await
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

    struct PendingItem {
        name: String,
        image_url: String,
        width: u32,
        height: u32,
        video_candidates: Vec<String>,
        only_video: bool,
        category: MediaCategory,
    }

    let mut pending: Vec<PendingItem> = Vec::new();

    // Fetch all lottery details concurrently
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
            pending.push(PendingItem {
                name: cover_name,
                image_url: cover,
                width: 0,
                height: 0,
                video_candidates: Vec::new(),
                only_video: false,
                category: MediaCategory::Cover,
            });
        }

        let Some(detail_json) = detail_opt else {
            continue;
        };
        let Some(d) = detail_json.get("data") else {
            continue;
        };

        // 收藏集卡片
        if let Some(item_list) = d.get("item_list").and_then(|v| v.as_array()) {
            for item in item_list {
                if let Some(ci) = item.get("card_info") {
                    let img = ci
                        .get("card_img")
                        .and_then(|v| v.as_str())
                        .map(normalize_bili_url)
                        .unwrap_or_default();
                    if img.is_empty() {
                        continue;
                    }
                    let name = ci
                        .get("card_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("未命名卡片")
                        .trim()
                        .to_string();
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
                    pending.push(PendingItem {
                        name,
                        image_url: img,
                        width,
                        height,
                        video_candidates,
                        only_video: false,
                        category: MediaCategory::Card,
                    });
                }
            }
        }

        // 任务奖励
        if let Some(collect_infos) = d
            .get("collect_list")
            .and_then(|v| v.get("collect_infos"))
            .and_then(|v| v.as_array())
        {
            for info in collect_infos {
                let cti = info
                    .get("card_item")
                    .and_then(|v| v.get("card_type_info"));
                let Some(cti) = cti else { continue };
                let img = cti
                    .get("overview_image")
                    .and_then(|v| v.as_str())
                    .map(normalize_bili_url)
                    .unwrap_or_default();
                if img.is_empty() {
                    continue;
                }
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
                pending.push(PendingItem {
                    name,
                    image_url: img,
                    width,
                    height,
                    video_candidates,
                    only_video: false,
                    category: MediaCategory::Reward,
                });
            }
        }
    }

    // Probe all video candidate lists concurrently (HEAD / Range: bytes=0-0)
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
    for (idx, (p, vid)) in pending.into_iter().zip(probed_videos).enumerate() {
        let has_video = !p.video_candidates.is_empty();
        let fallback_vid = vid.or_else(|| p.video_candidates.into_iter().next());
        items.push(MediaItem {
            uid: idx,
            name: p.name,
            image_url: p.image_url,
            width: p.width,
            height: p.height,
            has_video: has_video && fallback_vid.is_some(),
            video_url: fallback_vid,
            only_video: p.only_video,
            category: p.category,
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
    let mut uid = 0usize;

    // 1. 空间头图 (space_bg)
    if let Some(space_bgs) = suit_items
        .and_then(|s| s.get("space_bg"))
        .and_then(|v| v.as_array())
    {
        for item in space_bgs {
            if let Some(props) = item.get("properties").and_then(|v| v.as_object()) {
                let mut pairs: Vec<(String, String)> = props
                    .iter()
                    .filter(|(k, _)| k.starts_with("image") && k.ends_with("_portrait"))
                    .filter_map(|(k, v)| {
                        let url = normalize_bili_url(v.as_str()?);
                        if url.is_empty() {
                            return None;
                        }
                        let suffix = k
                            .strip_prefix("image")
                            .and_then(|s| s.strip_suffix("_portrait"))
                            .unwrap_or("");
                        Some((suffix.to_string(), url))
                    })
                    .collect();
                pairs.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
                for (suffix, image_url) in pairs {
                    items.push(MediaItem {
                        uid,
                        name: format!("空间头图{suffix}"),
                        image_url,
                        width: 0,
                        height: 0,
                        has_video: false,
                        video_url: None,
                        only_video: false,
                        category: MediaCategory::SpaceBg,
                    });
                    uid += 1;
                }
            }
        }
    }

    // 2. 个人主页背景 (skin)
    if let Some(skins) = suit_items
        .and_then(|s| s.get("skin"))
        .and_then(|v| v.as_array())
    {
        for skin in skins {
            if let Some(props) = skin.get("properties").and_then(|v| v.as_object()) {
                let sq_bg = props
                    .get("head_myself_squared_bg")
                    .and_then(|v| v.as_str())
                    .map(normalize_bili_url)
                    .unwrap_or_default();
                let mp4_bg = props
                    .get("head_myself_mp4_bg")
                    .and_then(|v| v.as_str())
                    .map(normalize_bili_url)
                    .unwrap_or_default();
                if !sq_bg.is_empty() && !mp4_bg.is_empty() {
                    items.push(MediaItem {
                        uid,
                        name: "个人主页背景".to_string(),
                        image_url: sq_bg,
                        width: 0,
                        height: 0,
                        has_video: true,
                        video_url: Some(mp4_bg),
                        only_video: false,
                        category: MediaCategory::Skin,
                    });
                    uid += 1;
                } else if sq_bg.is_empty() && !mp4_bg.is_empty() {
                    items.push(MediaItem {
                        uid,
                        name: "个人主页背景".to_string(),
                        image_url: String::new(),
                        width: 0,
                        height: 0,
                        has_video: true,
                        video_url: Some(mp4_bg),
                        only_video: true,
                        category: MediaCategory::Skin,
                    });
                    uid += 1;
                } else if !sq_bg.is_empty() && mp4_bg.is_empty() {
                    items.push(MediaItem {
                        uid,
                        name: "个人主页背景".to_string(),
                        image_url: sq_bg,
                        width: 0,
                        height: 0,
                        has_video: false,
                        video_url: None,
                        only_video: false,
                        category: MediaCategory::Skin,
                    });
                    uid += 1;
                }
            }
        }
    }

    // 3. 表情包 (emoji_package)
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
                    let name = item
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("表情")
                        .trim()
                        .to_string();
                    items.push(MediaItem {
                        uid,
                        name,
                        image_url: img,
                        width: 0,
                        height: 0,
                        has_video: false,
                        video_url: None,
                        only_video: false,
                        category: MediaCategory::Emoji,
                    });
                    uid += 1;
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
        // Priority: act_id, item_id, id
        for target_key in ["act_id", "item_id", "id"] {
            for (k, v) in parsed.query_pairs() {
                if k == target_key && !v.trim().is_empty() {
                    return Some(v.trim().to_string());
                }
            }
        }
        // Check fragment query string as well (e.g. #/...?id=123)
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
            extract_id_from_url("https://www.bilibili.com/h5/mall/digital-card/home?act_id=103055&from=share"),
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
}
