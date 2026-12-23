import { Core } from '../assistant/Core'
import { ThreadList } from './ThreadList'
import { MessageList } from './MessageList'
import { Composer } from './Composer'
import type { ChatState } from './useChat'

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
          onStop={() => void chat.stop()}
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
        />
      </div>
    </div>
  )
}
