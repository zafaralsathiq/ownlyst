//! Local-first append-only Vault schema for WASM SQLite over OPFS.
//!
//! One canonical SQLite schema shared across Web, Desktop, and Android:
//! zero dialect drift, content-addressed blob refs, and an append-only
//! `vault_events` log ready for future E2EE device-to-device sync.

use serde::{Deserialize, Serialize};

pub const VAULT_SCHEMA_VERSION: u32 = 1;

/// Idempotent SQLite DDL executed inside `vault.worker.ts` on first open.
pub const VAULT_MIGRATION_V1_SQL: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS vault_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id TEXT NOT NULL UNIQUE,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    op TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS documents (
    id TEXT PRIMARY KEY,
    revision INTEGER NOT NULL,
    kind TEXT NOT NULL,
    status TEXT NOT NULL,
    doc_number TEXT NOT NULL,
    issue_date TEXT NOT NULL,
    currency TEXT NOT NULL,
    place_of_supply TEXT,
    seller_name TEXT NOT NULL,
    seller_gstin TEXT,
    buyer_name TEXT NOT NULL,
    buyer_gstin TEXT,
    grand_total_minor INTEGER NOT NULL,
    tax_total_minor INTEGER NOT NULL,
    ir_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS parties (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    gstin TEXT,
    state_code TEXT,
    address TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS catalog_items (
    id TEXT PRIMARY KEY,
    description TEXT NOT NULL,
    hsn_sac TEXT NOT NULL,
    default_slab_bps INTEGER NOT NULL,
    unit_price_minor INTEGER NOT NULL,
    currency TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS blobs (
    sha256 TEXT PRIMARY KEY,
    mime_type TEXT NOT NULL,
    byte_length INTEGER NOT NULL,
    opfs_path TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_documents_status_date ON documents(status, issue_date DESC);
CREATE INDEX IF NOT EXISTS idx_documents_buyer_gstin ON documents(buyer_gstin);
CREATE INDEX IF NOT EXISTS idx_parties_gstin ON parties(gstin);
CREATE INDEX IF NOT EXISTS idx_events_entity ON vault_events(entity_type, entity_id);

INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', '1');
"#;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerRow {
    pub id: String,
    pub revision: u32,
    pub kind: String,
    pub status: String,
    pub doc_number: String,
    pub issue_date: String,
    pub currency: String,
    pub buyer_name: String,
    pub buyer_gstin: Option<String>,
    pub grand_total_minor: i64,
    pub tax_total_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GstPeriodSummary {
    pub period: String,
    pub document_count: u32,
    pub taxable_minor: i64,
    pub tax_minor: i64,
    pub gross_minor: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_v1_defines_all_core_tables() {
        for table in [
            "meta",
            "vault_events",
            "documents",
            "parties",
            "catalog_items",
            "blobs",
        ] {
            assert!(
                VAULT_MIGRATION_V1_SQL.contains(&format!("CREATE TABLE IF NOT EXISTS {table}")),
                "missing table {table}"
            );
        }
        assert!(VAULT_MIGRATION_V1_SQL.contains("idx_documents_status_date"));
    }
}
