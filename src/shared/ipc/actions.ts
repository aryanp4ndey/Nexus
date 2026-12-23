import { invoke, isTauri } from '@tauri-apps/api/core'
import type {
  ActionExecutionResult,
  AppEntry,
  AppPolicyValue,
  CatalogId,
  ProposalIdRequest,
  SetAppPolicyRequest,
  StatusRequest,
} from './bindings'

const PROTOCOL = 1
const base: StatusRequest = { protocol: PROTOCOL }

export function listApps() {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  return invoke<AppEntry[]>('list_apps', { request: base })
}

export function setAppPolicy(catalogId: CatalogId, policy: AppPolicyValue) {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  const request: SetAppPolicyRequest = { protocol: PROTOCOL, catalogId, policy }
  return invoke<AppEntry[]>('set_app_policy', { request })
}

export function requestLaunch(proposalId: string) {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  const request: ProposalIdRequest = { protocol: PROTOCOL, proposalId }
  return invoke<ActionExecutionResult>('request_launch', { request })
}

export function denyProposal(proposalId: string) {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  const request: ProposalIdRequest = { protocol: PROTOCOL, proposalId }
  return invoke<ActionExecutionResult>('deny_proposal', { request })
}
