import type { ArtifactCompiler, CompiledInvoice, CompileInvoiceRequest } from './types';

function toUint8Array(value: ArrayBuffer | Uint8Array | number[]): Uint8Array {
	if (value instanceof ArrayBuffer) return new Uint8Array(value);
	if (ArrayBuffer.isView(value)) {
		return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
	}
	return new Uint8Array(value);
}

export const tauriCompiler: ArtifactCompiler = {
	async compileInvoice(request: CompileInvoiceRequest): Promise<CompiledInvoice> {
		const { invoke } = await import('@tauri-apps/api/core');
		const [result, svgPages] = await Promise.all([
			invoke<ArrayBuffer | Uint8Array | number[]>('generate_invoice', {
				invoice: request.invoice,
				qrSvg: request.qrSvg,
			}),
			request.includeSvgPages
				? invoke<string[]>('generate_invoice_preview', {
						invoice: request.invoice,
						qrSvg: request.qrSvg,
					})
				: Promise.resolve<string[]>([]),
		]);

		return {
			pdfBytes: toUint8Array(result),
			svgPages,
			engine: 'tauri-typst',
		};
	},
};
