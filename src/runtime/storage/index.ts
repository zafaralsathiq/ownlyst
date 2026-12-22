import type { DocumentIR } from '../core';
import type {
	CatalogItemRecord,
	GstPeriodSummary,
	LedgerRow,
	PartyRecord,
	VaultPort,
	VaultWorkerEvent,
	VaultWorkerRequest,
} from './types';

export type {
	CatalogItemRecord,
	GstPeriodSummary,
	LedgerRow,
	PartyRecord,
	VaultPort,
} from './types';

export class VaultUnavailableError extends Error {
	constructor(message: string) {
		super(message);
		this.name = 'VaultUnavailableError';
	}
}

interface PendingCall {
	resolve: (payload: unknown) => void;
	reject: (error: Error) => void;
}

let worker: Worker | null = null;
let nextId = 1;
const pending = new Map<number, PendingCall>();

function getWorker(): Worker {
	if (!worker) {
		worker = new Worker(new URL('../../workers/vault.worker.ts', import.meta.url), {
			type: 'module',
			name: 'ownlyst-vault',
		});
		worker.addEventListener('message', (event: MessageEvent<VaultWorkerEvent>) => {
			const msg = event.data;
			const call = pending.get(msg.id);
			if (!call) return;
			pending.delete(msg.id);
			if (msg.type === 'ok') {
				call.resolve(msg.payload);
				return;
			}
			call.reject(
				msg.unavailable ? new VaultUnavailableError(msg.message) : new Error(msg.message),
			);
		});
		worker.addEventListener('error', (event) => {
			const err = new Error(event.message || 'The Vault SQLite worker crashed.');
			for (const call of pending.values()) call.reject(err);
			pending.clear();
			worker?.terminate();
			worker = null;
		});
	}
	return worker;
}

type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;

function send<T>(request: DistributiveOmit<VaultWorkerRequest, 'id'>): Promise<T> {
	const id = nextId++;
	const target = getWorker();
	const message = { ...request, id } as VaultWorkerRequest;
	return new Promise<T>((resolve, reject) => {
		pending.set(id, {
			resolve: (payload) => resolve(payload as T),
			reject,
		});
		target.postMessage(message);
	});
}

const vaultSingleton: VaultPort = {
	init() {
		return send<{ schemaVersion: number; opfsBacked: boolean }>({ type: 'init' });
	},
	listDocuments(status?: DocumentIR['status']) {
		return send<LedgerRow[]>({ type: 'list-documents', status });
	},
	saveDocument(doc: DocumentIR, grandTotalMinor: number, taxTotalMinor: number) {
		return send<void>({ type: 'save-document', doc, grandTotalMinor, taxTotalMinor });
	},
	listParties() {
		return send<PartyRecord[]>({ type: 'list-parties' });
	},
	listCatalogItems() {
		return send<CatalogItemRecord[]>({ type: 'list-catalog-items' });
	},
	summarizeGstByMonth() {
		return send<GstPeriodSummary[]>({ type: 'gst-summary' });
	},
	async exportDatabaseBytes() {
		const buffer = await send<ArrayBuffer>({ type: 'export-db' });
		return new Uint8Array(buffer);
	},
};

export function getVault(): VaultPort {
	return vaultSingleton;
}

export function disposeVaultWorker() {
	worker?.terminate();
	worker = null;
	pending.clear();
}
