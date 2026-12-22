/** Messages exchanged between the app and the parsing Web Worker. */

export interface ParseOptions {
	/** Fetch only the Latin recognizer and skip LayoutNet (~7 MB instead of ~55 MB). */
	latinOnly: boolean;
	/** Download and run LayoutNet for learned table / layout reconstruction. */
	layout: boolean;
	/** Render DPI for OCR rasters. */
	dpi: number;
	/** Concurrent OCR raster workers (keep 1 on memory-constrained mobile WebViews). */
	numWorkers?: number;
	/** Page batch size when parsing multi-page PDFs with bounded memory. */
	batchSize?: number;
}

export interface ParseRequest {
	type: 'parse';
	id: number;
	name: string;
	bytes: ArrayBuffer;
	options: ParseOptions;
}

export type WorkerRequest = ParseRequest;

/** Normalized bounding box [x0, y0, x1, y1] in [0, 1] top-left page coordinates. */
export type NormalizedBBox = [number, number, number, number];

export interface PageGraphSpan {
	index: number;
	text: string;
	bbox: NormalizedBBox;
	confidence?: number;
	fontSize?: number;
	fontWeight?: number;
}

export interface PageGraphCell {
	text: string;
	bbox?: NormalizedBBox;
	colspan?: number;
	rowspan?: number;
	spanIndices: number[];
}

export interface PageGraphBlock {
	kind: string;
	text?: string;
	level?: number;
	bold: boolean;
	italic: boolean;
	lines?: string[];
	header?: PageGraphCell[];
	rows?: PageGraphCell[][];
	headerRows?: number;
	bbox?: NormalizedBBox;
	spanIndices: number[];
}

export interface PageGraphPage {
	page: number;
	label?: string;
	width: number;
	height: number;
	spans: PageGraphSpan[];
	blocks: PageGraphBlock[];
}

export interface PageSummary {
	page: number;
	label?: string;
	width: number;
	height: number;
	items: number;
	blocks: number;
	chars: number;
}

export interface ParseSummary {
	name: string;
	/** Pages reported by the document. */
	pages: number;
	chars: number;
	ms: number;
	/** OCR pages that returned a result (scanned pages only). */
	ocrPages: number;
	markdown: string;
	text: string;
	/** Sanitized, JSON-safe view of the parse result (no raster/binary payloads). */
	json: string;
	pagesDetail: PageSummary[];
	/** Geometry-preserving reading-order graph for downstream extraction and verification. */
	pageGraph: PageGraphPage[];
}

export type WorkerEvent =
	| { type: 'status'; message: string }
	| { type: 'progress'; done: number; total: number | null }
	| { type: 'result'; id: number; summary: ParseSummary }
	| { type: 'error'; id: number | null; message: string };
