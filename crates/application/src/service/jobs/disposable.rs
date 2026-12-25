//! Local GET-only exercise of both Full Auto entry points. The unit test
//! binary has no fallback to account-wide discovery.
use super::*;
use komoot::transport::Evidence;
use serde::Deserialize;
use std::env;

const BLOCKED: &str = "Disposable read-only Full Auto checks could not be verified.";

#[derive(Deserialize)]
struct Pin {
    route: Route,
    metadata: [u8; 32],
}

// Require the post-restore revision and an explicitly null pending intent.
// Ignore provider documents, planners and the rest of the trial state.
#[derive(Deserialize)]
struct Pins {
    account: String,
    original: Pin,
    current: Pin,
    keeper: Pin,
    #[serde(rename = "pending")]
    _pending: (),
}

impl Pins {
    fn validate(&self, account: &str, org: &Organization) -> Result<()> {
        let copy = &self.current.route;
        let keeper = &self.keeper.route;
        let mut original = self.original.route.clone();
        original.revision.clone_from(&copy.revision);
        if self.account != account
            || copy != &original
            || self.current.metadata != self.original.metadata
            || copy.title == keeper.title
            || ![copy, keeper].iter().all(|route| {
                matches!(route.title.as_str(), "Routesmith QA A" | "Routesmith QA B")
                    && route.visibility == "Private"
                    && route.sport != "Unknown"
                    && !route.revision.is_empty()
                    && route.description.trim().is_empty()
                    && route.stops.is_empty()
                    && org
                        .assignments
                        .get(&route.id)
                        .is_none_or(|a| a == &Default::default())
            })
            || !matches!(
                exact_pairs(&[copy.clone(), keeper.clone()], org).as_slice(),
                [pair] if pair.copy == copy.id && pair.keeper == keeper.id
            )
        {
            return Err(BLOCKED.into());
        }
        Ok(())
    }
}

struct Trial {
    data: String,
    pins: Pins,
    session: komoot::Session,
}

thread_local! {
    static TRIAL: RefCell<Option<Trial>> = const { RefCell::new(None) };
}

fn preferences() -> Preferences {
    Preferences {
        titles: false,
        descriptions: false,
        stops: false,
        notifications: false,
        ..Default::default()
    }
}

pub(super) fn discover(launch: &Snapshot, source: &str) -> Result<Vec<Route>> {
    TRIAL.with_borrow(|trial| {
        let trial = trial.as_ref().ok_or(BLOCKED)?;
        if !matches!(source, "Full Auto" | "Daily")
            || launch.data != trial.data
            || launch.account != trial.session.account
            || launch.preferences != preferences()
            || launch.policy.enabled
        {
            return Err(BLOCKED.into());
        }
        trial.pins.validate(&launch.account, &launch.organization)?;
        [&trial.pins.current, &trial.pins.keeper]
            .into_iter()
            .map(|pin| {
                let evidence = Evidence::read(&trial.session, &pin.route)?;
                evidence.check(&pin.route)?;
                if evidence.document["status"] != "private"
                    || evidence.metadata()? != pin.metadata
                    || evidence.export.is_empty()
                {
                    return Err(BLOCKED.into());
                }
                Ok(evidence.route)
            })
            .collect()
    })
}

fn confirmed(run: &Run, source: &str) -> bool {
    run.source == source
        && run.status == "unchanged"
        && run.checked == 2
        && run.pairs == 1
        && run.archived == 0
        && run.deferred == 0
        && run.requests == 0
        && run.cost == Some(0.)
        && run.input_tokens == 0
        && run.output_tokens == 0
        && run.proposed == 0
        && run.updated == 0
        && run.deleted == 0
        && run.changes.is_empty()
}

fn exercise() -> Result<()> {
    let desktop = Store::desktop()?;
    let account = desktop.read_account()?.ok_or(BLOCKED)?;
    let _desktop_lock = desktop.writer()?;
    desktop.check_integrity(&account)?;
    if desktop.read_account()?.as_ref() != Some(&account)
        || desktop.policy(&account)?.enabled
        || desktop
            .schedule()?
            .is_some_and(|job| job.enabled || job.prepared)
    {
        return Err(BLOCKED.into());
    }
    Journal::load(&desktop, &account)?.ensure_ready(&account)?;
    let org = desktop
        .read::<Organization>(&account, Record::Organization)?
        .unwrap_or_default();
    let pinned = Store::at(
        desktop.data_dir().join("disposable-trial"),
        desktop.cache_dir().join("disposable-trial"),
    )?;
    if pinned.read_account()?.as_ref() != Some(&account) {
        return Err(BLOCKED.into());
    }
    let _pin_lock = pinned.writer()?;
    pinned.check_integrity(&account)?;
    let pins = pinned
        .read::<Pins>(&account, Record::Journal)?
        .ok_or(BLOCKED)?;
    pins.validate(&account, &org)?;

    let dir = tempfile::tempdir().map_err(|_| BLOCKED)?;
    let store = Store::at(dir.path().join("Data"), dir.path().join("Cache"))?;
    let prefs = preferences();
    {
        let writer = store.writer()?;
        writer.bootstrap(&account)?;
        writer.set_account(Some(&account))?;
        writer.write(&account, Record::Preferences, &prefs)?;
    }
    let app = Desktop {
        review_session: uuid::Uuid::new_v4(),
        store,
        pending: Mutex::default(),
        current: Mutex::default(),
        canceled: Mutex::default(),
        picker: Mutex::default(),
    };
    let launch = app.snapshot()?.ok_or(BLOCKED)?;
    if launch.policy.enabled || launch.preferences != prefs || !launch.history.is_empty() {
        return Err(BLOCKED.into());
    }
    let session = vault::load_session(&account)?;
    TRIAL.set(Some(Trial {
        data: launch.data,
        pins,
        session,
    }));
    let scope = Scope {
        account: account.clone(),
        version: launch.version,
    };
    let manual = app.auto(&scope, |_| {})?;
    if !confirmed(&manual, "Full Auto") {
        return Err(BLOCKED.into());
    }
    app.disposable_daily(&account, &prefs)?;
    let after = app.snapshot()?.ok_or(BLOCKED)?;
    if after.policy.enabled
        || after.inventory.routes.len() != 2
        || after.pairs.len() != 1
        || !matches!(after.history.as_slice(), [daily, foreground]
            if daily.id != manual.id && foreground.id == manual.id
                && confirmed(daily, "Daily") && confirmed(foreground, "Full Auto"))
    {
        return Err(BLOCKED.into());
    }
    Ok(())
}

#[test]
#[ignore = "local GET-only check of two pinned private QA routes with a temporary profile"]
fn private_pair_auto() -> Result<()> {
    if env::var_os("CI").is_some()
        || env::var_os("GITHUB_ACTIONS").is_some()
        || env::var("ROUTESMITH_QA_DISPOSABLE").as_deref() != Ok("auto")
    {
        return Err(BLOCKED.into());
    }
    let result = exercise();
    TRIAL.set(None);
    result.map_err(|_| BLOCKED.into())
}
