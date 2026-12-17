use crate::bili::download_client;
use crate::core::sanitize_filename;
use futures_util::StreamExt;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct DownloadTaskSpec {
    pub id: u64,
    pub display_name: String,
    pub url: String,
    pub dest_path: PathBuf,
    pub is_video: bool,
}

#[derive(Clone, Debug)]
pub struct DownloadProgressUpdate {
    pub id: u64,
    pub status: DownloadStatus,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed_bps: f64,
    pub error: Option<String>,
}

pub fn pick_image_extension(url: &str) -> &'static str {
    let path_part = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if path_part.ends_with(".jpg") || path_part.ends_with(".jpeg") {
        "jpg"
    } else if path_part.ends_with(".webp") {
        "webp"
    } else if path_part.ends_with(".gif") {
        "gif"
    } else {
        "png"
    }
}

pub fn build_unique_path(
    dir: &Path,
    raw_name: &str,
    ext: &str,
    used: &mut HashSet<String>,
) -> PathBuf {
    let base = sanitize_filename(raw_name);
    let mut candidate = format!("{base}.{ext}");
    let mut counter = 2usize;
    while !used.insert(candidate.to_ascii_lowercase()) {
        candidate = format!("{base} ({counter}).{ext}");
        counter += 1;
    }
    dir.join(candidate)
}

pub async fn run_download_batch<F>(
    tasks: Vec<DownloadTaskSpec>,
    concurrency: usize,
    cancel_flag: Arc<AtomicBool>,
    on_update: F,
) where
    F: Fn(DownloadProgressUpdate) + Send + Sync + 'static,
{
    let sem = Arc::new(Semaphore::new(concurrency.clamp(1, 12)));
    let on_update = Arc::new(on_update);
    let mut handles = Vec::with_capacity(tasks.len());

    for task in tasks {
        let sem_c = Arc::clone(&sem);
        let cancel_c = Arc::clone(&cancel_flag);
        let cb = Arc::clone(&on_update);
        handles.push(tokio::spawn(async move {
            if cancel_c.load(Ordering::Acquire) {
                cb(DownloadProgressUpdate {
                    id: task.id,
                    status: DownloadStatus::Cancelled,
                    downloaded: 0,
                    total: None,
                    speed_bps: 0.0,
                    error: None,
                });
                return;
            }
            let Ok(_permit) = sem_c.acquire().await else {
                return;
            };
            if cancel_c.load(Ordering::Acquire) {
                cb(DownloadProgressUpdate {
                    id: task.id,
                    status: DownloadStatus::Cancelled,
                    downloaded: 0,
                    total: None,
                    speed_bps: 0.0,
                    error: None,
                });
                return;
            }
            download_single(task, cancel_c, cb).await;
        }));
    }

    for h in handles {
        let _ = h.await;
    }
}

pub async fn download_single<F>(
    task: DownloadTaskSpec,
    cancel_flag: Arc<AtomicBool>,
    on_update: Arc<F>,
) where
    F: Fn(DownloadProgressUpdate) + Send + Sync,
{
    on_update(DownloadProgressUpdate {
        id: task.id,
        status: DownloadStatus::Downloading,
        downloaded: 0,
        total: None,
        speed_bps: 0.0,
        error: None,
    });

    if let Some(parent) = task.dest_path.parent() {
        if let Err(e) = tokio::fs::create_dir_all(parent).await {
            on_update(DownloadProgressUpdate {
                id: task.id,
                status: DownloadStatus::Failed,
                downloaded: 0,
                total: None,
                speed_bps: 0.0,
                error: Some(format!("无法创建目录: {e}")),
            });
            return;
        }
    }

    let resp = match download_client().get(&task.url).send().await {
        Ok(r) => r,
        Err(e) => {
            on_update(DownloadProgressUpdate {
                id: task.id,
                status: DownloadStatus::Failed,
                downloaded: 0,
                total: None,
                speed_bps: 0.0,
                error: Some(format!("网络错误: {e}")),
            });
            return;
        }
    };

    if !resp.status().is_success() {
        on_update(DownloadProgressUpdate {
            id: task.id,
            status: DownloadStatus::Failed,
            downloaded: 0,
            total: None,
            speed_bps: 0.0,
            error: Some(format!("HTTP {}", resp.status())),
        });
        return;
    }

    let total = resp.content_length();
    let part_path = PathBuf::from(format!("{}.part", task.dest_path.display()));
    let mut file = match tokio::fs::File::create(&part_path).await {
        Ok(f) => tokio::io::BufWriter::with_capacity(64 * 1024, f),
        Err(e) => {
            on_update(DownloadProgressUpdate {
                id: task.id,
                status: DownloadStatus::Failed,
                downloaded: 0,
                total,
                speed_bps: 0.0,
                error: Some(format!("创建文件失败: {e}")),
            });
            return;
        }
    };

    let mut stream = resp.bytes_stream();
    let mut downloaded = 0u64;
    let start_t = Instant::now();
    let mut last_emit = Instant::now();

    while let Some(chunk_res) = stream.next().await {
        if cancel_flag.load(Ordering::Acquire) {
            drop(file);
            let _ = tokio::fs::remove_file(&part_path).await;
            on_update(DownloadProgressUpdate {
                id: task.id,
                status: DownloadStatus::Cancelled,
                downloaded,
                total,
                speed_bps: 0.0,
                error: None,
            });
            return;
        }
        match chunk_res {
            Ok(bytes) => {
                if let Err(e) = file.write_all(&bytes).await {
                    drop(file);
                    let _ = tokio::fs::remove_file(&part_path).await;
                    on_update(DownloadProgressUpdate {
                        id: task.id,
                        status: DownloadStatus::Failed,
                        downloaded,
                        total,
                        speed_bps: 0.0,
                        error: Some(format!("写入磁盘失败: {e}")),
                    });
                    return;
                }
                downloaded += bytes.len() as u64;
                if last_emit.elapsed() >= Duration::from_millis(32) {
                    let secs = start_t.elapsed().as_secs_f64().max(0.05);
                    on_update(DownloadProgressUpdate {
                        id: task.id,
                        status: DownloadStatus::Downloading,
                        downloaded,
                        total,
                        speed_bps: downloaded as f64 / secs,
                        error: None,
                    });
                    last_emit = Instant::now();
                }
            }
            Err(e) => {
                drop(file);
                let _ = tokio::fs::remove_file(&part_path).await;
                on_update(DownloadProgressUpdate {
                    id: task.id,
                    status: DownloadStatus::Failed,
                    downloaded,
                    total,
                    speed_bps: 0.0,
                    error: Some(format!("下载中断: {e}")),
                });
                return;
            }
        }
    }

    if let Err(e) = file.flush().await {
        drop(file);
        let _ = tokio::fs::remove_file(&part_path).await;
        on_update(DownloadProgressUpdate {
            id: task.id,
            status: DownloadStatus::Failed,
            downloaded,
            total,
            speed_bps: 0.0,
            error: Some(format!("刷新缓冲区失败: {e}")),
        });
        return;
    }
    drop(file);

    let _ = tokio::fs::remove_file(&task.dest_path).await;
    if let Err(e) = tokio::fs::rename(&part_path, &task.dest_path).await {
        let _ = tokio::fs::remove_file(&part_path).await;
        on_update(DownloadProgressUpdate {
            id: task.id,
            status: DownloadStatus::Failed,
            downloaded,
            total,
            speed_bps: 0.0,
            error: Some(format!("保存文件失败: {e}")),
        });
        return;
    }

    on_update(DownloadProgressUpdate {
        id: task.id,
        status: DownloadStatus::Completed,
        downloaded,
        total: total.or(Some(downloaded)),
        speed_bps: 0.0,
        error: None,
    });
}
