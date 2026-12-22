import type {
	ArtifactCompiler,
	CompiledInvoice,
	CompileInvoiceRequest,
	CompileWorkerEvent,
	CompileWorkerRequest,
} from './types';

export class WasmUnavailableError extends Error {
	constructor(message: string) {
		super(message);
		this.name = 'WasmUnavailableError';
	}
}

interface PendingCompile {
	resolve: (result: CompiledInvoice) => void;
	reject: (error: Error) => void;
}

let worker: Worker | null = null;
let nextId = 1;
const pending = new Map<number, PendingCompile>();

function getWorker(): Worker {
	if (!worker) {
		worker = new Worker(new URL('../../workers/compile.worker.ts', import.meta.url), {
			type: 'module',
			name: 'typst-compile',
		});
		worker.addEventListener('message', (event: MessageEvent<CompileWorkerEvent>) => {
			const message = event.data;
			const call = pending.get(message.id);
			if (!call) return;
			pending.delete(message.id);

			if (message.type === 'result') {
				call.resolve({
					pdfBytes: new Uint8Array(message.pdfBytes),
					svgPages: message.svgPages,
					engine: 'wasm-typst',
				});
				return;
			}

			call.reject(
				message.unavailable
					? new WasmUnavailableError(message.message)
					: new Error(message.message),
			);
		});
		worker.addEventListener('error', (event) => {
			const error = new Error(event.message || 'The Typst compiler worker crashed.');
			for (const call of pending.values()) call.reject(error);
			pending.clear();
			worker?.terminate();
			worker = null;
		});
	}
	return worker;
}

export const wasmCompiler: ArtifactCompiler = {
	compileInvoice(request: CompileInvoiceRequest): Promise<CompiledInvoice> {
		const id = nextId++;
		const target = getWorker();
		const message: CompileWorkerRequest = {
			type: 'compile-invoice',
			id,
			invoiceJson: JSON.stringify(request.invoice),
			qrSvg: request.qrSvg,
			includeSvgPages: request.includeSvgPages,
		};
		return new Promise<CompiledInvoice>((resolve, reject) => {
			pending.set(id, { resolve, reject });
			target.postMessage(message);
		});
	},
};

export function disposeCompileWorker() {
	worker?.terminate();
	worker = null;
	pending.clear();
}
