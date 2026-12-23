import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'

export const desktopWindow = isTauri() ? getCurrentWindow() : null

// Read-only negative control. The desktop capability deliberately excludes title().
export async function checkBoundary(): Promise<boolean> {
  if (!desktopWindow) return false
  try {
    await desktopWindow.title()
    return false
  } catch (error) {
    return /not allowed|denied/i.test(String(error))
  }
}
