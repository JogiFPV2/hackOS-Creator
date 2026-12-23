//! Full macOS installer (`InstallAssistant.pkg`) for installing without an
//! internet connection.
//!
//! Apple's software update catalog, the distribution files and the package's
//! chunklist are only read over HTTPS: this chunklist has a digest instead of
//! an RSA signature, so the TLS connection to Apple is what makes it
//! trustworthy. macOS checks the package's own signature again when it
//! installs.
//!
//! Layout: `recovery/<id>/installer/InstallAssistant.pkg` plus
//! `installer.json` once the package is complete and verified.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};
use tracing::{info, warn};

use super::recovery::{
    blocking, busy_downloading, cancellable, chunk_floor, download_chunked, ensure_space, file_len, http_error, io_error,
    network_error, pause, verified_resume_point, ChunkedSource, DownloadGuard, Failure, FetchEvent, FetchEvents, ProgressSink,
    DOWNLOAD_RETRIES,
};
use crate::contracts::InstallerCacheInfo;
use crate::domain::apple_catalog::{self, CatalogProduct, Distribution};
use crate::domain::model::MacOsVersion;
use crate::error::AppError;
use crate::paths::AppPaths;
use crate::safety::chunklist::{hex_encode, verified_sha256, Chunklist};
use crate::safety::payload::{self, modified_stamp, InstallerMarker, INSTALLER_PACKAGE};
use crate::tasks::cancellation::CancellationToken;
use crate::tasks::registry::TaskRegistry;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const RETRY_DELAY: Duration = Duration::from_secs(2);
const MAX_CATALOG_BYTES: usize = 64 << 20;
const MAX_CHUNKLIST_BYTES: usize = 4 << 20;
const PARALLEL_QUERIES: usize = 8;

const PART_NAME: &str = "InstallAssistant.pkg.part";
/// Which build the partial file belongs to.
const PART_SOURCE: &str = "InstallAssistant.pkg.source";

/// The build Apple offers for a release.
#[derive(Debug, Clone)]
pub struct InstallerRelease {
    pub product: CatalogProduct,
    pub info: Distribution,
}

pub struct InstallerClient {
    http: reqwest::Client,
}

impl InstallerClient {
    pub fn new() -> Result<Self, AppError> {
        let http = reqwest::Client::builder()
            .user_agent(crate::services::http::user_agent())
            .https_only(true)
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(|e| AppError::new("NETWORK_ERROR", format!("Cannot set up the HTTP client: {e}")))?;
        Ok(Self { http })
    }

    /// A small file from one of Apple's servers, retried on network errors.
    async fn fetch(&self, url: &str, what: &str, limit: usize, cancel: &CancellationToken) -> Result<Vec<u8>, AppError> {
        let host = reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_lowercase)).unwrap_or_default();
        if !host.ends_with(".apple.com") {
            return Err(AppError::new("APPLE_BAD_RESPONSE", format!("{what}: unexpected address {url}")));
        }
        let mut last = None;
        for attempt in 0..=DOWNLOAD_RETRIES.min(3) {
            if attempt > 0 {
                pause(cancel, RETRY_DELAY * attempt).await?;
            }
            match self.fetch_once(url, what, limit, cancel).await? {
                Ok(bytes) => return Ok(bytes),
                Err(error) => {
                    warn!(attempt, "{}", error.message);
                    last = Some(error);
                }
            }
        }
        Err(last.unwrap_or_else(|| AppError::new("APPLE_UNREACHABLE", format!("{what}: no answer"))))
    }

    /// The inner error is worth another attempt.
    async fn fetch_once(
        &self,
        url: &str,
        what: &str,
        limit: usize,
        cancel: &CancellationToken,
    ) -> Result<Result<Vec<u8>, AppError>, AppError> {
        let mut response = match cancellable(cancel, self.http.get(url).send()).await? {
            Ok(response) => response,
            Err(error) => return Ok(Err(network_error(what, error))),
        };
        let status = response.status();
        if !status.is_success() {
            let error = http_error(what, status);
            return if status.is_server_error() || status.as_u16() == 429 { Ok(Err(error)) } else { Err(error) };
        }
        let mut bytes = Vec::new();
        loop {
            match cancellable(cancel, response.chunk()).await? {
                Ok(Some(piece)) => bytes.extend_from_slice(&piece),
                Ok(None) => return Ok(Ok(bytes)),
                Err(error) => return Ok(Err(network_error(what, error))),
            }
            if bytes.len() > limit {
                return Err(AppError::new("APPLE_BAD_RESPONSE", format!("{what}: the answer is unexpectedly large")));
            }
        }
    }

    /// The newest build of `version` for Intel Macs.
    pub async fn resolve(&self, version: MacOsVersion, cancel: &CancellationToken) -> Result<InstallerRelease, AppError> {
        let catalog = self.fetch(apple_catalog::CATALOG_URL, "Reading Apple's software catalog", MAX_CATALOG_BYTES, cancel).await?;
        let products = blocking(move || apple_catalog::parse_catalog(&catalog)).await?;
        let total = products.len();
        let found: Vec<Result<(CatalogProduct, Option<Distribution>), AppError>> = futures_util::stream::iter(products)
            .map(|product| async move {
                let bytes = self.fetch(&product.distribution_url, "Reading a macOS release description", MAX_CHUNKLIST_BYTES, cancel).await?;
                let info = apple_catalog::parse_distribution(&String::from_utf8_lossy(&bytes));
                Ok((product, info))
            })
            .buffer_unordered(PARALLEL_QUERIES)
            .collect()
            .await;
        let mut releases = Vec::new();
        let mut problem = None;
        for item in found {
            match item {
                Ok((product, Some(info))) => releases.push((product, info)),
                Ok((product, None)) => warn!(product = %product.id, "Release description without a version"),
                Err(error) if error.code == "TASK_CANCELLED" => return Err(error),
                Err(error) => problem = Some(error),
            }
        }
        info!(total, readable = releases.len(), "Apple's catalog read");
        // A description that could not be read may be the newest build.
        if let Some(error) = problem {
            return Err(error);
        }
        apple_catalog::newest(releases, version).map(|(product, info)| InstallerRelease { product, info }).ok_or_else(|| {
            AppError::new("INSTALLER_UNAVAILABLE", format!("Apple does not offer a full {} installer", version.display_name()))
        })
    }

    pub async fn chunklist(&self, release: &InstallerRelease, cancel: &CancellationToken) -> Result<(Vec<u8>, Chunklist), AppError> {
        let bytes =
            self.fetch(&release.product.integrity_url, "Downloading the installer checksums", MAX_CHUNKLIST_BYTES, cancel).await?;
        let list = Chunklist::parse(&bytes)?;
        if list.total_size() != release.product.package_size {
            return Err(AppError::new(
                "APPLE_BAD_RESPONSE",
                format!("The installer checksums cover {} bytes, the catalog lists {}", list.total_size(), release.product.package_size),
            ));
        }
        Ok((bytes, list))
    }
}

/// Run a long check and report "verifying" every few seconds, which also
/// tells the task watchdog that it is alive.
async fn with_heartbeat<T>(
    check: impl std::future::Future<Output = T>,
    events: &mut (dyn FnMut(FetchEvent) + Send),
    total: u64,
    done: &AtomicU64,
) -> T {
    tokio::pin!(check);
    loop {
        events(FetchEvent { phase: "verifying", downloaded: done.load(Ordering::Relaxed), total: Some(total) });
        tokio::select! {
            output = &mut check => return output,
            _ = tokio::time::sleep(Duration::from_secs(1)) => {}
        }
    }
}

/// Forget a partial file of another build.
async fn prepare_part(dir: &Path, digest: &str) -> Result<(), AppError> {
    let dir = dir.to_path_buf();
    let digest = digest.to_string();
    blocking(move || {
        let what = "Preparing the installer folder";
        std::fs::create_dir_all(&dir).map_err(|e| io_error(what, e))?;
        let (part, source, finished) = (dir.join(PART_NAME), dir.join(PART_SOURCE), dir.join(INSTALLER_PACKAGE));
        if finished.exists() {
            // Not verified (or the marker is gone): check it again as a partial file.
            std::fs::rename(&finished, &part).map_err(|e| io_error(what, e))?;
        } else if part.exists() && std::fs::read_to_string(&source).ok().as_deref() != Some(digest.as_str()) {
            std::fs::remove_file(&part).map_err(|e| io_error(what, e))?;
        }
        payload::write_atomic(&source, digest.as_bytes())
    })
    .await
}

/// Download (or resume) the newest installer of `version` into `dir` and
/// verify it.
pub async fn fetch_installer(
    client: &InstallerClient,
    version: MacOsVersion,
    dir: &Path,
    events: FetchEvents<'_>,
    cancel: &CancellationToken,
) -> Result<InstallerMarker, AppError> {
    events(FetchEvent { phase: "resolving", downloaded: 0, total: None });
    let release = client.resolve(version, cancel).await?;
    info!(version = %release.info.version, build = %release.info.build, product = %release.product.id, "Installer resolved");
    let (bytes, list) = client.chunklist(&release, cancel).await?;
    let digest = hex_encode(&Sha256::digest(&bytes));
    let total = list.total_size();
    prepare_part(dir, &digest).await?;
    let part = dir.join(PART_NAME);
    let mut offset = with_heartbeat(verified_resume_point(&part, &list), &mut *events, total, &AtomicU64::new(0)).await?;
    ensure_space(dir, total - offset)?;

    let source = ChunkedSource { name: "macOS installer", url: &release.product.package_url, cookie: None };
    let mut retries = 0u32;
    loop {
        let error = match download_chunked(&client.http, &source, &part, &list, offset, &mut *events, cancel).await {
            Ok(()) => break,
            Err(Failure::Fatal(error)) => return Err(error),
            // The links do not expire; an error like that is a server problem.
            Err(Failure::Retry(error) | Failure::Refresh(error)) => error,
        };
        let now = chunk_floor(&list, file_len(&part));
        if now > offset {
            retries = 0;
        }
        offset = now;
        retries += 1;
        if retries > DOWNLOAD_RETRIES {
            return Err(error);
        }
        warn!(retries, offset, "Installer download interrupted: {}", error.message);
        events(FetchEvent { phase: "downloading", downloaded: offset, total: Some(total) });
        pause(cancel, RETRY_DELAY * retries).await?;
    }

    let done = Arc::new(AtomicU64::new(0));
    let (check, token, seen) = (part.clone(), cancel.clone(), Arc::clone(&done));
    let hash = blocking(move || {
        verified_sha256(&check, &list, &|bytes| {
            seen.store(bytes, Ordering::Relaxed);
            token.check()
        })
    });
    let sha256 = with_heartbeat(hash, &mut *events, total, &done).await?;
    let marker_dir = dir.to_path_buf();
    blocking(move || {
        let what = "Saving the macOS installer";
        let path = marker_dir.join(INSTALLER_PACKAGE);
        std::fs::rename(marker_dir.join(PART_NAME), &path).map_err(|e| io_error(what, e))?;
        let _ = std::fs::remove_file(marker_dir.join(PART_SOURCE));
        let meta = std::fs::metadata(&path).map_err(|e| io_error(what, e))?;
        let marker = InstallerMarker {
            version: version.id().to_string(),
            product_version: release.info.version,
            build: release.info.build,
            product: release.product.id,
            size: meta.len(),
            sha256,
            modified: modified_stamp(&meta),
            verified_at: chrono::Utc::now().timestamp_millis(),
        };
        marker.save(&marker_dir)?;
        Ok(marker)
    })
    .await
}

fn cache_info_blocking(dir: &Path, version: MacOsVersion) -> InstallerCacheInfo {
    let supported = cfg!(windows) && apple_catalog::has_full_installer(version);
    match payload::inspect_installer(dir) {
        Ok(found) if found.marker.version == version.id() => InstallerCacheInfo {
            supported,
            available: true,
            version,
            product_version: Some(found.marker.product_version),
            build: Some(found.marker.build),
            size_bytes: Some(found.package.size),
        },
        _ => {
            let partial = file_len(&dir.join(PART_NAME));
            InstallerCacheInfo {
                supported,
                available: false,
                version,
                product_version: None,
                build: None,
                size_bytes: (partial > 0).then_some(partial),
            }
        }
    }
}

async fn cache_info(dir: &Path, version: MacOsVersion) -> Result<InstallerCacheInfo, AppError> {
    let dir = dir.to_path_buf();
    blocking(move || Ok(cache_info_blocking(&dir, version))).await
}

/// Download the full installer of `version`, resumable. Emits
/// `installer:progress` (task kind "installer-download").
#[tauri::command]
pub async fn download_installer(
    version: MacOsVersion,
    task_registry: State<'_, Arc<TaskRegistry>>,
    paths: State<'_, AppPaths>,
    app: AppHandle,
) -> Result<InstallerCacheInfo, AppError> {
    let _cache = paths.cache_access.read().await;
    let _guard = DownloadGuard::acquire().ok_or_else(busy_downloading)?;
    if crate::commands::disk::flash_in_progress() {
        return Err(AppError::new("BUSY", "Wait until the USB drive is written before downloading").recoverable());
    }
    if !apple_catalog::has_full_installer(version) {
        return Err(AppError::new("INSTALLER_UNAVAILABLE", format!("Apple does not offer a full {} installer", version.display_name())));
    }
    let dir = paths.installer_dir(version.id());
    let cached = cache_info(&dir, version).await?;
    if cached.available {
        return Ok(cached);
    }

    let registry: Arc<TaskRegistry> = Arc::clone(&task_registry);
    let (task_id, cancel) = registry.create("installer-download").await;
    let (updates, mut receiver) = tokio::sync::mpsc::unbounded_channel::<(f64, String)>();
    let forwarder = {
        let registry = Arc::clone(&registry);
        let task_id = task_id.clone();
        tauri::async_runtime::spawn(async move {
            while let Some((progress, message)) = receiver.recv().await {
                registry.update_progress(&task_id, progress, Some(message)).await;
            }
        })
    };
    let mut sink = ProgressSink {
        app,
        channel: "installer:progress",
        name: "macOS installer",
        task_id: task_id.clone(),
        version,
        updates,
        phase: "",
        last_emit: None,
        last: FetchEvent { phase: "resolving", downloaded: 0, total: None },
    };
    info!(task = %task_id, version = version.id(), "Downloading the full macOS installer");
    let result = match InstallerClient::new() {
        Ok(client) => fetch_installer(&client, version, &dir, &mut |event| sink.handle(event), &cancel).await,
        Err(error) => Err(error),
    };
    let last = sink.last;
    match &result {
        Ok(marker) => sink.emit("complete", marker.size, Some(marker.size), Some(1.0), None),
        Err(error) => {
            warn!(task = %task_id, code = %error.code, "Installer download failed: {}", error.message);
            sink.emit("failed", last.downloaded, last.total, None, Some(error.message.clone()));
        }
    }
    drop(sink);
    let _ = forwarder.await;
    match &result {
        Ok(_) => registry.complete(&task_id).await,
        Err(error) if error.code == "TASK_CANCELLED" => {}
        Err(error) => registry.fail(&task_id, &error.message).await,
    }
    result?;
    cache_info(&dir, version).await
}

#[tauri::command]
pub async fn get_cached_installer_info(version: MacOsVersion, paths: State<'_, AppPaths>) -> Result<InstallerCacheInfo, AppError> {
    cache_info(&paths.installer_dir(version.id()), version).await
}
