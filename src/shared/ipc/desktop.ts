import { Channel, invoke } from '@tauri-apps/api/core'
import type {
  ActionRequest,
  DesktopStatus,
  PaletteAction,
  ShortcutRequest,
  ShortcutStatus,
  StatusRequest,
} from './bindings'

const request: StatusRequest = { protocol: 1 }
export function connectWorkspace(receive: (action: PaletteAction) => void) {
  const commands = new Channel<PaletteAction>(receive)
  return invoke<DesktopStatus>('connect_workspace', { request, commands })
}
export function openPalette() {
  return invoke<void>('open_palette', { request })
}
export function openMenu() {
  return invoke<void>('open_menu', { request })
}
export function setShortcut(chord: string) {
  const payload: ShortcutRequest = { ...request, chord }
  return invoke<ShortcutStatus>('set_shortcut', { request: payload })
}
export function sendAction(action: PaletteAction) {
  const payload: ActionRequest = { ...request, action }
  return invoke<void>('palette_action', { request: payload })
}
