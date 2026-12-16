//! The taps read but not yet on the server, in a SQLite file, so that a lost connection or a
//! restart loses nothing.

use std::path::Path;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};

use crate::{Result, Tap};

/// A tap refused, say for a PIN nobody has yet, is offered again after this long.
const AGAIN_AFTER: i64 = 24 * 60 * 60;
/// Past this the server takes nothing.
const TOO_OLD_DAYS: i64 = 62;

pub struct Buffer {
    pool: SqlitePool,
}

/// A tap with its place in the buffer.
pub struct Kept {
    pub id: i64,
    pub tap: Tap,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub pending: i64,
    pub sent: i64,
    pub rejected: i64,
}

impl Buffer {
    pub async fn open(path: &Path) -> Result<Self> {
        let options = SqliteConnectOptions::new().filename(path).create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS taps (
                id INTEGER PRIMARY KEY,
                pin TEXT NOT NULL,
                at TEXT NOT NULL,
                direction TEXT NOT NULL,
                state TEXT NOT NULL DEFAULT 'pending',
                reason TEXT,
                tried_at INTEGER,
                UNIQUE (pin, at, direction)
            )",
        )
        .execute(&pool)
        .await?;
        sqlx::query("CREATE TABLE IF NOT EXISTS notes (name TEXT PRIMARY KEY, value TEXT NOT NULL)")
            .execute(&pool)
            .await?;

        Ok(Self { pool })
    }

    /// Keeps the taps not seen before, and says how many those were.
    pub async fn add(&self, taps: &[Tap]) -> Result<u64> {
        let mut transaction = self.pool.begin().await?;
        let mut added = 0;
        for tap in taps {
            added += sqlx::query("INSERT OR IGNORE INTO taps (pin, at, direction) VALUES (?, ?, ?)")
                .bind(&tap.pin)
                .bind(&tap.at)
                .bind(&tap.direction)
                .execute(&mut *transaction)
                .await?
                .rows_affected();
        }
        transaction.commit().await?;

        Ok(added)
    }

    /// The oldest taps to send now: those never sent, and those refused a day ago or more.
    pub async fn due(&self, now: i64, limit: usize) -> Result<Vec<Kept>> {
        let rows: Vec<(i64, String, String, String)> = sqlx::query_as(
            "SELECT id, pin, at, direction FROM taps
             WHERE state = 'pending'
                OR (state = 'rejected' AND tried_at <= ? AND unixepoch(at) >= ?)
             ORDER BY unixepoch(at), id LIMIT ?",
        )
        .bind(now - AGAIN_AFTER)
        .bind(now - TOO_OLD_DAYS * 24 * 60 * 60)
        .bind(i64::try_from(limit)?)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|(id, pin, at, direction)| Kept {
                id,
                tap: Tap { pin, at, direction },
            })
            .collect())
    }

    /// Writes down what became of a batch the server answered: every tap of it is on the server but
    /// for those `rejected`, given by their place in the batch.
    pub async fn settle(&self, batch: &[Kept], rejected: &[(usize, String)], now: i64) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        for (place, kept) in batch.iter().enumerate() {
            let reason = rejected.iter().find(|(at, _)| *at == place).map(|(_, reason)| reason);
            let state = if reason.is_some() { "rejected" } else { "sent" };
            sqlx::query("UPDATE taps SET state = ?, reason = ?, tried_at = ? WHERE id = ?")
                .bind(state)
                .bind(reason)
                .bind(now)
                .bind(kept.id)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;

        Ok(())
    }

    /// Offers every refused tap again now.
    pub async fn retry_rejected(&self) -> Result<u64> {
        let done = sqlx::query("UPDATE taps SET state = 'pending' WHERE state = 'rejected'")
            .execute(&self.pool)
            .await?;

        Ok(done.rows_affected())
    }

    pub async fn counts(&self) -> Result<Counts> {
        let rows: Vec<(String, i64)> = sqlx::query_as("SELECT state, count(*) FROM taps GROUP BY state")
            .fetch_all(&self.pool)
            .await?;
        let mut counts = Counts::default();
        for (state, number) in rows {
            match state.as_str() {
                "pending" => counts.pending = number,
                "sent" => counts.sent = number,
                _ => counts.rejected = number,
            }
        }

        Ok(counts)
    }

    /// Why taps were refused, and how many for each reason.
    pub async fn reasons(&self) -> Result<Vec<(String, i64)>> {
        let rows =
            sqlx::query_as("SELECT coalesce(reason, ''), count(*) FROM taps WHERE state = 'rejected' GROUP BY reason")
                .fetch_all(&self.pool)
                .await?;

        Ok(rows)
    }

    pub async fn note(&self, name: &str) -> Result<Option<String>> {
        let row: Option<(String,)> = sqlx::query_as("SELECT value FROM notes WHERE name = ?")
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;

        Ok(row.map(|(value,)| value))
    }

    pub async fn set_note(&self, name: &str, value: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO notes (name, value) VALUES (?, ?) ON CONFLICT (name) DO UPDATE SET value = excluded.value",
        )
        .bind(name)
        .bind(value)
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}
