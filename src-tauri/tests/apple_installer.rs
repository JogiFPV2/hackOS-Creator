//! Resolve the full installers in Apple's live catalog and check the start of
//! a package against Apple's checksums. Needs network access:
//! `cargo test --test apple_installer -- --ignored --nocapture`.

use app_lib::commands::installer::{fetch_installer, InstallerClient};
use app_lib::domain::model::MacOsVersion;
use app_lib::safety::chunklist::verified_prefix;
use app_lib::tasks::cancellation::CancellationToken;

#[tokio::test]
#[ignore = "downloads from Apple"]
async fn apple_serves_full_installers() {
    let client = InstallerClient::new().unwrap();
    let cancel = CancellationToken::new();
    for version in [MacOsVersion::Sonoma, MacOsVersion::Sequoia, MacOsVersion::Tahoe] {
        let release = client.resolve(version, &cancel).await.unwrap();
        let (_, list) = client.chunklist(&release, &cancel).await.unwrap();
        println!(
            "{}: {} {} ({}), {} bytes in {} chunks",
            version.id(), release.info.version, release.info.build, release.product.id, list.total_size(), list.chunks.len()
        );
        assert!(list.total_size() > 8_000_000_000);
    }
}

/// Stop after a few verified chunks; the partial file must stay usable.
#[tokio::test]
#[ignore = "downloads from Apple"]
async fn interrupted_download_keeps_verified_chunks() {
    let version = MacOsVersion::Sequoia;
    let client = InstallerClient::new().unwrap();
    let cancel = CancellationToken::new();
    let release = client.resolve(version, &cancel).await.unwrap();
    let (_, list) = client.chunklist(&release, &cancel).await.unwrap();
    let wanted: u64 = list.chunks.iter().take(3).map(|c| u64::from(c.size)).sum();

    let dir = tempfile::tempdir().unwrap();
    for round in 1..=2u64 {
        let cancel = CancellationToken::new();
        let stop = cancel.clone();
        let error = fetch_installer(&client, version, dir.path(), &mut |event| {
            if event.phase == "downloading" && event.downloaded > wanted * round {
                stop.cancel();
            }
        }, &cancel).await.unwrap_err();
        assert_eq!(error.code, "TASK_CANCELLED", "{}", error.message);
        let kept = verified_prefix(&dir.path().join("InstallAssistant.pkg.part"), &list).unwrap();
        println!("round {round}: {kept} verified bytes kept");
        assert!(kept >= wanted * round);
    }
}
