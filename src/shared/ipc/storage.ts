import { invoke, isTauri } from '@tauri-apps/api/core'
import type {
  AuditPage,
  BackupSummary,
  PageRequest,
  PreferenceKey,
  PreferencesSnapshot,
  RestoreBackupRequest,
  SetPreferenceRequest,
  StatusRequest,
  StorageStatus,
} from './bindings'

const PROTOCOL = 1
const base: StatusRequest = { protocol: PROTOCOL }

export function getStorageStatus() {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  return invoke<StorageStatus>('get_storage_status', { request: base })
}

export function getPreferences() {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  return invoke<PreferencesSnapshot>('get_preferences', { request: base })
}

export function setPreference(key: PreferenceKey, valueJson: string) {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  const request: SetPreferenceRequest = { protocol: PROTOCOL, key, valueJson }
  return invoke<PreferencesSnapshot>('set_preference', { request })
}

export function listAudit(limit = 50, offset = 0) {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  const request: PageRequest = { protocol: PROTOCOL, limit, offset }
  return invoke<AuditPage>('list_audit', { request })
}

export function createBackup() {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  return invoke<BackupSummary>('create_backup', { request: base })
}

export function restoreBackup(name: string) {
  if (!isTauri()) return Promise.reject(new Error('Desktop host unavailable'))
  const request: RestoreBackupRequest = { protocol: PROTOCOL, name }
  return invoke<StorageStatus>('restore_backup', { request })
}
