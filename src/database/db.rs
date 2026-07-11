use crate::database::models::HealthRecord;
use anyhow::Result;
use rusqlite::Connection;

/// SQLite-backed persistence for health history records.
///
/// The database is stored at the XDG data directory:
///   `~/.local/share/pac-manager/health.db`
///
/// Schema versioning uses `PRAGMA user_version`. The current schema
/// version is 1. Future migrations should increment this and add
/// migration logic in `run_migrations()`.
const SCHEMA_VERSION: u32 = 1;

pub struct Database {
    pub(crate) conn: Connection,
}

impl Database {
    /// Open (or create) the health database. Creates the schema if it
    /// doesn't exist, and runs any pending migrations.
    pub fn open() -> Result<Self> {
        let path = db_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;")?;
        let mut db = Self { conn };
        db.run_migrations()?;
        Ok(db)
    }

    /// Insert a single health record.
    pub fn insert_health(&self, record: &HealthRecord) -> Result<()> {
        self.conn.execute(
            "INSERT INTO health (timestamp, score, cpu_usage, memory_pct) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![record.timestamp, record.score, record.cpu_usage, record.memory_pct],
        )?;
        Ok(())
    }

    /// Insert multiple health records in a single transaction.
    /// This is more efficient than calling `insert_health()` in a loop
    /// because it wraps all inserts in a single transaction and commits
    /// once at the end.
    pub fn insert_health_batch(&self, records: &[HealthRecord]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO health (timestamp, score, cpu_usage, memory_pct) VALUES (?1, ?2, ?3, ?4)"
            )?;
            for r in records {
                stmt.execute(rusqlite::params![r.timestamp, r.score, r.cpu_usage, r.memory_pct])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Retrieve the N most recent health records, newest first.
    pub fn get_recent_health(&self, limit: usize) -> Result<Vec<HealthRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT timestamp, score, cpu_usage, memory_pct FROM health ORDER BY id DESC LIMIT ?1"
        )?;
        let rows = stmt.query_map(rusqlite::params![limit], |row| {
            Ok(HealthRecord {
                timestamp: row.get(0)?,
                score: row.get(1)?,
                cpu_usage: row.get(2)?,
                memory_pct: row.get(3)?,
            })
        })?;
        let mut records = Vec::new();
        for r in rows {
            records.push(r?);
        }
        Ok(records)
    }

    /// Prune health records, keeping only the most recent `keep` rows.
    /// This prevents unbounded growth of the health history table.
    pub fn prune_health(&self, keep: usize) -> Result<usize> {
        // Delete all rows whose id is not among the latest `keep` rows.
        // The subselect is indexed by the primary key so it's efficient.
        let result = self.conn.execute(
            "DELETE FROM health WHERE id NOT IN (SELECT id FROM health ORDER BY id DESC LIMIT ?1)",
            rusqlite::params![keep],
        )?;
        Ok(result)
    }

    /// Run schema migrations. Uses `PRAGMA user_version` to track the
    /// current schema version. Only new migrations are applied.
    fn run_migrations(&mut self) -> Result<()> {
        let current_version: u32 = self.conn.pragma_query_value(None, "user_version", |r| r.get(0))?;

        if current_version < 1 {
            // Initial schema — version 1
            self.conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS health (
                    id         INTEGER PRIMARY KEY AUTOINCREMENT,
                    timestamp  TEXT    NOT NULL,
                    score      REAL    NOT NULL,
                    cpu_usage  REAL    NOT NULL,
                    memory_pct REAL    NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_health_timestamp ON health(timestamp);"
            )?;
            self.conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }

        // Future migrations go here:
        // if current_version < 2 { ... }

        Ok(())
    }
}

/// Compute the database path using XDG data directory conventions.
fn db_path() -> std::path::PathBuf {
    directories::ProjectDirs::from("", "", "pac-manager")
        .map(|d| d.data_dir().join("health.db"))
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp/pac-manager/health.db"))
}
