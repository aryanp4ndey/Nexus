import { useEffect, useRef, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { Core } from '../assistant/Core'
import { ThreadList } from './ThreadList'
import { MessageList } from './MessageList'
import { Composer } from './Composer'
import type { ChatState } from './useChat'
import type { VoiceStatus } from '../../shared/ipc/bindings'
import {
  getVoiceStatus,
  startVoiceRecording,
  stopVoice,
  transcribeVoice,
} from '../../shared/ipc/voice'

export function ChatWorkspace({
  chat,
  storageHealthy,
}: {
  chat: ChatState
  storageHealthy: boolean
}) {
  const isCurrentGenerating =
    !!chat.activeGen &&
    (chat.activeThreadId === null
      ? chat.activeGen.threadId === '__new__' ||
        !chat.threads.some((t) => t.id === chat.activeGen?.threadId)
      : chat.activeGen.threadId === chat.activeThreadId)

  const showEmpty = chat.currentMessages.length === 0 && !isCurrentGenerating
  const [voice, setVoice] = useState<VoiceStatus | null>(null)
  const [postGenGrace, setPostGenGrace] = useState(false)
  const wasGeneratingRef = useRef(false)
  const prevThreadIdRef = useRef<string | null>(chat.activeThreadId)

  useEffect(() => {
    if (!isTauri() || !storageHealthy) return
    void getVoiceStatus()
      .then((st) => {
        if (st && typeof st.state === 'string') setVoice(st)
      })
      .catch(() => {})
  }, [storageHealthy])

  // Keep polling briefly after generation finishes so TTS synthesis latency
  // does not hide the "Speaking response / Stop speaking" banner.
  useEffect(() => {
    if (chat.activeGen) {
      wasGeneratingRef.current = true
      setPostGenGrace(false)
      return
    }
    if (wasGeneratingRef.current && voice?.ttsEnabled) {
      wasGeneratingRef.current = false
      setPostGenGrace(true)
      const t = window.setTimeout(() => setPostGenGrace(false), 5000)
      return () => window.clearTimeout(t)
    }
    wasGeneratingRef.current = false
  }, [chat.activeGen, voice?.ttsEnabled])

  useEffect(() => {
    if (
      voice?.state !== 'recording' &&
      voice?.state !== 'speaking' &&
      !chat.activeGen &&
      !postGenGrace
    ) {
      return
    }
    const id = window.setInterval(() => {
      void getVoiceStatus()
        .then((st) => {
          if (st && typeof st.state === 'string') setVoice(st)
        })
        .catch(() => {})
    }, 250)
    return () => window.clearInterval(id)
  }, [voice?.state, chat.activeGen, postGenGrace])

  useEffect(() => {
    if (prevThreadIdRef.current === chat.activeThreadId) return
    prevThreadIdRef.current = chat.activeThreadId
    if (!isTauri()) return
    setPostGenGrace(false)
    void stopVoice()
      ?.then((st) => {
        if (st && typeof st.state === 'string') setVoice(st)
      })
      ?.catch(() => {})
    // Cancel active recording or speech playback on thread switch so stale audio cannot cross threads.
  }, [chat.activeThreadId])

  async function toggleVoice() {
    if (!isTauri()) return
    const capturedThread = chat.activeThreadId
    try {
      if (voice?.state === 'recording') {
        const res = await transcribeVoice(capturedThread)
        setVoice(await getVoiceStatus().catch(() => null))
        if (res.threadId === chat.activeThreadId && res.text.trim()) {
          const prev = chat.currentDraft.trim()
          chat.editDraft(prev ? `${prev} ${res.text.trim()}` : res.text.trim())
        }
      } else {
        setVoice(await startVoiceRecording(capturedThread))
      }
    } catch {
      setVoice(await getVoiceStatus().catch(() => null))
    }
  }

  function handleStop() {
    if (voice?.state === 'recording' || voice?.state === 'speaking') {
      void stopVoice()
        .then(setVoice)
        .catch(() => {})
    }
    void chat.stop()
  }

  return (
    <div className="chat-workspace">
      <ThreadList
        threads={chat.threads}
        activeThreadId={chat.activeThreadId}
        generatingThreadId={chat.activeGen?.threadId ?? null}
        onSelect={(id) => void chat.selectThread(id)}
        onNew={chat.newThread}
        onRename={chat.renameThread}
        onDelete={chat.deleteThread}
      />
      <div className="chat-main">
        {chat.ollama && !chat.ollama.available && (
          <div className="chat-banner" role="status">
            Ollama unavailable on 127.0.0.1:11434. Start Ollama and click Refresh models.
          </div>
        )}
        {chat.ollama?.available && chat.ollama.models.length === 0 && (
          <div className="chat-banner" role="status">
            No compatible local completion models found in Ollama.
          </div>
        )}
        {chat.error && (
          <div className="chat-banner error" role="alert">
            {chat.error}
          </div>
        )}
        {chat.lastPersistedWarning && (
          <div className="chat-banner error" role="alert">
            Response could not be saved to local storage.
          </div>
        )}
        {showEmpty ? (
          <div className="assistant flex flex-col items-center">
            <Core />
            <h1>What’s on your mind?</h1>
            <p className="subtitle">Local-first conversations in English, हिंदी, or Hinglish.</p>
          </div>
        ) : (
          <MessageList
            messages={chat.currentMessages}
            proposals={chat.currentProposals}
            activeGen={chat.activeGen}
            isCurrentThreadGenerating={isCurrentGenerating}
            onApproveProposal={(p) => void chat.approveProposal(p)}
            onDenyProposal={(p) => void chat.denyProposal(p)}
          />
        )}
        <Composer
          draft={chat.currentDraft}
          onEdit={chat.editDraft}
          onSend={() => void chat.send()}
          onStop={handleStop}
          generating={!!chat.activeGen}
          storageHealthy={storageHealthy}
          ollama={chat.ollama}
          loadingModels={chat.loadingModels}
          selectedModel={chat.selectedModel}
          onSelectModel={(m) => void chat.selectModel(m)}
          onRefreshModels={() => void chat.refreshModels()}
          keepAlive={chat.keepAlive}
          onSelectKeepAlive={chat.setKeepAlive}
          snapshot={chat.snapshot}
          onAttachSnapshot={() => void chat.attachSnapshot()}
          onClearSnapshot={chat.clearSnapshot}
          voice={voice}
          onToggleVoice={() => void toggleVoice()}
        />
      </div>
    </div>
  )
}
