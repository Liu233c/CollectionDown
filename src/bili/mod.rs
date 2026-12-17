pub mod api;
pub mod downloader;

use reqwest::header::{HeaderMap, HeaderValue, REFERER, USER_AGENT};
use std::sync::OnceLock;
use std::time::Duration;

pub const BILI_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
pub const BILI_REFERER: &str = "https://www.bilibili.com/";

static SHARED_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

pub fn http_client() -> &'static reqwest::Client {
    SHARED_CLIENT.get_or_init(|| {
        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(BILI_UA));
        headers.insert(REFERER, HeaderValue::from_static(BILI_REFERER));
        reqwest::Client::builder()
            .default_headers(headers)
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(8))
            .pool_max_idle_per_host(16)
            .tcp_nodelay(true)
            .build()
            .expect("failed to build shared reqwest client")
    })
}

static DOWNLOAD_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

pub fn download_client() -> &'static reqwest::Client {
    DOWNLOAD_CLIENT.get_or_init(|| {
        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(BILI_UA));
        headers.insert(REFERER, HeaderValue::from_static(BILI_REFERER));
        reqwest::Client::builder()
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(12))
            .pool_max_idle_per_host(16)
            .tcp_nodelay(true)
            .build()
            .expect("failed to build download reqwest client")
    })
}
