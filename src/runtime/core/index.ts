import type { NormalizedBBox, PageGraphPage } from '../../lib/protocol';

export interface Money {
	amount_minor: number;
	currency: string;
}

export interface FieldProvenance {
	source_blob_hash: string;
	page: number;
	bbox: NormalizedBBox;
	confidence: number;
	method: 'text-layer' | 'ocr' | 'layout-net' | 'user';
}

export interface Tracked<T> {
	value: T;
	provenance?: FieldProvenance;
}

export type TaxScheme =
	| {
			kind: 'gst_india';
			hsn_sac: string;
			slab_bps: number;
			cgst_bps: number;
			sgst_bps: number;
			igst_bps: number;
			cess_bps?: number;
			reverse_charge?: boolean;
	  }
	| { kind: 'flat'; rate_bps: number; label: string }
	| { kind: 'vat'; rate_bps: number; reverse_charge?: boolean }
	| { kind: 'none' };

export interface Party {
	id: string;
	name: Tracked<string>;
	gstin?: Tracked<string>;
	state_code?: string;
	address: Tracked<string>;
}

export interface LineItem {
	id: string;
	description: Tracked<string>;
	quantity_milli: number;
	unit_price: Tracked<Money>;
	tax: TaxScheme;
}

export interface DocumentIR {
	id: string;
	revision: number;
	kind: 'invoice' | 'receipt' | 'quote' | 'purchase_order' | 'credit_note';
	status: 'inbox' | 'draft' | 'issued' | 'paid' | 'void';
	currency: string;
	place_of_supply?: string;
	number: Tracked<string>;
	issue_date: Tracked<string>;
	due_date?: Tracked<string>;
	seller: Party;
	buyer: Party;
	items: LineItem[];
	notes?: string;
	source_blob_hashes: string[];
}

export interface ExtractionResult {
	draft: DocumentIR;
	warnings: string[];
	extracted_fields: number;
}

interface OwnlystCoreWasm {
	default: (moduleOrPath?: string | URL) => Promise<unknown>;
	validate_gstin_js: (gstin: string) => void;
	extract_draft_from_page_graph_json: (pageGraphJson: string, sourceBlobHash: string) => string;
}

const CORE_WASM_URL = '/wasm/ownlyst_core/ownlyst_core.js';
let corePromise: Promise<OwnlystCoreWasm> | null = null;

export async function loadOwnlystCore(): Promise<OwnlystCoreWasm> {
	if (!corePromise) {
		corePromise = (async () => {
			const url = new URL(CORE_WASM_URL, window.location.origin).href;
			const mod = (await import(/* @vite-ignore */ url)) as OwnlystCoreWasm;
			await mod.default();
			return mod;
		})().catch((error) => {
			corePromise = null;
			throw error;
		});
	}
	return corePromise;
}

export async function extractDraftFromPageGraph(
	pages: PageGraphPage[],
	sourceBlobHash: string,
): Promise<ExtractionResult> {
	const core = await loadOwnlystCore();
	const raw = core.extract_draft_from_page_graph_json(JSON.stringify(pages), sourceBlobHash);
	return JSON.parse(raw) as ExtractionResult;
}
