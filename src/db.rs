use anyhow::Result;
use chrono::{Local, NaiveDate};
use rusqlite::{params, Connection};
use std::path::Path;

pub struct Db {
    conn: Connection,
}

#[derive(Clone)]
pub struct DayUsage {
    pub day: String,       // ISO 'YYYY-MM-DD'
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(p) = path.parent() { std::fs::create_dir_all(p)?; }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS usage (
                day TEXT PRIMARY KEY,
                rx_bytes INTEGER NOT NULL DEFAULT 0,
                tx_bytes INTEGER NOT NULL DEFAULT 0
            );",
        )?;
        Ok(Self { conn })
    }

    pub fn add_today(&self, drx: u64, dtx: u64) -> Result<()> {
        let today = Local::now().date_naive().to_string();
        self.conn.execute(
            "INSERT INTO usage(day, rx_bytes, tx_bytes) VALUES(?1, ?2, ?3)
             ON CONFLICT(day) DO UPDATE SET rx_bytes = rx_bytes + excluded.rx_bytes,
                                            tx_bytes = tx_bytes + excluded.tx_bytes",
            params![today, drx as i64, dtx as i64],
        )?;
        Ok(())
    }

    pub fn today(&self) -> Result<DayUsage> {
        let today = Local::now().date_naive().to_string();
        let row = self.conn.query_row(
            "SELECT day, rx_bytes, tx_bytes FROM usage WHERE day = ?1",
            params![today],
            |r| Ok(DayUsage {
                day: r.get::<_, String>(0)?,
                rx_bytes: r.get::<_, i64>(1)? as u64,
                tx_bytes: r.get::<_, i64>(2)? as u64,
            }),
        );
        Ok(row.unwrap_or(DayUsage { day: today, rx_bytes: 0, tx_bytes: 0 }))
    }

    pub fn range(&self, days: i64) -> Result<Vec<DayUsage>> {
        let since = (Local::now().date_naive() - chrono::Duration::days(days - 1)).to_string();
        let mut stmt = self.conn.prepare(
            "SELECT day, rx_bytes, tx_bytes FROM usage WHERE day >= ?1 ORDER BY day DESC",
        )?;
        let rows = stmt.query_map(params![since], |r| Ok(DayUsage {
            day: r.get::<_, String>(0)?,
            rx_bytes: r.get::<_, i64>(1)? as u64,
            tx_bytes: r.get::<_, i64>(2)? as u64,
        }))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn monthly(&self) -> Result<Vec<(String, u64, u64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT substr(day,1,7) AS m, SUM(rx_bytes), SUM(tx_bytes)
             FROM usage GROUP BY m ORDER BY m DESC",
        )?;
        let rows = stmt.query_map([], |r| Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)? as u64,
            r.get::<_, i64>(2)? as u64,
        )))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }
}

pub fn fmt_day(iso: &str) -> String {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d")
        .map(|d| d.format("%d-%b-%y").to_string())
        .unwrap_or_else(|_| iso.to_string())
}

pub fn fmt_month(iso_month: &str) -> String {
    NaiveDate::parse_from_str(&format!("{iso_month}-01"), "%Y-%m-%d")
        .map(|d| d.format("%b-%y").to_string())
        .unwrap_or_else(|_| iso_month.to_string())
}
