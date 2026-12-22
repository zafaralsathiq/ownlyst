/// <reference lib="webworker" />

import type { VaultWorkerEvent, VaultWorkerRequest } from '../runtime/storage/types';

/** Mirrors `ownlyst_core::vault::VAULT_MIGRATION_V1_SQL`. */
const VAULT_MIGRATION_V1_SQL = `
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
`;

interface SqliteDatabase {
	exec: (opts: {
		sql: string;
		bind?: unknown[];
		rowMode?: 'object' | 'array';
		returnValue?: 'resultRows';
	}) => unknown[];
	close?: () => void;
}

interface Sqlite3Module {
	oo1: {
		OpfsDb?: new (filename: string, flags?: string) => SqliteDatabase;
		DB: new (filename: string, flags?: string) => SqliteDatabase;
	};
	capi?: {
		sqlite3_js_db_export?: (db: SqliteDatabase) => Uint8Array;
	};
}

type SqliteInitFn = () => Promise<Sqlite3Module>;

const SQLITE_WASM_URL = '/wasm/sqlite/sqlite3.js';
const DB_PATH = '/ownlyst-vault.sqlite3';
const ctx = self as unknown as DedicatedWorkerGlobalScope;

let dbPromise: Promise<{ db: SqliteDatabase; sqlite3: Sqlite3Module; opfsBacked: boolean }> | null =
	null;

class VaultUnavailableError extends Error {
	constructor(message: string) {
		super(message);
		this.name = 'VaultUnavailableError';
	}
}

async function openDatabase(): Promise<{
	db: SqliteDatabase;
	sqlite3: Sqlite3Module;
	opfsBacked: boolean;
}> {
	try {
		const url = new URL(SQLITE_WASM_URL, self.location.origin).href;
		const mod = (await import(/* @vite-ignore */ url)) as { default?: SqliteInitFn };
		if (typeof mod.default !== 'function') {
			throw new Error('SQLite WASM default initializer missing.');
		}
		const sqlite3 = await mod.default();
		const opfsBacked = typeof sqlite3.oo1.OpfsDb === 'function';
		const db = opfsBacked
			? new sqlite3.oo1.OpfsDb!(DB_PATH, 'ct')
			: new sqlite3.oo1.DB(':memory:', 'ct');
		db.exec({ sql: VAULT_MIGRATION_V1_SQL });
		return { db, sqlite3, opfsBacked };
	} catch (cause) {
		const detail = cause instanceof Error ? cause.message : String(cause);
		throw new VaultUnavailableError(
			`WASM SQLite runtime not found at ${SQLITE_WASM_URL}. Provide @sqlite.org/sqlite-wasm assets there to enable the OPFS Vault. (${detail})`,
		);
	}
}

function getDb() {
	dbPromise ??= openDatabase().catch((error) => {
		dbPromise = null;
		throw error;
	});
	return dbPromise;
}

function reply(event: VaultWorkerEvent, transfer?: Transferable[]) {
	if (transfer?.length) {
		ctx.postMessage(event, transfer);
	} else {
		ctx.postMessage(event);
	}
}

async function handleRequest(req: VaultWorkerRequest) {
	try {
		const { db, sqlite3, opfsBacked } = await getDb();

		switch (req.type) {
			case 'init': {
				reply({ type: 'ok', id: req.id, payload: { schemaVersion: 1, opfsBacked } });
				return;
			}
			case 'list-documents': {
				const rows = req.status
					? db.exec({
							sql: `SELECT id, revision, kind, status, doc_number, issue_date, currency, buyer_name, buyer_gstin, grand_total_minor, tax_total_minor FROM documents WHERE status = ? ORDER BY issue_date DESC, updated_at DESC`,
							bind: [req.status],
							rowMode: 'object',
							returnValue: 'resultRows',
						})
					: db.exec({
							sql: `SELECT id, revision, kind, status, doc_number, issue_date, currency, buyer_name, buyer_gstin, grand_total_minor, tax_total_minor FROM documents ORDER BY issue_date DESC, updated_at DESC`,
							rowMode: 'object',
							returnValue: 'resultRows',
						});
				reply({ type: 'ok', id: req.id, payload: rows });
				return;
			}
			case 'save-document': {
				const now = new Date().toISOString();
				const irJson = JSON.stringify(req.doc);
				const eventId = `${req.doc.id}:rev${req.doc.revision}:${Date.now()}`;
				db.exec({
					sql: `INSERT OR REPLACE INTO documents (id, revision, kind, status, doc_number, issue_date, currency, place_of_supply, seller_name, seller_gstin, buyer_name, buyer_gstin, grand_total_minor, tax_total_minor, ir_json, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
					bind: [
						req.doc.id,
						req.doc.revision,
						req.doc.kind,
						req.doc.status,
						req.doc.number.value,
						req.doc.issue_date.value,
						req.doc.currency,
						req.doc.place_of_supply ?? null,
						req.doc.seller.name.value,
						req.doc.seller.gstin?.value ?? null,
						req.doc.buyer.name.value,
						req.doc.buyer.gstin?.value ?? null,
						req.grandTotalMinor,
						req.taxTotalMinor,
						irJson,
						now,
					],
				});
				db.exec({
					sql: `INSERT OR IGNORE INTO vault_events (event_id, entity_type, entity_id, op, payload_json, created_at) VALUES (?, 'document', ?, 'upsert', ?, ?)`,
					bind: [eventId, req.doc.id, irJson, now],
				});
				reply({ type: 'ok', id: req.id, payload: null });
				return;
			}
			case 'list-parties': {
				const rows = db.exec({
					sql: `SELECT id, name, gstin, state_code, address, updated_at FROM parties ORDER BY name ASC`,
					rowMode: 'object',
					returnValue: 'resultRows',
				});
				reply({ type: 'ok', id: req.id, payload: rows });
				return;
			}
			case 'list-catalog-items': {
				const rows = db.exec({
					sql: `SELECT id, description, hsn_sac, default_slab_bps, unit_price_minor, currency, updated_at FROM catalog_items ORDER BY description ASC`,
					rowMode: 'object',
					returnValue: 'resultRows',
				});
				reply({ type: 'ok', id: req.id, payload: rows });
				return;
			}
			case 'gst-summary': {
				const rows = db.exec({
					sql: `SELECT substr(issue_date, 1, 7) AS period, COUNT(*) AS document_count, SUM(grand_total_minor - tax_total_minor) AS taxable_minor, SUM(tax_total_minor) AS tax_minor, SUM(grand_total_minor) AS gross_minor FROM documents WHERE status IN ('issued', 'paid') GROUP BY substr(issue_date, 1, 7) ORDER BY period DESC`,
					rowMode: 'object',
					returnValue: 'resultRows',
				});
				reply({ type: 'ok', id: req.id, payload: rows });
				return;
			}
			case 'export-db': {
				const exportFn = sqlite3.capi?.sqlite3_js_db_export;
				if (typeof exportFn !== 'function') {
					throw new Error('SQLite export helper is unavailable.');
				}
				const raw = exportFn(db);
				const buffer = raw.buffer.slice(
					raw.byteOffset,
					raw.byteOffset + raw.byteLength,
				) as ArrayBuffer;
				reply({ type: 'ok', id: req.id, payload: buffer }, [buffer]);
			}
		}
	} catch (cause) {
		reply({
			type: 'error',
			id: req.id,
			message: cause instanceof Error ? cause.message : String(cause),
			unavailable: cause instanceof VaultUnavailableError,
		});
	}
}

ctx.addEventListener('message', (event: MessageEvent<VaultWorkerRequest>) => {
	void handleRequest(event.data);
});
