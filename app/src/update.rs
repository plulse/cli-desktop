//! New versions on Windows. This is the only thing here that uses the internet: it asks GitHub for the newest
//! version, and sends nothing about the user or their notes. On Linux the system's own updates do this.
use crate::state::Reply;
use crate::{state, tell};
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_updater::{Result, Update, UpdaterExt};

async fn newest(app: &AppHandle) -> Result<Option<Update>> {
    let h = app.clone();
    app.updater_builder()
        // The installer has to close the program, so save first.
        .on_before_exit(move || state(&h).finish())
        .build()?
        .check()
        .await
}

fn note(app: &AppHandle, s: Option<String>) {
    state(app).update = s;
    tell(app);
}

/// Looks once a day, and only says so. Nothing is installed until the user types update.
pub async fn watch(app: AppHandle) {
    tokio::time::sleep(Duration::from_secs(60)).await;
    loop {
        if let Ok(Some(u)) = newest(&app).await {
            note(&app, Some(format!("version {} is out: type update", u.version)));
        }
        tokio::time::sleep(Duration::from_secs(24 * 60 * 60)).await;
    }
}

/// Gets the newest version and starts its installer, which closes this one and opens the new one.
pub async fn install(app: &AppHandle) -> Reply {
    let failed = |e| Reply {
        text: format!("That update did not work, and nothing was changed: {e}"),
        warn: true,
        ..Default::default()
    };
    let say = |text| Reply { text, ..Default::default() };
    let u = match newest(app).await {
        Ok(Some(u)) => u,
        Ok(None) => return say(format!("{} is the newest version.", env!("CARGO_PKG_VERSION"))),
        Err(e) => return failed(e),
    };
    note(app, Some(format!("getting version {}", u.version)));
    // The signature is checked before the installer runs.
    match u.download_and_install(|_, _| (), || ()).await {
        Ok(()) => say(format!("installing version {}", u.version)),
        Err(e) => {
            note(app, None);
            failed(e)
        }
    }
}
