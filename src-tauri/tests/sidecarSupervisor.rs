//! Tes integrasi supervisor sidecar: restart, batas kegagalan, dan ping.
#![allow(non_snake_case)]

use arunikaLib::sidecarClient::{sidecarClient, sidecarError};
use arunikaLib::sidecarSupervisor::{launcher, sidecarHealth, sidecarSupervisor, supervisorTiming};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Folder sidecar di repo.
fn sidecarDir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("sidecar")
}

/// Launcher harness sidecar yang menghitung jumlah peluncuran.
fn harnessLauncher(launches: Arc<AtomicU32>) -> launcher {
    Arc::new(move || {
        let launches = launches.clone();
        Box::pin(async move {
            launches.fetch_add(1, Ordering::SeqCst);
            let dir = sidecarDir();
            let python = dir.join(".venv").join("Scripts").join("python.exe");
            let (client, _notifications) =
                sidecarClient::spawn(&python, &["tests/sidecarTestHarness.py"], Some(&dir), None).await?;
            Ok(client)
        })
    })
}

/// Jeda restart dan ping yang singkat untuk tes.
fn fastTiming() -> supervisorTiming {
    supervisorTiming {
        restartDelays: vec![Duration::from_millis(50)],
        pingTimeout: Duration::from_millis(500),
        launchTimeout: Duration::from_secs(30),
        shutdownWait: Duration::from_secs(5),
    }
}

/// Sidecar dijalankan ulang setelah crash dan konfigurasi dikirim ulang.
#[tokio::test]
async fn restartsAfterCrashAndReappliesConfig() {
    let launches = Arc::new(AtomicU32::new(0));
    let supervisor = sidecarSupervisor::new(harnessLauncher(launches.clone()), fastTiming());
    let config = json!({"baseUrl": "http://127.0.0.1:9", "chatModel": "c", "embeddingModel": "e"});
    supervisor.configure(config).await.expect("configure");
    assert!(matches!(supervisor.request("test.crash", json!({})).await, Err(sidecarError::exited)));

    let echo = supervisor.request("test.echo", json!({"text": "back"})).await.expect("restarted");
    assert_eq!(echo["text"], "back");
    assert_eq!(launches.load(Ordering::SeqCst), 2);
    match supervisor.request("embed.query", json!({"text": "q"})).await {
        Err(sidecarError::rpc { kind, message, .. }) => {
            assert_eq!(kind, "runtimeUnavailable");
            assert!(message.contains("not reachable"), "config was not replayed: {message}");
        }
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(supervisor.health().await, sidecarHealth::running);
    supervisor.shutdown().await;
}

/// Supervisor berhenti setelah tiga kegagalan berturut-turut sampai restart manual.
#[tokio::test]
async fn stopsAfterThreeConsecutiveFailuresUntilManualRestart() {
    let attempts = Arc::new(AtomicU32::new(0));
    let counter = attempts.clone();
    let failing: launcher = Arc::new(move || {
        counter.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err(sidecarError::protocol("cannot start".into())) })
    });
    let supervisor = sidecarSupervisor::new(failing, fastTiming());
    assert!(matches!(supervisor.request("ping", json!({})).await, Err(sidecarError::unavailable(_))));
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
    assert_eq!(supervisor.health().await, sidecarHealth::failed);
    assert!(supervisor.request("ping", json!({})).await.is_err());
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
    assert!(supervisor.restart().await.is_err());
    assert_eq!(attempts.load(Ordering::SeqCst), 6);
}

/// Restart manual memulihkan supervisor setelah gagal.
#[tokio::test]
async fn manualRestartRecoversAfterFailures() {
    let launches = Arc::new(AtomicU32::new(0));
    let supervisor = sidecarSupervisor::new(harnessLauncher(launches.clone()), fastTiming());
    for _ in 0..3 {
        let _ = supervisor.request("test.crash", json!({})).await;
    }
    assert_eq!(supervisor.health().await, sidecarHealth::failed);
    supervisor.restart().await.expect("manual restart");
    assert_eq!(supervisor.request("ping", json!({})).await.unwrap(), json!("ok"));
    supervisor.shutdown().await;
}

/// Ping mematikan sidecar yang membeku.
#[tokio::test]
async fn pingKillsAFrozenSidecar() {
    let launches = Arc::new(AtomicU32::new(0));
    let supervisor = Arc::new(sidecarSupervisor::new(harnessLauncher(launches.clone()), fastTiming()));
    supervisor.request("ping", json!({})).await.unwrap();
    let frozen = {
        let supervisor = supervisor.clone();
        tokio::spawn(async move { supervisor.request("test.freeze", json!({"seconds": 5})).await })
    };
    tokio::time::sleep(Duration::from_millis(200)).await;
    supervisor.pingOnce().await;
    assert!(frozen.await.unwrap().is_err(), "the frozen request should fail once the sidecar is killed");
    assert_eq!(supervisor.request("ping", json!({})).await.unwrap(), json!("ok"));
    assert_eq!(launches.load(Ordering::SeqCst), 2);
    supervisor.shutdown().await;
}
