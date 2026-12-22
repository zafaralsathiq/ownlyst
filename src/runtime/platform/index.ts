import {
	consumeIncomingAndroidFile,
	copyTextToClipboard,
	hasAndroidBridge,
	isAndroidDevice,
	saveExportFile,
	setAndroidBackIntercept,
	shareExportFile,
} from '../../lib/android-bridge';

export type PlatformKind = 'web' | 'desktop' | 'android';

export interface PlatformFilePayload {
	name: string;
	mimeType: string;
	data: Uint8Array | string;
}

export interface SaveFileResult {
	location: string | null;
}

/**
 * Single platform boundary for UI and runtime code.
 * Callers never inspect `window.OwnlystAndroid` or `__TAURI_INTERNALS__`.
 */
export interface PlatformPort {
	readonly kind: PlatformKind;
	readonly isAndroid: boolean;
	readonly canShare: boolean;
	saveFile(file: PlatformFilePayload): SaveFileResult;
	shareFile(file: PlatformFilePayload): void;
	copyText(text: string): Promise<void>;
	subscribeIncomingFiles(
		onFile: (file: File) => void,
		onError?: (error: unknown) => void,
	): () => void;
	setBackIntercept(enabled: boolean): void;
	subscribeBack(onBack: () => void): () => void;
}

function isTauriRuntime(): boolean {
	return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

function detectPlatformKind(): PlatformKind {
	if (isAndroidDevice()) return 'android';
	if (isTauriRuntime()) return 'desktop';
	return 'web';
}

function createPlatformPort(): PlatformPort {
	const kind = detectPlatformKind();
	const androidBridgeAvailable = hasAndroidBridge();

	return {
		kind,
		isAndroid: kind === 'android',
		canShare: androidBridgeAvailable,

		saveFile(file: PlatformFilePayload): SaveFileResult {
			return saveExportFile(file.name, file.mimeType, file.data);
		},

		shareFile(file: PlatformFilePayload): void {
			shareExportFile(file.name, file.mimeType, file.data);
		},

		copyText(text: string): Promise<void> {
			return copyTextToClipboard(text);
		},

		subscribeIncomingFiles(
			onFile: (file: File) => void,
			onError?: (error: unknown) => void,
		): () => void {
			if (typeof window === 'undefined') return () => {};

			const handleIncoming = () => {
				try {
					const incoming = consumeIncomingAndroidFile();
					if (incoming) onFile(incoming);
				} catch (cause) {
					onError?.(cause);
				}
			};

			handleIncoming();
			window.addEventListener('ownlyst:open-file', handleIncoming);
			return () => {
				window.removeEventListener('ownlyst:open-file', handleIncoming);
			};
		},

		setBackIntercept(enabled: boolean): void {
			setAndroidBackIntercept(enabled);
		},

		subscribeBack(onBack: () => void): () => void {
			if (typeof window === 'undefined') return () => {};
			window.addEventListener('ownlyst:back', onBack);
			return () => {
				window.removeEventListener('ownlyst:back', onBack);
			};
		},
	};
}

let singleton: PlatformPort | null = null;

export function getPlatform(): PlatformPort {
	singleton ??= createPlatformPort();
	return singleton;
}
