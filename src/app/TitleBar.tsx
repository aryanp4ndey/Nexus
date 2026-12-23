import { useEffect, useState } from 'react'
import { Minus, Square, Copy, X, Ellipsis } from 'lucide-react'
import { openMenu } from '../shared/ipc/desktop'
import { desktopWindow } from '../shared/ipc/window'

export function TitleBar({ onError, tray }: { onError: () => void; tray: boolean }) {
  const [maximized, setMaximized] = useState(false)
  useEffect(() => {
    const update = () => {
      void desktopWindow?.isMaximized().then(setMaximized).catch(onError)
    }
    update()
    window.addEventListener('resize', update)
    return () => window.removeEventListener('resize', update)
  }, [onError])
  return (
    <header className="titlebar flex items-center">
      <div
        className="drag-zone flex items-center gap-2"
        onMouseDown={(e) => {
          if (e.button !== 0 || !desktopWindow) return
          const operation =
            e.detail === 2 ? desktopWindow.toggleMaximize() : desktopWindow.startDragging()
          void operation.catch(onError)
        }}
      >
        <img src="/nexus.svg" alt="" width="25" draggable={false} />
        <span className="brand">NEXUS</span>
        <span className="preview">Preview</span>
      </div>
      {tray && (
        <button
          aria-label="NEXUS menu"
          title="NEXUS menu"
          onClick={() => void openMenu().catch(onError)}
        >
          <Ellipsis size={17} />
        </button>
      )}
      <button
        disabled={!desktopWindow}
        aria-label="Minimize"
        onClick={() => void desktopWindow?.minimize().catch(onError)}
      >
        <Minus size={15} />
      </button>
      <button
        disabled={!desktopWindow}
        aria-label={maximized ? 'Restore' : 'Maximize'}
        onClick={() => void desktopWindow?.toggleMaximize().catch(onError)}
      >
        {maximized ? <Copy size={13} /> : <Square size={12} />}
      </button>
      <button
        className="close"
        disabled={!desktopWindow}
        aria-label="Close"
        title={tray ? 'Hide to system tray' : 'Quit NEXUS'}
        onClick={() => void desktopWindow?.close().catch(onError)}
      >
        <X size={16} />
      </button>
    </header>
  )
}
