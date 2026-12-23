import {
  Activity,
  ChartNoAxesCombined,
  Keyboard,
  Orbit,
  PanelLeft,
  PanelRight,
  RefreshCw,
  Settings2,
  Sparkles,
  type LucideIcon,
} from 'lucide-react'
import type { PaletteAction } from '../../shared/ipc/bindings'

type Command = {
  title: string
  category: 'Workspace' | 'System' | 'Preferences' | 'Assistant'
  icon: LucideIcon
  keywords: string[]
} & (
  | { available: true; id: Exclude<PaletteAction, 'dismiss'> }
  | { available: false; id: `future-${string}` }
)

export const registry: readonly Command[] = [
  {
    id: 'assistant',
    title: 'Open assistant',
    icon: Orbit,
    category: 'Workspace',
    keywords: ['draft', 'prompt', 'write', 'compose'],
    available: true,
  },
  {
    id: 'activity',
    title: 'View session activity',
    icon: Activity,
    category: 'Workspace',
    keywords: ['history', 'log', 'checks'],
    available: true,
  },
  {
    id: 'inspector',
    title: 'Show system inspector',
    icon: PanelRight,
    category: 'System',
    keywords: ['host', 'runtime', 'details'],
    available: true,
  },
  {
    id: 'refresh',
    title: 'Refresh host status',
    icon: RefreshCw,
    category: 'System',
    keywords: ['reload', 'update', 'runtime'],
    available: true,
  },
  {
    id: 'navigation',
    title: 'Toggle navigation',
    icon: PanelLeft,
    category: 'Workspace',
    keywords: ['sidebar', 'collapse', 'expand'],
    available: true,
  },
  {
    id: 'settings',
    title: 'Open settings',
    icon: Settings2,
    category: 'Preferences',
    keywords: ['options', 'appearance', 'permissions'],
    available: true,
  },
  {
    id: 'shortcut',
    title: 'Change keyboard shortcut',
    icon: Keyboard,
    category: 'Preferences',
    keywords: ['hotkey', 'binding', 'keys'],
    available: true,
  },
  {
    id: 'future-monitor',
    title: 'Live resource monitor',
    icon: ChartNoAxesCombined,
    category: 'System',
    keywords: ['cpu', 'ram', 'gpu'],
    available: false,
  },
  {
    id: 'future-chat',
    title: 'Ask local AI',
    icon: Sparkles,
    category: 'Assistant',
    keywords: ['ollama', 'chat', 'model'],
    available: false,
  },
]
export type Match = { command: Command; indices: number[]; score: number }

function match(command: Command, q: string): Match | null {
  const label = command.title.toLowerCase()
  if (!q) return { command, indices: [], score: 0 }
  const start = label.indexOf(q)
  if (start !== -1) {
    const score = label === q ? 0 : start === 0 ? 100 : 200 + start
    return { command, indices: Array.from(q, (_, i) => i + start), score }
  }
  const indices: number[] = []
  let cursor = 0
  for (const char of q.replaceAll(' ', '')) {
    const i = label.indexOf(char, cursor)
    if (i < 0) break
    indices.push(i)
    cursor = i + 1
  }
  const alias = [...command.keywords, command.category.toLowerCase()].some((word) =>
    word.includes(q),
  )
  if (indices.length !== q.replaceAll(' ', '').length)
    return alias ? { command, indices: [], score: 300 } : null
  const gaps = cursor - (indices[0] ?? 0) - indices.length
  return { command, indices, score: alias ? 300 : 400 + gaps * 2 + (indices[0] ?? 0) }
}

export function search(input: string, commands = registry): Match[] {
  const query = input.trim().replace(/\s+/g, ' ').toLowerCase()
  // Stable sort keeps registry order for ties. Planned commands always follow active ones.
  return commands
    .map((command) => match(command, query))
    .filter((item): item is Match => !!item)
    .sort((a, b) => Number(b.command.available) - Number(a.command.available) || a.score - b.score)
}
