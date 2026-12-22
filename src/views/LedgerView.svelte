<script lang="ts">
	import {
		Badge,
		Banner,
		Button,
		Card,
		Divider,
		EmptyState,
		Grid,
		HStack,
		Heading,
		StatusDot,
		Text,
		VStack,
	} from '@astryx-svelte/core';
	import type { GstPeriodSummary, LedgerRow, PartyRecord } from '../runtime/storage';

	interface Props {
		documents: LedgerRow[];
		gstPeriods: GstPeriodSummary[];
		parties: PartyRecord[];
		opfsBacked?: boolean;
		error?: string | null;
		onOpenDocument?: (id: string) => void;
		onExportVault?: () => void;
	}

	let {
		documents,
		gstPeriods,
		parties,
		opfsBacked = false,
		error = null,
		onOpenDocument,
		onExportVault,
	}: Props = $props();

	function formatPaise(amountMinor: number, currency = 'INR'): string {
		const amount = (amountMinor / 100).toLocaleString(currency === 'INR' ? 'en-IN' : undefined, {
			minimumFractionDigits: 2,
			maximumFractionDigits: 2,
		});
		return currency === 'INR' ? `₹${amount}` : `${currency} ${amount}`;
	}

	function statusVariant(status: LedgerRow['status']): 'success' | 'warning' | 'neutral' {
		if (status === 'paid' || status === 'issued') return 'success';
		if (status === 'draft' || status === 'inbox') return 'warning';
		return 'neutral';
	}
</script>

<VStack gap={4}>
	<HStack justify="between" align="center" wrap="wrap" gap={3}>
		<VStack gap={1}>
			<HStack gap={2} align="center">
				<Heading level={2}>Ledger &amp; GST Vault</Heading>
				<StatusDot
					variant={opfsBacked ? 'success' : 'warning'}
					label={opfsBacked ? 'OPFS SQLite active' : 'In-memory fallback'}
				/>
			</HStack>
			<Text color="secondary">
				Single WASM SQLite database shared across Web, Desktop, and Android.
			</Text>
		</VStack>
		{#if onExportVault}
			<Button variant="secondary" label="Export .sqlite" onclick={onExportVault} />
		{/if}
	</HStack>

	{#if error}
		<Banner status="error" title="Vault unavailable" description={error} />
	{/if}

	<Grid columns={{ minWidth: 320, max: 2 }} gap={4} align="start">
		<Card padding={4} elevation="low">
			<VStack gap={3}>
				<HStack justify="between" align="center">
					<Heading level={3}>GSTR-1 monthly summary</Heading>
					<Badge label={String(gstPeriods.length)} />
				</HStack>
				<Divider isFullBleed />

				{#if gstPeriods.length === 0}
					<Text color="secondary">No issued or paid GST invoices recorded yet.</Text>
				{:else}
					{#each gstPeriods as period (period.period)}
						<HStack justify="between" align="center" gap={3}>
							<VStack gap={1}>
								<Text weight="semibold">{period.period}</Text>
								<Text color="secondary">{period.document_count} invoices</Text>
							</VStack>
							<VStack gap={1} align="end">
								<Text weight="semibold">{formatPaise(period.gross_minor)}</Text>
								<Text color="secondary">Tax {formatPaise(period.tax_minor)}</Text>
							</VStack>
						</HStack>
						<Divider />
					{/each}
				{/if}
			</VStack>
		</Card>

		<Card padding={4} elevation="low">
			<VStack gap={3}>
				<HStack justify="between" align="center">
					<Heading level={3}>Saved GSTIN parties</Heading>
					<Badge label={String(parties.length)} />
				</HStack>
				<Divider isFullBleed />

				{#if parties.length === 0}
					<Text color="secondary">Parties are indexed automatically as you save documents.</Text>
				{:else}
					{#each parties as party (party.id)}
						<HStack justify="between" align="center" gap={3}>
							<VStack gap={1}>
								<Text weight="semibold">{party.name}</Text>
								<Text color="secondary">{party.address}</Text>
							</VStack>
							{#if party.gstin}
								<Badge label={party.gstin} />
							{/if}
						</HStack>
						<Divider />
					{/each}
				{/if}
			</VStack>
		</Card>
	</Grid>

	<Card padding={4} elevation="low">
		<VStack gap={3}>
			<HStack justify="between" align="center">
				<Heading level={3}>Document history</Heading>
				<Badge label={String(documents.length)} />
			</HStack>
			<Divider isFullBleed />

			{#if documents.length === 0}
				<EmptyState
					title="No documents saved yet"
					description="Verified drafts and compiled invoices will appear here once saved to the Vault."
				/>
			{:else}
				{#each documents as row (row.id)}
					<HStack justify="between" align="center" gap={3} wrap="wrap">
						<HStack gap={2} align="center">
							<StatusDot variant={statusVariant(row.status)} label={`Status ${row.status}`} />
							<VStack gap={1}>
								<Text weight="semibold">{row.doc_number || row.id}</Text>
								<Text color="secondary">
									{row.buyer_name} · {row.issue_date}
								</Text>
							</VStack>
						</HStack>
						<HStack gap={2} align="center">
							<Badge label={row.status} />
							<Text weight="semibold">{formatPaise(row.grand_total_minor, row.currency)}</Text>
							{#if onOpenDocument}
								<Button
									variant="ghost"
									size="sm"
									label="Open"
									onclick={() => onOpenDocument?.(row.id)}
								/>
							{/if}
						</HStack>
					</HStack>
					<Divider />
				{/each}
			{/if}
		</VStack>
	</Card>
</VStack>
