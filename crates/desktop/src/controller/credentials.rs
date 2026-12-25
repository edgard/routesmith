//! Session-only vault availability, independent of transient command notices.
use super::*;
use routesmith_application::CredentialReport;

type Status = Result<bool, String>;
#[derive(Default)]
pub(super) struct Access {
    account: String,
    endpoint: String,
    entries: [Option<Status>; 3],
    probe: Option<Task<()>>,
    checking: Option<&'static str>,
}

fn index(service: &str) -> usize {
    match service {
        "komoot" => 0,
        "ai" => 1,
        "nextgis" => 2,
        _ => unreachable!(),
    }
}

impl Access {
    pub(super) fn begin(&mut self, service: &'static str) {
        self.probe = None;
        if service == "all" {
            self.entries = Default::default();
        } else {
            self.entries[index(service)] = None;
        }
        self.checking = Some(service);
    }
    fn matches(&self, s: &Snapshot) -> bool {
        self.account == s.account && self.endpoint == s.preferences.ai
    }
    fn bind(&mut self, s: &Snapshot) {
        if !self.matches(s) {
            *self = Self {
                account: s.account.clone(),
                endpoint: s.preferences.ai.clone(),
                ..Default::default()
            };
        }
    }
    pub(super) fn set(&mut self, s: &Snapshot, service: &str, value: Status) {
        self.bind(s);
        self.entries[index(service)] = Some(value);
    }
    pub(super) fn accept(&mut self, s: &Snapshot, report: CredentialReport) {
        if report.account != s.account || report.endpoint != s.preferences.ai {
            return;
        }
        self.bind(s);
        self.entries = [report.komoot, report.ai, report.nextgis].map(Some);
    }
    pub(super) fn needs_ai_key(&self, s: &Snapshot) -> bool {
        self.account == s.account
            && self.entries[1]
                .as_ref()
                .is_some_and(|v| self.endpoint != s.preferences.ai || *v == Ok(false))
    }
}

#[derive(Clone, Copy)]
pub(crate) enum CredentialState<'a> {
    Available,
    Missing,
    Unavailable(&'a str),
    Checking,
    Unknown,
}

impl CredentialState<'_> {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Available => "Available",
            Self::Missing => "Not set",
            Self::Unavailable(_) => "Access unavailable",
            Self::Checking => "Checking access…",
            Self::Unknown => "Not checked",
        }
    }
}

impl Controller {
    pub(crate) fn credential_status(&self, service: &str) -> String {
        let state = self.credential_state(service);
        match state {
            CredentialState::Unavailable(message) => format!("{} · {message}", state.label()),
            _ => state.label().into(),
        }
    }
    pub(crate) fn credential_state(&self, service: &str) -> CredentialState<'_> {
        use CredentialState::*;
        let a = &self.credentials;
        if a.checking
            .is_some_and(|name| name == "all" || service == name)
        {
            return Checking;
        }
        match &a.entries[index(service)] {
            Some(Ok(true)) => Available,
            Some(Ok(false)) => Missing,
            Some(Err(message)) => Unavailable(message),
            None if a.probe.is_some() => Checking,
            None => Unknown,
        }
    }
    pub(crate) fn checking_credentials(&self) -> bool {
        self.credentials.checking.is_some()
    }
    pub(crate) fn checking_profile(&self) -> bool {
        self.credentials.probe.is_some()
    }
    pub(crate) fn access_warning(&self) -> Option<String> {
        self.access_problem([true; 3])
    }
    pub(crate) fn access_problem(&self, fields: [bool; 3]) -> Option<String> {
        let s = self.snapshot()?;
        let a = &self.credentials;
        if !a.matches(s) {
            return None;
        }
        let mut names = vec![];
        if matches!(a.entries[0], Some(Err(_) | Ok(false))) {
            names.push("Komoot");
        }
        if fields[0] && matches!(a.entries[1], Some(Err(_))) {
            names.push("AI");
        }
        if (fields[0] || fields[2])
            && s.preferences.nextgis
            && matches!(a.entries[2], Some(Err(_) | Ok(false)))
        {
            names.push("NextGIS");
        }
        (!names.is_empty()).then(|| format!("Check access: {}", names.join(", ")))
    }
    pub(crate) fn check_all_credentials(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.revoking {
            return;
        }
        let (Some(app), Some(s)) = (
            self.desktop.clone(),
            self.snapshot().filter(|s| !s.synthetic),
        ) else {
            return;
        };
        let request = scope(s);
        self.credentials.begin("all");
        self.command(cx, move |_| {
            let report = app.credentials(&request, true)?;
            Ok((app, Outcome::Credentials(report)))
        });
    }
    pub(super) fn check_profile_access(&mut self, cx: &mut Context<Self>) {
        let a = &mut self.credentials;
        a.checking = None;
        let (Some(app), Some(index)) = (self.desktop.clone(), self.index.as_ref()) else {
            *a = Default::default();
            return;
        };
        let s = &index.snapshot;
        if s.synthetic {
            return;
        }
        a.bind(s);
        if a.probe.is_some() || a.entries.iter().all(Option::is_some) {
            return;
        }
        let request = scope(s);
        // Never block launch, occupy the Stop executor or request OS prompts.
        let work = cx
            .background_executor()
            .spawn(async move { app.credentials(&request, false) });
        a.probe = Some(cx.spawn(async move |owner, cx| {
            let result = work.await;
            let _ = owner.update(cx, |v, cx| {
                let a = &mut v.credentials;
                a.probe = None;
                let Some(index) = &v.index else {
                    return;
                };
                let s = &index.snapshot;
                if !a.matches(s) {
                    return;
                }
                match result {
                    Ok(report) => a.accept(s, report),
                    Err(_) => {
                        for entry in &mut a.entries {
                            entry.get_or_insert_with(|| {
                                Err("Open Connections and check again.".into())
                            });
                        }
                    }
                }
                cx.notify();
            });
        }));
    }
}
