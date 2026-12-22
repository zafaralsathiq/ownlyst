import { getPlatform } from '../platform';
import { tauriCompiler } from './tauri-compiler';
import type { ArtifactCompiler, CompiledInvoice, CompileInvoiceRequest } from './types';
import { wasmCompiler, WasmUnavailableError } from './wasm-compiler';

export type { ArtifactCompiler, CompiledInvoice, CompileInvoiceRequest } from './types';

let wasmMissing = false;

/**
 * Unified compiler: prefers lazy-loaded Typst WASM on all platforms so Web,
 * Desktop, and Android share one output path. If the WASM artifact has not been
 * built yet and we are inside Tauri, transparently falls back to native IPC.
 */
const unifiedCompiler: ArtifactCompiler = {
	async compileInvoice(request: CompileInvoiceRequest): Promise<CompiledInvoice> {
		const platform = getPlatform();
		const canFallbackToTauri = platform.kind === 'desktop' || platform.kind === 'android';

		if (wasmMissing && canFallbackToTauri) {
			return tauriCompiler.compileInvoice(request);
		}

		try {
			return await wasmCompiler.compileInvoice(request);
		} catch (cause) {
			if (cause instanceof WasmUnavailableError) {
				wasmMissing = true;
				if (canFallbackToTauri) {
					return tauriCompiler.compileInvoice(request);
				}
			}
			throw cause;
		}
	},
};

export function getArtifactCompiler(): ArtifactCompiler {
	return unifiedCompiler;
}
