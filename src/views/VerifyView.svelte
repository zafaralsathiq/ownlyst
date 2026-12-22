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
	import type { ExtractionResult, FieldProvenance } from '../runtime/core';

	interface Props {
		extraction: ExtractionResult | null;
		onAcceptDraft?: (extraction: ExtractionResult) => void;
	}

	let { extraction, onAcceptDraft }: Props = $props();
	let selectedProv = $state<FieldProvenance | null>(null);

	function confidenceStatus(prov?: FieldProvenance): 'success' | 'warning' | 'neutral' {
		if (!prov) return 'neutral';
		return prov.confidence >= 0.9 ? 'success' : 'warning';
	}

	function formatBBox(prov: FieldProvenance): string {
		const [x0, y0, x1, y1] = prov.bbox.map((v) => Math.round(v * 100));
		return `p${prov.page} · ${x0},${y0}→${x1},${y1}%`;
	}

	function formatPaise(amountMinor: number, currency: string): string {
		const amount = (amountMinor / 100).toLocaleString(currency === 'INR' ? 'en-IN' : undefined, {
			minimumFractionDigits: 2,
			maximumFractionDigits: 2,
		});
		return currency === 'INR' ? `₹${amount}` : `${currency} ${amount}`;
	}
</script>

{#if !extraction}
	<EmptyState
		title="No draft extracted yet"
		description="Parse an invoice or receipt first to inspect extracted fields and bounding-box provenance."
	/>
{:else}
	<VStack gap={4}>
		<HStack justify="between" align="center" wrap="wrap" gap={3}>
			<VStack gap={1}>
				<Heading level={2}>Verify extracted draft</Heading>
				<Text color="secondary">
					{extraction.extracted_fields} fields mapped from PageGraph with source coordinates.
				</Text>
			</VStack>
			{#if onAcceptDraft}
				<Button variant="primary" label="Open in builder" onclick={() => onAcceptDraft?.(extraction)} />
			{/if}
		</HStack>

		{#if extraction.warnings.length > 0}
			<Banner
				status="warning"
				title="Review recommended"
				description={extraction.warnings.join(' ')}
			/>
		{/if}

		<Grid columns={{ minWidth: 320, max: 2 }} gap={4} align="start">
			<Card padding={4} elevation="low">
				<VStack gap={3}>
					<Heading level={3}>Document &amp; GST fields</Heading>
					<Divider isFullBleed />

					{#each [
						{ label: 'Invoice number', field: extraction.draft.number },
						{ label: 'Issue date', field: extraction.draft.issue_date },
						{ label: 'Seller GSTIN', field: extraction.draft.seller.gstin },
						{ label: 'Buyer GSTIN', field: extraction.draft.buyer.gstin },
					] as row (row.label)}
						<HStack justify="between" align="center" gap={3}>
							<HStack gap={2} align="center">
								<StatusDot
									variant={confidenceStatus(row.field?.provenance)}
									label={`${row.label} confidence`}
								/>
								<Text color="secondary">{row.label}</Text>
							</HStack>
							<HStack gap={2} align="center">
								<Text weight="semibold">{row.field?.value || '—'}</Text>
								{#if row.field?.provenance}
									<Button
										variant="ghost"
										size="sm"
										label={formatBBox(row.field.provenance)}
										onclick={() => (selectedProv = row.field?.provenance ?? null)}
									/>
								{/if}
							</HStack>
						</HStack>
					{/each}

					{#if selectedProv}
						<Divider isFullBleed />
						<HStack gap={2} align="center" wrap="wrap">
							<Badge label={selectedProv.method} />
							<Badge label={`${Math.round(selectedProv.confidence * 100)}% conf`} />
							<Text color="secondary">Source: {formatBBox(selectedProv)}</Text>
						</HStack>
					{/if}
				</VStack>
			</Card>

			<Card padding={4} elevation="low">
				<VStack gap={3}>
					<HStack justify="between" align="center">
						<Heading level={3}>Extracted line items</Heading>
						<Badge label={String(extraction.draft.items.length)} />
					</HStack>
					<Divider isFullBleed />

					{#if extraction.draft.items.length === 0}
						<Text color="secondary">No structured line-item table was detected.</Text>
					{:else}
						{#each extraction.draft.items as item (item.id)}
							<HStack justify="between" align="start" gap={3}>
								<VStack gap={1}>
									<Text weight="semibold">{item.description.value}</Text>
									<Text color="secondary">
										Qty {item.quantity_milli / 1000}
										{#if item.tax.kind === 'gst_india' && item.tax.hsn_sac}
											· HSN/SAC {item.tax.hsn_sac}
										{/if}
									</Text>
								</VStack>
								<VStack gap={1} align="end">
									<Text weight="semibold">
										{formatPaise(item.unit_price.value.amount_minor, item.unit_price.value.currency)}
									</Text>
									{#if item.tax.kind === 'gst_india'}
										<Badge label={`GST ${item.tax.slab_bps / 100}%`} />
									{/if}
								</VStack>
							</HStack>
							<Divider />
						{/each}
					{/if}
				</VStack>
			</Card>
		</Grid>
	</VStack>
{/if}
