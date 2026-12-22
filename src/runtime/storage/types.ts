import type { DocumentIR } from '../core';

export interface LedgerRow {
	id: string;
	revision: number;
	kind: DocumentIR['kind'];
	status: DocumentIR['status'];
	doc_number: string;
	issue_date: string;
	currency: string;
	buyer_name: string;
	buyer_gstin: string | null;
	grand_total_minor: number;
	tax_total_minor: number;
}

export interface GstPeriodSummary {
	period: string;
	document_count: number;
	taxable_minor: number;
	tax_minor: number;
	gross_minor: number;
}

export interface PartyRecord {
	id: string;
	name: string;
	gstin: string | null;
	state_code: string | null;
	address: string;
	updated_at: string;
}

export interface CatalogItemRecord {
	id: string;
	description: string;
	hsn_sac: string;
	default_slab_bps: number;
	unit_price_minor: number;
	currency: string;
	updated_at: string;
}

/**
 * Single persistence boundary backed by WASM SQLite over OPFS (`vault.worker.ts`).
 * UI components never touch SQL, OPFS handles, or localStorage directly.
 */
export interface VaultPort {
	init(): Promise<{ schemaVersion: number; opfsBacked: boolean }>;
	listDocuments(status?: DocumentIR['status']): Promise<LedgerRow[]>;
	saveDocument(doc: DocumentIR, grandTotalMinor: number, taxTotalMinor: number): Promise<void>;
	listParties(): Promise<PartyRecord[]>;
	listCatalogItems(): Promise<CatalogItemRecord[]>;
	summarizeGstByMonth(): Promise<GstPeriodSummary[]>;
	exportDatabaseBytes(): Promise<Uint8Array>;
}

export type VaultWorkerRequest =
	| { type: 'init'; id: number }
	| { type: 'list-documents'; id: number; status?: DocumentIR['status'] }
	| {
			type: 'save-document';
			id: number;
			doc: DocumentIR;
			grandTotalMinor: number;
			taxTotalMinor: number;
	  }
	| { type: 'list-parties'; id: number }
	| { type: 'list-catalog-items'; id: number }
	| { type: 'gst-summary'; id: number }
	| { type: 'export-db'; id: number };

export type VaultWorkerEvent =
	| { type: 'ok'; id: number; payload: unknown }
	| { type: 'error'; id: number; message: string; unavailable?: boolean };
