/// <reference lib="webworker" />

import type { CompileWorkerEvent, CompileWorkerRequest } from '../runtime/compiler/types';

interface InvoicePdfWasmModule {
	default: (moduleOrPath?: string | URL) => Promise<unknown>;
	build_invoice_pdf_json: (invoiceJson: string, qrSvg?: string) => Uint8Array;
	build_invoice_svg_pages_json: (invoiceJson: string, qrSvg?: string) => string[];
}

const ctx = self as unknown as DedicatedWorkerGlobalScope;
const WASM_MODULE_URL = '/wasm/invoice_pdf/invoice_pdf.js';

let loadedModule: Promise<InvoicePdfWasmModule> | null = null;

class WasmUnavailableError extends Error {
	constructor(message: string) {
		super(message);
		this.name = 'WasmUnavailableError';
	}
}

async function loadTypstWasm(): Promise<InvoicePdfWasmModule> {
	try {
		const url = new URL(WASM_MODULE_URL, self.location.origin).href;
		const mod = (await import(/* @vite-ignore */ url)) as InvoicePdfWasmModule;
		await mod.default();
		return mod;
	} catch (cause) {
		const detail = cause instanceof Error ? cause.message : String(cause);
		throw new WasmUnavailableError(
			`Typst WASM bundle not found at ${WASM_MODULE_URL}. Build it with \`wasm-pack build crates/invoice_pdf --target web --out-dir ../../public/wasm/invoice_pdf --features wasm\`. (${detail})`,
		);
	}
}

function getTypstWasm(): Promise<InvoicePdfWasmModule> {
	loadedModule ??= loadTypstWasm().catch((error) => {
		// Allow retry if the bundle becomes available later.
		loadedModule = null;
		throw error;
	});
	return loadedModule;
}

function post(event: CompileWorkerEvent, transfer?: Transferable[]) {
	if (transfer?.length) {
		ctx.postMessage(event, transfer);
	} else {
		ctx.postMessage(event);
	}
}

async function handleCompile(request: CompileWorkerRequest) {
	try {
		const wasm = await getTypstWasm();
		const qr = request.qrSvg ?? undefined;
		const rawPdf = wasm.build_invoice_pdf_json(request.invoiceJson, qr);
		const pdfBuffer = rawPdf.buffer.slice(
			rawPdf.byteOffset,
			rawPdf.byteOffset + rawPdf.byteLength,
		) as ArrayBuffer;
		const svgPages = request.includeSvgPages
			? wasm.build_invoice_svg_pages_json(request.invoiceJson, qr)
			: [];
		post({ type: 'result', id: request.id, pdfBytes: pdfBuffer, svgPages }, [pdfBuffer]);
	} catch (cause) {
		post({
			type: 'error',
			id: request.id,
			message: cause instanceof Error ? cause.message : String(cause),
			unavailable: cause instanceof WasmUnavailableError,
		});
	}
}

ctx.addEventListener('message', (event: MessageEvent<CompileWorkerRequest>) => {
	if (event.data.type === 'compile-invoice') {
		void handleCompile(event.data);
	}
});
