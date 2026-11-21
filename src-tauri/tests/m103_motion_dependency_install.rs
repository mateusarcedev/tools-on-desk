use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use toolsondesk_lib::domain::{DependencyOrigin, DependencyStatus};
use toolsondesk_lib::engines::DependencyManager;

/// Run with XDG_DATA_HOME and XDG_CACHE_HOME set to an isolated directory under /tmp.
#[tokio::test]
#[ignore = "downloads the pinned MOTION packages and Playwright Chromium"]
async fn installs_and_verifies_the_managed_motion_runtime() {
    let cancel = Arc::new(AtomicBool::new(false));
    DependencyManager::install_motion_studio(None, cancel)
        .await
        .expect("MOTION local installation should pass its installer and doctor checks");

    let status = DependencyManager::inspect_motion_studio().await;
    assert_eq!(status.id, "motion-studio");
    assert_eq!(status.version.as_deref(), Some("1.1.1"));
    assert_eq!(status.status, DependencyStatus::Ready);
    assert_eq!(status.origin, DependencyOrigin::Managed);
    assert!(status.is_managed);
    assert!(DependencyManager::is_motion_studio_installed());
}
