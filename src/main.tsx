import { createRoot } from 'react-dom/client'
import { App } from './app/App'
import { desktopWindow } from './shared/ipc/window'
import { Palette } from './features/palette/Palette'
import './style.css'

createRoot(document.getElementById('root')!).render(
  desktopWindow?.label === 'palette' ? <Palette /> : <App />,
)
