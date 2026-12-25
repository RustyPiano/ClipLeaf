use std::time::Duration;

use anyhow::{ensure, Context, Result};
use chrono::{Datelike, NaiveDate, Utc};
use iroh::tls::{default_provider, CaTlsConfig};
use serde_json::json;
use tauri::{AppHandle, Manager};
use tauri_plugin_store::StoreExt;

use crate::AppState;

fn flags(
    last: Option<NaiveDate>,
    today: NaiveDate,
    new_install: bool,
) -> Option<(bool, bool, bool)> {
    let Some(last) = last else {
        return Some((true, true, new_install));
    };
    if last == today {
        return None;
    }
    let week = last.iso_week() != today.iso_week();
    let month = last.year() != today.year() || last.month() != today.month();
    Some((week, month, false))
}

pub fn mark_new_install(app: &AppHandle) -> Result<()> {
    let store = app
        .store_builder("usage.json")
        .disable_auto_save()
        .build()?;
    store.set("new", true);
    store.save()?;
    Ok(())
}

async fn ping(app: &AppHandle) -> Result<()> {
    let store = app
        .store_builder("usage.json")
        .disable_auto_save()
        .build()?;
    let last = match store.get("date") {
        Some(date) => Some(date.as_str().context("Invalid usage date")?.parse()?),
        None => None,
    };
    let today = Utc::now().date_naive();
    let Some((week, month, new)) = flags(last, today, store.get("new") == Some(json!(true))) else {
        return Ok(());
    };

    let tls = CaTlsConfig::default().client_config(default_provider())?;
    let response = reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(10))
        .build()?
        .post("https://stats.clipleaf.app/ping")
        .json(&json!({
            "version": app.package_info().version.to_string(),
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "week": week,
            "month": month,
            "new": new,
        }))
        .send()
        .await?;
    ensure!(response.status().is_success(), "HTTP {}", response.status());

    store.set("date", today.to_string());
    store.delete("new");
    store.save()?;
    Ok(())
}

pub fn spawn_periodic_checks(app: AppHandle) {
    if app.config().identifier != crate::identity::RELEASE_IDENTIFIER {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        loop {
            if app.state::<AppState>().settings.get().share_usage_stats {
                if let Err(e) = ping(&app).await {
                    log::warn!("Usage statistics failed: {e}");
                }
            }
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_flags_follow_utc_days_iso_weeks_and_calendar_months() {
        let date = |s: &str| s.parse::<NaiveDate>().unwrap();
        let today = date("2026-12-25");
        assert_eq!(flags(None, today, true), Some((true, true, true)));
        assert_eq!(flags(None, today, false), Some((true, true, false)));
        assert_eq!(flags(Some(today), today, false), None);
        for (last, day, week, month) in [
            ("2026-12-24", "2026-12-25", false, false),
            ("2026-12-27", "2026-12-28", true, false),
            ("2026-11-30", "2026-12-01", false, true),
            ("2026-12-31", "2027-01-01", false, true),
            ("2026-12-25", "2027-12-31", true, true),
        ] {
            assert_eq!(
                flags(Some(date(last)), date(day), false),
                Some((week, month, false))
            );
        }
    }
}
