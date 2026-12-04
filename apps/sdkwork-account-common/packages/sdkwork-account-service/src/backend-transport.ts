import type { AuthTokenManager } from "@sdkwork/sdk-common";
import {
  createClient,
  type SdkworkAccountBackendClient as AccountBackendTransportClient,
  type SdkworkBackendConfig,
} from "@sdkwork/account-backend-sdk";
import type { AccountBackendSdkClient } from "@sdkwork/account-sdk-ports";

const BACKEND_API_SUFFIX = "/backend/v3/api";

export function resolveAccountBackendApiOrigin(baseUrl: string): string {
  const trimmed = baseUrl.trim().replace(/\/+$/u, "");
  if (trimmed.endsWith(BACKEND_API_SUFFIX)) {
    return trimmed.slice(0, -BACKEND_API_SUFFIX.length);
  }
  return trimmed;
}

export function createAccountBackendSdkClientFromTransport(
  transport: AccountBackendTransportClient,
): AccountBackendSdkClient {
  // The generated `WalletApi` type only carries the shapes the generator chose,
  // while the service template also addresses the wire-shaped aliases that
  // `withAccountReadAliases` adds at run time (`walletAccounts`,
  // `walletLedgerEntries`). The assertion is therefore widened deliberately: the
  // aliases are created from real generated methods, and a missing one stays a
  // "missing resource" error instead of a fabricated stub.
  return {
    commerce: {
      wallet: withAccountReadAliases(transport.wallet),
      tokenBank: transport.tokenBank,
    },
  } as unknown as AccountBackendSdkClient;
}

/**
 * Adds the flat read names the account admin panel calls beside the generated ones.
 *
 * The panel reads account rows through `wallet.walletAccounts.list` and ledger
 * rows through `wallet.walletLedgerEntries.list`, while the generated client
 * exposes the same wire resources as `wallet.accounts.list` and
 * `wallet.ledgerEntries.list`. Both names stay callable so the service template
 * and the panel agree, and neither side has to know how the client is shaped.
 *
 * Only real methods are aliased: a client without the generated read keeps the
 * existing "missing resource" failure for that name instead of a fake stub.
 */
function withAccountReadAliases<TWallet extends object>(wallet: TWallet): TWallet {
  const record = wallet as unknown as Record<string, unknown>;
  const accounts = record.accounts as { list?: unknown } | undefined;
  const ledgerEntries = record.ledgerEntries as { list?: unknown } | undefined;
  const aliased: Record<string, unknown> = { ...record };
  if (accounts && aliased.walletAccounts === undefined) {
    // Alias the generated API object, not an extracted `{ list: accounts.list }`.
    // The generated `list` reads `this.client`, so detaching the method runs it
    // with the wrong receiver and fails on `undefined.client` before any request
    // is dispatched — the same class of crash as a missing surface.
    aliased.walletAccounts = accounts;
  }
  if (ledgerEntries && aliased.walletLedgerEntries === undefined) {
    aliased.walletLedgerEntries = ledgerEntries;
  }
  return aliased as TWallet;
}

export interface BootstrapSdkworkAccountBackendServiceInput {
  baseUrl: string;
  authToken?: string;
  accessToken?: string;
  tenantId?: string;
  organizationId?: string;
  platform?: string;
  tokenManager?: AuthTokenManager;
}

export function createAccountBackendTransportClient(
  input: BootstrapSdkworkAccountBackendServiceInput,
): AccountBackendTransportClient {
  const config: SdkworkBackendConfig = {
    baseUrl: resolveAccountBackendApiOrigin(input.baseUrl),
    authToken: input.authToken,
    accessToken: input.accessToken,
    tenantId: input.tenantId,
    organizationId: input.organizationId,
    platform: input.platform,
    tokenManager: input.tokenManager,
  };
  return createClient(config);
}
