//! Ordinary inventory reads only. Post-mutation verification must never use this gate.
use super::*;
use crate::store::Store;
use std::{future::poll_fn, task::Poll};

pub(super) struct Discovery<'a> {
    store: &'a Store,
    job: &'a str,
    pub(super) runtime: tokio::runtime::Runtime,
    client: reqwest::Client,
}

impl<'a> Discovery<'a> {
    pub(super) fn new(store: &'a Store, job: &'a str) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| OFFLINE)?;
        let client = transport::async_client().map_err(|_| OFFLINE)?;
        Ok(Self {
            store,
            job,
            runtime,
            client,
        })
    }

    pub(super) async fn handoff<F: Future>(
        &self,
        account: &str,
        request: F,
    ) -> Result<F::Output, String> {
        let mut request = std::pin::pin!(request);
        let mut first = true;
        poll_fn(|cx| {
            if std::mem::take(&mut first) {
                match self
                    .store
                    .discovery_poll(account, self.job, || request.as_mut().poll(cx))
                {
                    Ok(state) => state.map(Ok),
                    Err(e) => Poll::Ready(Err(e)),
                }
            } else {
                request.as_mut().poll(cx).map(Ok)
            }
        })
        .await
    }
}

impl Reader for Discovery<'_> {
    fn get(
        &self,
        resource: Resource,
        url: Url,
        user: &str,
        secret: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        if url.origin().ascii_serialization() != API {
            return Err(INCOMPLETE.into());
        }
        self.runtime.block_on(async {
            let request = self.client.get(url).basic_auth(user, Some(secret)).header(
                ACCEPT,
                if resource == Resource::Gpx {
                    "application/gpx+xml"
                } else {
                    "application/hal+json, application/json"
                },
            );
            let mut response = self
                .handoff(user, request.send())
                .await?
                .map_err(|_| OFFLINE)?;
            let Some(limit) = response_limit(resource, response.status())? else {
                return Ok(None);
            };
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| OFFLINE)? {
                if chunk.len() > limit - bytes.len() {
                    return Err(INCOMPLETE.into());
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(Some(bytes))
        })
    }
}
