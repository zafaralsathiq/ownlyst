import type { InvoiceData } from '../../lib/invoice';

export interface CompileInvoiceRequest {
	invoice: InvoiceData;
	qrSvg: string | null;
	includeSvgPages: boolean;
}

export interface CompiledInvoice {
	pdfBytes: Uint8Array;
	svgPages: string[];
	engine: 'wasm-typst' | 'tauri-typst';
}

/**
 * Single compilation boundary for UI code.
 * Backed by lazy-loaded Typst WASM in the browser (and as the primary path once
 * `public/wasm/invoice_pdf/` is built), with Tauri IPC fallback until the WASM
 * bundle is present on disk.
 */
export interface ArtifactCompiler {
	compileInvoice(request: CompileInvoiceRequest): Promise<CompiledInvoice>;
}

export type CompileWorkerRequest = {
	type: 'compile-invoice';
	id: number;
	invoiceJson: string;
	qrSvg: string | null;
	includeSvgPages: boolean;
};

export type CompileWorkerEvent =
	| {
			type: 'result';
			id: number;
			pdfBytes: ArrayBuffer;
			svgPages: string[];
	  }
	| {
			type: 'error';
			id: number;
			message: string;
			/** True when the WASM artifact has not been built/served yet. */
			unavailable?: boolean;
	  };
