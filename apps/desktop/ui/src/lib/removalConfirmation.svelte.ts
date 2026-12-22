/**
 * `PendingTrackingMembershipRemoval` / `TrackingMembershipRemovalConfirmationHost`
 * (`TrackingMembershipRemovalConfirmation.kt`). A library change whose removal would also clear a
 * provider's watched history or rating fails with `removal-confirmation-required:<provider>`;
 * the host asks, and "Remove anyway" retries with that provider confirmed.
 */

import { t } from "./i18n.svelte";

const PREFIX = "removal-confirmation-required:";

/** `TrackingProviderDescriptor.displayName`. */
const PROVIDER_NAMES: Record<string, () => string> = {
  simkl: () => t("tracking_source_simkl"),
  trakt: () => t("source_trakt"),
  mdblist: () => t("tracking_source_mdblist"),
};

export interface PendingRemoval {
  itemTitle: string;
  providers: string[];
  retry: (confirmed: string[]) => Promise<void>;
  resolve: () => void;
  reject: (error: unknown) => void;
}

export const removalConfirmation = $state<{ pending: PendingRemoval | null }>({ pending: null });

/** The provider that asked for confirmation, or `null` for any other failure. */
function requiredProvider(error: unknown): string | null {
  const text = String(error);
  const index = text.indexOf(PREFIX);
  return index < 0 ? null : text.slice(index + PREFIX.length).trim();
}

export function providerDisplayName(provider: string): string {
  const localized = PROVIDER_NAMES[provider];
  return localized
    ? localized()
    : provider.charAt(0).toUpperCase() + provider.slice(1);
}

/** Thrown when the user cancels the confirmation, so callers keep their state unchanged. */
export class RemovalCancelled extends Error {
  constructor() {
    super("removal cancelled");
  }
}

/**
 * Runs a library change; when a provider requires confirmation, shows the dialog and resolves after
 * "Remove anyway" succeeds, or rejects with [`RemovalCancelled`] on Cancel.
 */
export async function withRemovalConfirmation(
  itemTitle: string,
  operation: (confirmed: string[]) => Promise<void>,
): Promise<void> {
  try {
    await operation([]);
    return;
  } catch (error) {
    const provider = requiredProvider(error);
    if (!provider) throw error;
    return new Promise<void>((resolve, reject) => {
      removalConfirmation.pending = {
        itemTitle,
        providers: [provider],
        retry: operation,
        resolve,
        reject,
      };
    });
  }
}

/** "Remove anyway": retries with the listed providers confirmed; a further provider asks again. */
export async function confirmPendingRemoval(): Promise<void> {
  const request = removalConfirmation.pending;
  if (!request) return;
  try {
    await request.retry(request.providers);
    removalConfirmation.pending = null;
    request.resolve();
  } catch (error) {
    const provider = requiredProvider(error);
    if (provider && !request.providers.includes(provider)) {
      removalConfirmation.pending = { ...request, providers: [...request.providers, provider] };
      return;
    }
    removalConfirmation.pending = null;
    request.reject(error);
  }
}

export function dismissPendingRemoval() {
  const request = removalConfirmation.pending;
  removalConfirmation.pending = null;
  request?.reject(new RemovalCancelled());
}
