import type { Account, DeviceState } from './agent.svelte';
import { isKey, type Key } from './i18n';

const accountStates = ['checking', 'signed_out', 'signing_in', 'inactive', 'suspended', 'offline'] as const;
export type AccountView = (typeof accountStates)[number];

export const phases = ['settings', 'rebooting', 'locked', 'confirm'] as const;

export type Status = {
  kind: 'status';
  title: Key;
  detail?: Key;
  /** Text from the agent: only for the collapsed technical details. */
  raw?: string;
  spinner?: boolean;
  action?: 'activate' | 'restart';
  steps?: boolean;
};

export type View = Status | { kind: 'key' } | { kind: 'account'; state: AccountView } | { kind: 'stream' };

export type ViewInput = {
  online: boolean;
  authRequired: boolean;
  streamReady: boolean;
  /** The top stage: it says when the account is closed, and stands in until an iPhone arrives. */
  stage: string;
  account?: Pick<Account, 'state'>;
  device?: Pick<DeviceState, 'stage' | 'state' | 'phase' | 'detail'>;
};

type Extra = Omit<Status, 'kind' | 'title'>;
const status = (title: Key, extra: Extra = {}): Status => ({ kind: 'status', title, ...extra });

/** The agent sends either a text key or its own error message. */
function explain(title: Key, fallback: Key | undefined, raw: string | undefined, extra: Extra = {}): Status {
  if (raw && isKey(raw)) return status(title, { ...extra, detail: raw });
  return status(title, { ...extra, ...(fallback && { detail: fallback }), ...(raw && { raw }) });
}

function devmode({ state, phase, detail }: NonNullable<ViewInput['device']>): Status {
  switch (state) {
    case 'no_usbmuxd':
      return status('no_usbmuxd_t', { detail: 'no_usbmuxd_d' });
    case 'no_device':
      return status('no_device_t', { detail: 'no_device_d', spinner: true });
    case 'not_trusted':
      return status('not_trusted_t', { detail: 'not_trusted_d', spinner: true });
    case 'ready':
      return status('ready_t', { detail: 'ready_d', action: 'activate' });
    case 'waiting': {
      const known = phases.find((p) => p === phase);
      return known ? status(`${known}_t`, { detail: `${known}_d`, spinner: true, steps: true }) : status('working_t', { spinner: true });
    }
    case 'error':
      return explain('error_t', 'devmode_error_d', detail, { action: 'activate' });
    default:
      return status('working_t', { spinner: true });
  }
}

const LINK_CUT = /device socket io failed|adapter closed/;

export function toView({ online, authRequired, streamReady, stage: top, account, device }: ViewInput): View {
  if (authRequired) return { kind: 'key' };
  if (!online) return status('agent_down', { spinner: true });
  if (top === 'account') return { kind: 'account', state: accountStates.find((s) => s === account?.state) ?? 'checking' };
  const { stage, detail } = device ?? { stage: top };
  switch (stage) {
    case 'streaming':
      return streamReady ? { kind: 'stream' } : status('viewer_t', { spinner: true });
    case 'devmode':
      return devmode(device ?? { stage });
    case 'mounting':
      return status('mounting_t', { detail: 'mounting_d', spinner: true });
    case 'starting_viewer':
      return status('viewer_t', { spinner: true });
    case 'connecting':
      return explain('connecting_t', undefined, detail, { spinner: true });
    case 'unreachable':
      return explain('unreachable_t', 'unreachable_d', detail, { spinner: true });
    case 'reconnecting':
      return status('reconnecting_t', { spinner: true });
    case 'unsupported':
      return explain('unsupported_t', 'unsupported_d', detail);
    case 'error':
      // The raw text of a cut link says nothing to a person.
      return LINK_CUT.test(detail ?? '')
        ? explain('link_cut_t', 'link_cut_d', undefined, { action: 'restart' })
        : explain('error_t', 'error_d', detail, { action: 'restart' });
    default:
      return status('starting', { spinner: true });
  }
}
