use crate::{settings::DEFAULT_SHORTCUT, AppState};
use anyhow::{ensure, Result};
use iroh::tls::{default_provider, CaTlsConfig};
use jiff::{civil::Date, tz::TimeZone, Timestamp};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Manager};
use tauri_plugin_store::{Store, StoreExt};

#[derive(Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Metric {
    Running,
    Active,
    First,
    NewInstall,
    Activated,
    CustomShortcut,
    Paired,
    Migrated2x,
    BetaGraduate,
    Open,
    OpenFast,
    OpenMedium,
    OpenSlow,
    Selected,
    Search,
    EmptySearch,
    Copy,
    Paste,
    Manual,
    Favorite,
    ImagePreview,
    ImagePaste,
    Sequence,
    Pair,
    PairFailed,
    Sync,
    SyncFailed,
    PhoneConnect,
    PhoneConnectFailed,
    PhoneSend,
    PhoneSendFailed,
    CaptureFailed,
    Update,
    UpdateFailed,
    PermissionFailed,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Event {
    Search,
    EmptySearch,
    ImagePreview,
    NoticeShown,
    NoticeClicked,
    NoticeDismissed,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Shown,
    Clicked,
    Dismissed,
    Upgraded,
}

#[derive(Clone, Serialize, Deserialize)]
struct Origin {
    date: Date,
    version: String,
}

#[derive(Serialize, Deserialize)]
struct Exposure {
    origin: Origin,
    clicked: Option<i64>,
    dismissed: bool,
    upgraded: bool,
}

#[derive(Serialize, Deserialize)]
struct Notice {
    id: String,
    event: Action,
    #[serde(flatten)]
    origin: Origin,
}

#[derive(Serialize, Deserialize)]
struct Day {
    #[serde(flatten)]
    origin: Origin,
    counts: BTreeMap<Metric, u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cohort: Option<Origin>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    notices: Vec<Notice>,
}

#[derive(Default, Serialize, Deserialize)]
struct History {
    days: Vec<Day>,
    first: Option<Origin>,
    version: Option<String>,
    used_v2: bool,
    used_beta: bool,
    exposures: BTreeMap<String, Exposure>,
    #[serde(skip)]
    awaiting_selection: bool,
}

impl History {
    fn expire(&mut self, today: Date) {
        self.days.retain(|day| {
            if (0..=7).contains(&(today - day.origin.date).get_days()) {
                return true;
            }
            if day.counts.contains_key(&Metric::First) {
                self.first = None;
            }
            for notice in &day.notices {
                if matches!(notice.event, Action::Shown) {
                    self.exposures.remove(&notice.id);
                }
            }
            false
        });
        self.exposures
            .retain(|_, shown| (0..=90).contains(&(today - shown.origin.date).get_days()));
        for day in &mut self.days {
            if self.first.is_none() {
                day.cohort = None;
            }
            day.notices
                .retain(|notice| self.exposures.contains_key(&notice.id));
        }
    }

    fn start_day(&mut self, today: Date, version: &Version, new_install: bool, now: i64) {
        let current = version.to_string();
        if self
            .days
            .last()
            .is_some_and(|day| day.origin.date == today && day.origin.version == current)
        {
            return;
        }
        self.expire(today);
        let origin = Origin {
            date: today,
            version: current.clone(),
        };
        if self.days.last().is_none_or(|day| day.origin.date != today) {
            self.awaiting_selection = false;
            let mut counts = BTreeMap::from([(Metric::Running, 1)]);
            if new_install && self.version.is_none() {
                counts.insert(Metric::NewInstall, 1);
            }
            self.days.push(Day {
                origin: origin.clone(),
                counts,
                from: None,
                cohort: None,
                notices: vec![],
            });
        }
        self.used_v2 |= version.major == 2;
        self.used_beta |= version.major == 3 && version.pre.starts_with("beta.");
        let day = self.days.last_mut().unwrap();
        day.counts.remove(&Metric::Migrated2x);
        day.counts.remove(&Metric::BetaGraduate);
        if version.major == 3 {
            if self.used_v2 {
                day.counts.insert(Metric::Migrated2x, 1);
            }
            if self.used_beta && version.pre.is_empty() {
                day.counts.insert(Metric::BetaGraduate, 1);
            }
        }
        let previous = self.version.replace(current);
        day.origin = origin.clone();
        if day.counts.contains_key(&Metric::First) {
            self.first = Some(origin);
        }
        day.from = previous.filter(|old| Version::parse(old).is_ok_and(|v| v < *version));
        if day.from.is_some() && version.pre.starts_with("beta.") {
            self.record_conversions(now);
        }
    }

    fn record_conversions(&mut self, now: i64) {
        let mut remaining = self.notice_capacity();
        let day = self.days.last_mut().unwrap();
        for (id, exposure) in &mut self.exposures {
            if remaining == 0 {
                break;
            }
            let Some(click) = exposure.clicked else {
                continue;
            };
            if exposure.upgraded || !(0..=7 * 86400).contains(&now.saturating_sub(click)) {
                continue;
            }
            exposure.upgraded = true;
            day.notices.push(Notice {
                id: id.clone(),
                event: Action::Upgraded,
                origin: exposure.origin.clone(),
            });
            remaining -= 1;
        }
    }

    fn count(&mut self, metric: Metric) {
        use Metric::*;
        let day = self.days.last_mut().unwrap();
        let counts = &mut day.counts;
        if matches!(
            metric,
            Open | Search
                | Copy
                | Paste
                | Manual
                | Favorite
                | ImagePreview
                | Sequence
                | Pair
                | PhoneSend
        ) {
            counts.insert(Active, 1);
            if counts.contains_key(&NewInstall) {
                counts.insert(Activated, 1);
            }
            if let Some(first) = &self.first {
                if matches!((day.origin.date - first.date).get_days(), 1 | 7 | 30) {
                    day.cohort = Some(first.clone());
                }
            } else {
                self.first = Some(day.origin.clone());
                counts.insert(First, 1);
            }
        }
        if metric == Pair {
            counts.insert(Paired, 1);
        }
        if metric == Open {
            self.awaiting_selection = true;
        }
        if metric == Selected && !std::mem::take(&mut self.awaiting_selection) {
            return;
        }
        let total = counts.entry(metric).or_default();
        *total = if matches!(metric, CustomShortcut | Paired | Running) {
            1
        } else {
            total.saturating_add(1).min(1_000_000)
        };
    }

    fn notice_capacity(&self) -> usize {
        32usize.saturating_sub(self.days.iter().map(|d| d.notices.len()).sum())
    }

    fn notice(&mut self, id: String, event: Action, now: i64) {
        if self.notice_capacity() == 0 {
            return;
        }
        let day = self.days.last_mut().unwrap();
        if matches!(event, Action::Shown) {
            if self.exposures.contains_key(&id) {
                return;
            }
            self.exposures.insert(
                id.clone(),
                Exposure {
                    origin: day.origin.clone(),
                    clicked: None,
                    dismissed: false,
                    upgraded: false,
                },
            );
        }
        let Some(shown) = self.exposures.get_mut(&id) else {
            return;
        };
        match event {
            Action::Clicked if shown.clicked.is_none() => shown.clicked = Some(now),
            Action::Dismissed if !shown.dismissed => shown.dismissed = true,
            Action::Shown => (),
            _ => return,
        }
        day.notices.push(Notice {
            id,
            event,
            origin: shown.origin.clone(),
        });
    }
}

fn flags(last: Option<Date>, today: Date, new_install: bool) -> Option<(bool, bool, bool)> {
    let Some(last) = last else {
        return Some((true, true, new_install));
    };
    if last == today {
        return None;
    }
    let last_week = last.iso_week_date();
    let this_week = today.iso_week_date();
    let week = last_week.year() != this_week.year() || last_week.week() != this_week.week();
    let month = last.year() != today.year() || last.month() != today.month();
    Some((week, month, false))
}

struct Tracker {
    store: Arc<Store<tauri::Wry>>,
    history: Mutex<History>,
}

fn open_store(app: &AppHandle) -> Result<Arc<Store<tauri::Wry>>> {
    Ok(app
        .store_builder("usage.json")
        .auto_save(Duration::from_secs(2))
        .build()?)
}

pub fn mark_new_install(app: &AppHandle) -> Result<()> {
    if app.config().identifier == crate::identity::RELEASE_IDENTIFIER {
        let store = open_store(app)?;
        store.set("new", true);
        store.save()?;
    }
    Ok(())
}

fn update(app: &AppHandle, change: impl FnOnce(&mut History)) {
    let Some(tracker) = app.try_state::<Tracker>() else {
        return;
    };
    let mut history = tracker.history.lock().unwrap();
    let settings = app.state::<AppState>().settings.get();
    if !settings.share_usage_stats {
        return;
    }
    let now = Timestamp::now();
    history.start_day(
        TimeZone::UTC.to_datetime(now).date(),
        &app.package_info().version,
        tracker.store.get("new") == Some(json!(true)),
        now.as_second(),
    );
    if settings.global_shortcut != DEFAULT_SHORTCUT
        || settings.pinned_shortcut.is_some()
        || settings.previous_shortcut.is_some()
    {
        history.count(Metric::CustomShortcut);
    }
    change(&mut history);
    tracker.store.set("history", json!(&*history));
}

pub fn settings_changed(app: &AppHandle, enabled: bool) {
    if enabled {
        update(app, |_| {});
    } else if let Some(tracker) = app.try_state::<Tracker>() {
        let mut history = tracker.history.lock().unwrap();
        *history = History::default();
        tracker.store.delete("new");
        tracker.store.delete("history");
        if let Err(e) = tracker.store.save() {
            log::warn!("Could not clear local usage statistics: {e}");
        }
    }
}

pub fn record(app: &AppHandle, metric: Metric) {
    update(app, |history| history.count(metric));
}

pub fn received(app: &AppHandle, added: usize) {
    update(app, |history| {
        let count = history
            .days
            .last_mut()
            .unwrap()
            .counts
            .entry(Metric::Sync)
            .or_default();
        *count = count
            .saturating_add(added.min(1_000_000) as u32)
            .min(1_000_000);
    });
}

pub fn opened(app: &AppHandle, elapsed: Duration) {
    if !app.state::<AppState>().settings.get().onboarding_completed {
        return;
    }
    update(app, |history| {
        history.count(Metric::Open);
        history.count(match elapsed.as_millis() {
            0..100 => Metric::OpenFast,
            100..300 => Metric::OpenMedium,
            _ => Metric::OpenSlow,
        });
    });
}

pub fn used(app: &AppHandle, outcome: crate::paste::UseOutcome, selected: bool) {
    use crate::paste::UseOutcome;
    update(app, |history| {
        if selected {
            history.count(Metric::Selected);
        }
        history.count(match outcome {
            UseOutcome::Copied => Metric::Copy,
            UseOutcome::PasteRequested => Metric::Paste,
            UseOutcome::CopiedOnly => Metric::Manual,
        });
    });
}

#[tauri::command]
pub fn record_usage(app: AppHandle, event: Event, id: Option<String>) -> Result<(), String> {
    let action = match event {
        Event::Search | Event::EmptySearch => {
            update(&app, |history| {
                history.count(Metric::Search);
                if matches!(event, Event::EmptySearch) {
                    history.count(Metric::EmptySearch);
                }
            });
            return Ok(());
        }
        Event::ImagePreview => {
            record(&app, Metric::ImagePreview);
            return Ok(());
        }
        Event::NoticeShown => Action::Shown,
        Event::NoticeClicked => Action::Clicked,
        Event::NoticeDismissed => Action::Dismissed,
    };
    let id = id.ok_or("Missing announcement ID")?;
    if !app
        .state::<AppState>()
        .remote_config
        .lock()
        .unwrap()
        .has_announcement(&id)
    {
        return Err("Unknown announcement ID".into());
    }
    update(&app, |history| {
        history.notice(id, action, Timestamp::now().as_second())
    });
    Ok(())
}

async fn ping(app: &AppHandle) -> Result<()> {
    let tracker = app.state::<Tracker>();
    let store = &tracker.store;
    let last = store.get("date").map(serde_json::from_value).transpose()?;
    let today = TimeZone::UTC.to_datetime(Timestamp::now()).date();
    let Some((week, month, new)) = flags(last, today, store.get("new") == Some(json!(true))) else {
        return Ok(());
    };
    let paired = app.state::<AppState>().storage.lock().unwrap().is_paired();
    update(app, |history| {
        if paired {
            history.count(Metric::Paired);
        }
    });
    let body = {
        let history = tracker.history.lock().unwrap();
        let days = history
            .days
            .iter()
            .filter(|day| day.origin.date < today)
            .collect::<Vec<_>>();
        json!({
            "version": app.package_info().version.to_string(),
            "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
            "week": week, "month": month, "new": new, "days": days
        })
    };

    let tls = CaTlsConfig::default().client_config(default_provider())?;
    let client = reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(10))
        .build()?;
    if !app.state::<AppState>().settings.get().share_usage_stats {
        return Ok(());
    }
    let response = client
        .post("https://stats.clipleaf.app/ping")
        .json(&body)
        .send()
        .await?;
    ensure!(response.status().is_success(), "HTTP {}", response.status());

    let mut history = tracker.history.lock().unwrap();
    if !app.state::<AppState>().settings.get().share_usage_stats {
        return Ok(());
    }
    history.days.retain(|day| day.origin.date >= today);
    store.set("history", json!(&*history));
    store.set("date", today.to_string());
    store.delete("new");
    store.save()?;
    Ok(())
}

pub fn start(app: &AppHandle) -> Result<()> {
    if app.config().identifier != crate::identity::RELEASE_IDENTIFIER {
        return Ok(());
    }
    let store = open_store(app)?;
    let enabled = app.state::<AppState>().settings.get().share_usage_stats;
    let history = if enabled {
        store
            .get("history")
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default()
    } else {
        History::default()
    };
    app.manage(Tracker {
        store,
        history: Mutex::new(history),
    });
    settings_changed(app, enabled);
    let app = app.clone();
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::ToSpan;

    #[test]
    fn usage_flags_follow_utc_days_iso_weeks_and_calendar_months() {
        let date = |s: &str| s.parse::<Date>().unwrap();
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

    #[test]
    fn active_days_count_actions_once_and_keep_the_original_cohort() {
        let mut history = History::default();
        let date = jiff::civil::date(2026, 12, 25);
        let start = Version::new(2, 10, 5);
        history.start_day(date, &start, true, 0);
        history.count(Metric::CaptureFailed);
        assert!(history.first.is_none());
        history.count(Metric::Open);
        history.count(Metric::Selected);
        history.count(Metric::Selected);
        history.count(Metric::Search);
        let counts = &history.days[0].counts;
        for flag in [
            Metric::Running,
            Metric::Active,
            Metric::NewInstall,
            Metric::Activated,
            Metric::First,
            Metric::Selected,
        ] {
            assert_eq!(counts[&flag], 1);
        }
        history.days.clear();
        for offset in [1, 2, 7, 30, 31] {
            let day = date + offset.days();
            history.start_day(day, &Version::new(3, 0, 0), true, 0);
            assert!(history.days.last().unwrap().cohort.is_none());
            history.count(Metric::Paste);
            let current = history.days.last().unwrap();
            assert!(!current.counts.contains_key(&Metric::NewInstall));
            assert_eq!(current.cohort.is_some(), matches!(offset, 1 | 7 | 30));
            if let Some(first) = &current.cohort {
                assert_eq!(first.date, date);
                assert_eq!(first.version, "2.10.5");
            }
        }
        assert_eq!(history.days.len(), 2);
    }

    #[test]
    fn expired_reports_do_not_leave_orphan_retention_or_clicks() {
        let mut history = History::default();
        let date = jiff::civil::date(2026, 12, 25);
        let release = Version::new(2, 10, 5);
        history.start_day(date, &release, false, 0);
        history.count(Metric::Open);
        history.notice("trial".into(), Action::Shown, 0);
        history.start_day(date.tomorrow().unwrap(), &release, false, 86400);
        history.count(Metric::Selected);
        history.count(Metric::Search);
        history.notice("trial".into(), Action::Clicked, 86400);
        assert!(!history.days[1].counts.contains_key(&Metric::Selected));
        assert!(history.days[1].cohort.is_some());
        history.start_day(date + 8.days(), &release, false, 8 * 86400);
        assert!(history.days[0].cohort.is_none());
        assert!(history.days[0].notices.is_empty());
    }

    #[test]
    fn upgrade_and_invitation_attribution_survive_restart_without_sending_local_timestamps() {
        let mut history = History::default();
        let date = jiff::civil::date(2026, 12, 25);
        let beta = Version::parse("3.0.0-beta.2").unwrap();
        history.start_day(date, &Version::new(2, 10, 5), false, 0);
        for _ in 0..2 {
            history.notice("trial".into(), Action::Shown, 1);
            history.notice("trial".into(), Action::Clicked, 50);
        }
        let mut history: History = serde_json::from_value(json!(history)).unwrap();
        history.start_day(date.tomorrow().unwrap(), &beta, false, 86400);
        history.start_day(date.tomorrow().unwrap(), &beta, false, 86401);
        let days = json!(history.days);
        assert_eq!(history.days[0].notices.len(), 2);
        assert_eq!(days[1]["from"], "2.10.5");
        assert_eq!(
            days[1]["notices"],
            json!([{
                "id":"trial", "date":"2026-12-25", "version":"2.10.5","event":"upgraded"
            }])
        );
        assert_eq!(days[0]["notices"][1]["event"], "clicked");
        assert_eq!(days[1]["counts"]["migrated2x"], 1);
        assert!(days[1]["counts"].get("betaGraduate").is_none());
        assert!(days[0]["notices"][1].get("clicked").is_none());
        history.start_day(date + 3.days(), &Version::new(3, 0, 0), false, 250000);
        let counts = &history.days[2].counts;
        assert_eq!(counts[&Metric::Migrated2x], 1);
        assert_eq!(counts[&Metric::BetaGraduate], 1);
    }
}
