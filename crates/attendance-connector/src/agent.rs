//! One round of work, and the rounds repeated for as long as the program runs.

use std::time::{Duration, Instant};

use crate::buffer::Buffer;
use crate::config::Config;
use crate::send::{self, BATCH, Outcome};
use crate::{Result, Tap, source};

/// Sends everything that is due, a batch at a time. Says how many taps the server now has, or what
/// stopped it; what was not sent stays for next time.
pub async fn deliver(
    client: &reqwest::Client,
    config: &Config,
    buffer: &Buffer,
) -> Result<std::result::Result<usize, Outcome>> {
    let mut delivered = 0;
    loop {
        let now = jiff::Timestamp::now().as_second();
        let batch = buffer.due(now, BATCH).await?;
        if batch.is_empty() {
            return Ok(Ok(delivered));
        }
        let taps: Vec<Tap> = batch.iter().map(|kept| kept.tap.clone()).collect();
        match send::send(client, config, &taps, now).await? {
            Outcome::Taken(answer) => {
                tracing::info!(
                    accepted = answer.accepted,
                    duplicate = answer.duplicate,
                    ignored = answer.ignored,
                    rejected = answer.rejected.len(),
                    "sent"
                );
                let rejected: Vec<(usize, String)> = answer
                    .rejected
                    .into_iter()
                    .filter_map(|one| Some((one.line.checked_sub(1)?, one.reason)))
                    .collect();
                delivered += batch.len() - rejected.len().min(batch.len());
                buffer.settle(&batch, &rejected, now).await?;
            }
            stopped => return Ok(Err(stopped)),
        }
    }
}

/// Reads and sends until the process is told to stop. A source or server that fails is tried again;
/// nothing read is dropped.
pub async fn run(config: &Config, buffer: &Buffer) -> Result<()> {
    let client = send::client()?;
    let interval = Duration::from_secs(config.interval_seconds.max(5));
    let (mut next_read, mut next_send) = (Instant::now(), Instant::now());
    let mut failures = 0;
    loop {
        if Instant::now() >= next_read {
            match source::collect(config, buffer).await {
                Ok(0) => {}
                Ok(added) => tracing::info!(added, "read from the source"),
                Err(error) => tracing::warn!("source not read: {error}"),
            }
            next_read = Instant::now() + interval;
        }
        if Instant::now() >= next_send {
            let wait = match deliver(&client, config, buffer).await {
                Ok(Ok(_)) => {
                    failures = 0;
                    interval
                }
                Ok(Err(Outcome::Refused(why))) => {
                    tracing::error!("server refused, check the configuration: {why}");
                    send::LONGEST_WAIT
                }
                Ok(Err(stopped)) => {
                    failures += 1;
                    let wait = send::backoff(failures);
                    tracing::warn!(?stopped, ?wait, "server not reached");
                    wait
                }
                Err(error) => {
                    failures += 1;
                    tracing::warn!("not sent: {error}");
                    send::backoff(failures)
                }
            };
            next_send = Instant::now() + wait;
        }
        tokio::select! {
            () = tokio::time::sleep_until(next_read.min(next_send).into()) => {}
            stop = tokio::signal::ctrl_c() => return Ok(stop?),
        }
    }
}
