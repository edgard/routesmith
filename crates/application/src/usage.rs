//! Account-local write-ahead evidence for AI requests. Never persist provider inputs here.
use crate::Run;
use routesmith_adapters::store::{Record, Store, Writer};
use serde::{Deserialize, Serialize};

pub(crate) const RECORDING: &str =
    "Could not record AI usage locally. Analysis stopped. Check History before trying again.";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Checkpoint {
    pub id: String,
    source: String,
    at: i64,
    sequence: usize,
    pending: bool,
    input_tokens: u64,
    output_tokens: u64,
    cost: Option<f64>,
    partial_cost: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    missing_rates: bool,
}

#[cfg(any(not(feature = "synthetic"), test))]
pub(crate) fn record(
    writer: &Writer<'_>,
    account: &str,
    run: &Run,
    pending: bool,
) -> Result<(), String> {
    let evidence = Checkpoint {
        id: run.id.clone(), // Job::new assigns the same UUID to the worker job and run.
        source: run.source.clone(),
        at: run.at,
        sequence: run.requests + usize::from(pending),
        pending,
        input_tokens: run.input_tokens,
        output_tokens: run.output_tokens,
        cost: run.cost,
        partial_cost: run.partial_cost,
        missing_rates: run.missing_rates,
    };
    writer
        .write(account, Record::Usage, &evidence)
        .map_err(|_| RECORDING.into())
}

pub(crate) fn load(store: &Store, account: &str) -> Result<Option<Checkpoint>, String> {
    Ok(store
        .read::<Option<Checkpoint>>(account, Record::Usage)?
        .flatten())
}

impl Checkpoint {
    pub(crate) fn project(self, status: &str) -> Run {
        let mut run = Run {
            id: self.id,
            at: self.at,
            source: self.source,
            requests: self.sequence.saturating_sub(usize::from(self.pending)),
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            cost: self.cost,
            partial_cost: self.partial_cost,
            missing_rates: self.missing_rates,
            status: status.into(),
            message: match status {
                "active" => "AI analysis in progress. Usage is provisional.",
                "unknown" => "Could not verify whether AI analysis is still running.",
                _ => "AI analysis was interrupted. No requests will be replayed.",
            }
            .into(),
            ..Default::default()
        };
        if self.pending {
            run.uncertain_request = true;
            run.partial_cost = run
                .cost
                .take()
                .filter(|_| run.requests > 0)
                .or(run.partial_cost);
            run.message.push_str(
                " One additional request may have incurred charges. Total estimate unavailable.",
            );
        }
        run
    }
}

// Read intent first: if retirement races this read, the summary is already durable.
pub(crate) fn history(store: &Store, account: &str) -> Result<Vec<Run>, String> {
    let evidence = load(store, account)?;
    let mut history: Vec<Run> = store.read(account, Record::Summary)?.unwrap_or_default();
    if let Some(checkpoint) = evidence
        && !history.iter().any(|r| r.id == checkpoint.id)
    {
        let status = match store.job_active(account, &checkpoint.id) {
            Ok(true) => "active",
            Ok(false) => "interrupted",
            Err(_) => "unknown",
        };
        history.insert(0, checkpoint.project(status));
    }
    Ok(history)
}

#[cfg(all(test, feature = "synthetic"))]
mod tests;

/// The sole writer has been acquired by a new job. Never reconstruct mutation authority.
pub(crate) fn reconcile(store: &Store, writer: &Writer<'_>, account: &str) -> Result<(), String> {
    let Some(checkpoint) = load(store, account)? else {
        return Ok(());
    };
    let mut history: Vec<Run> = store.read(account, Record::Summary)?.unwrap_or_default();
    if !history.iter().any(|r| r.id == checkpoint.id) {
        if store.job_active(account, &checkpoint.id)? {
            return Err(RECORDING.into());
        }
        history.insert(0, checkpoint.project("interrupted"));
        writer.write(account, Record::Summary, &history)?;
    }
    retire(writer, account)
}

/// Only retire evidence once the authoritative summary (including any journal actions) exists.
pub(crate) fn retire(writer: &Writer<'_>, account: &str) -> Result<(), String> {
    writer
        .write(account, Record::Usage, &None::<Checkpoint>)
        .map_err(|_| RECORDING.into())
}
