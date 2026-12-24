import { useCallback, useEffect, useRef, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { cancelChat, listModels, previewSnapshot, startChat } from '../../shared/ipc/chat'
import { denyProposal as denyProposalIpc, requestLaunch } from '../../shared/ipc/actions'
import {
  deleteThread as deleteThreadIpc,
  listThreads as listThreadsIpc,
  readThread as readThreadIpc,
  renameThread as renameThreadIpc,
  setPreference,
} from '../../shared/ipc/storage'
import type {
  ActionProposal,
  ChatEvent,
  KeepAliveOption,
  MessageRecord,
  OllamaStatus,
  SnapshotPreview,
  StorageHealth,
  ThreadSummary,
} from '../../shared/ipc/bindings'

export type UiProposal = ActionProposal & { messageId?: string | undefined }
export const RECOMMENDED_MODEL = 'gemma4:12b'
const NEW_DRAFT_KEY = '__new__'

export type ActiveGeneration = {
  requestId: string | null
  threadId: string
  assistantMessageId: string
  phase: 'waiting' | 'streaming'
  text: string
  truncatedTurns: number
}

export function useChat({
  hostReady,
  storageHealth,
  savedModel,
  onAuditChanged,
}: {
  hostReady: boolean
  storageHealth: StorageHealth | null
  savedModel: string | null
  onAuditChanged?: () => void
}) {
  const [threads, setThreads] = useState<ThreadSummary[]>([])
  const [activeThreadId, setActiveThreadId] = useState<string | null>(null)
  const [messagesByThread, setMessagesByThread] = useState<Record<string, MessageRecord[]>>({})
  const [proposalsByThread, setProposalsByThread] = useState<Record<string, UiProposal[]>>({})
  const [drafts, setDrafts] = useState<Record<string, string>>({})
  const [activeGen, setActiveGen] = useState<ActiveGeneration | null>(null)
  const [ollama, setOllama] = useState<OllamaStatus | null>(null)
  const [loadingModels, setLoadingModels] = useState(false)
  const [selectedModel, setSelectedModel] = useState<string>('')
  const [keepAlive, setKeepAlive] = useState<KeepAliveOption>('five_minutes')
  const [snapshot, setSnapshot] = useState<SnapshotPreview | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [lastPersistedWarning, setLastPersistedWarning] = useState(false)

  const sendingRef = useRef(false)
  const activeReqIdRef = useRef<string | null>(null)
  const activeThreadRef = useRef<string | null>(null)
  const reqToMsgRef = useRef<Record<string, string>>({})
  const lastSeqRef = useRef<number>(0)
  const pendingEventsRef = useRef<ChatEvent[]>([])

  const batch = useRef('')
  const timer = useRef<number | null>(null)
  const discardBatch = useCallback(() => {
    if (timer.current !== null) window.clearTimeout(timer.current)
    timer.current = null
    batch.current = ''
  }, [])
  useEffect(() => discardBatch, [discardBatch])

  const storageHealthy = storageHealth === 'healthy'

  const refreshModels = useCallback(async () => {
    if (!hostReady || !isTauri()) return
    setLoadingModels(true)
    try {
      const status = await listModels()
      setOllama(status)
      if (status.available && status.models.length > 0) {
        setSelectedModel((prev) => {
          if (prev) return prev
          if (savedModel) return savedModel
          const rec = status.models.find((m) => m.name === RECOMMENDED_MODEL)
          return rec ? rec.name : status.models[0]!.name
        })
      }
    } catch {
      setOllama({
        available: false,
        version: null,
        models: [],
        error: 'ollama_unavailable',
        detail: 'Could not query local Ollama.',
      })
    } finally {
      setLoadingModels(false)
    }
  }, [hostReady, savedModel])

  const refreshThreads = useCallback(async () => {
    if (!hostReady || !storageHealthy || !isTauri()) return
    try {
      const page = await listThreadsIpc(50, 0)
      setThreads(page.threads)
    } catch {
      // Surface via storage health banner if degraded.
    }
  }, [hostReady, storageHealthy])

  useEffect(() => {
    if (savedModel && !selectedModel) {
      setSelectedModel(savedModel)
    }
  }, [savedModel, selectedModel])

  useEffect(() => {
    void refreshModels()
  }, [refreshModels])

  useEffect(() => {
    void refreshThreads()
  }, [refreshThreads])

  const selectThread = useCallback(
    async (id: string) => {
      setActiveThreadId(id)
      setError(null)
      if (!storageHealthy || !isTauri()) return
      try {
        const detail = await readThreadIpc(id)
        setMessagesByThread((prev) => ({ ...prev, [id]: detail.messages }))
      } catch {
        setError('Could not load conversation from local storage.')
      }
    },
    [storageHealthy],
  )

  const newThread = useCallback(() => {
    setActiveThreadId(null)
    setError(null)
  }, [])

  const editDraft = useCallback(
    (value: string) => {
      const key = activeThreadId ?? NEW_DRAFT_KEY
      setDrafts((prev) => ({ ...prev, [key]: value }))
    },
    [activeThreadId],
  )

  const selectModel = useCallback(
    async (model: string) => {
      setSelectedModel(model)
      setError(null)
      if (storageHealthy && isTauri()) {
        try {
          await setPreference('selected_model', JSON.stringify(model))
        } catch {
          setError('Model selected for this session, but could not be saved to SQLite.')
        }
      }
    },
    [storageHealthy],
  )

  const attachSnapshot = useCallback(async () => {
    setError(null)
    try {
      const prev = await previewSnapshot()
      setSnapshot(prev)
    } catch (e) {
      setError(`Could not attach system snapshot (${String(e)}).`)
    }
  }, [])

  const clearSnapshot = useCallback(() => setSnapshot(null), [])

  const renameThread = useCallback(async (id: string, title: string) => {
    const updated = await renameThreadIpc(id, title)
    setThreads((prev) => prev.map((t) => (t.id === id ? updated : t)))
  }, [])

  const deleteThread = useCallback(
    async (id: string) => {
      if (activeGen?.threadId === id) {
        setError('Stop the active generation before deleting this conversation.')
        return
      }
      await deleteThreadIpc(id)
      setThreads((prev) => prev.filter((t) => t.id !== id))
      setMessagesByThread((prev) => {
        const next = { ...prev }
        delete next[id]
        return next
      })
      if (activeThreadId === id) {
        setActiveThreadId(null)
      }
    },
    [activeGen?.threadId, activeThreadId],
  )

  const handleEvent = useCallback(
    (ev: ChatEvent) => {
      const currentId = activeReqIdRef.current
      if (!currentId && sendingRef.current) {
        pendingEventsRef.current.push(ev)
        return
      }
      if (ev.requestId !== currentId) return

      switch (ev.type) {
        case 'started': {
          activeThreadRef.current = ev.threadId
          reqToMsgRef.current[ev.requestId] = ev.assistantMessageId
          setActiveThreadId((prev) => prev ?? ev.threadId)
          setActiveGen((prev) =>
            prev
              ? {
                  ...prev,
                  requestId: ev.requestId,
                  threadId: ev.threadId,
                  assistantMessageId: ev.assistantMessageId,
                  truncatedTurns: ev.truncatedTurns,
                }
              : null,
          )
          break
        }
        case 'delta': {
          if (ev.seq <= lastSeqRef.current) return
          const first = lastSeqRef.current === 0
          lastSeqRef.current = ev.seq
          batch.current += ev.text
          const flush = () => {
            const text = batch.current
            discardBatch()
            setActiveGen((prev) =>
              prev && prev.requestId === ev.requestId
                ? { ...prev, phase: 'streaming', text: prev.text + text }
                : prev,
            )
          }
          if (first) flush()
          else if (timer.current === null) timer.current = window.setTimeout(flush, 32)
          break
        }
        case 'action_proposal': {
          const tid = ev.proposal.threadId
          const msgId = reqToMsgRef.current[ev.requestId]
          setProposalsByThread((prev) => {
            const list = prev[tid] ?? []
            if (list.some((p) => p.proposalId === ev.proposal.proposalId)) return prev
            return { ...prev, [tid]: [...list, { ...ev.proposal, messageId: msgId }] }
          })
          onAuditChanged?.()
          break
        }
        case 'completed':
        case 'cancelled':
        case 'failed': {
          discardBatch()
          delete reqToMsgRef.current[ev.requestId]
          const targetThread = activeThreadRef.current
          activeReqIdRef.current = null
          activeThreadRef.current = null
          lastSeqRef.current = 0
          setActiveGen(null)
          if (!ev.persisted) setLastPersistedWarning(true)
          if (ev.type === 'failed') setError(ev.message)
          if (targetThread && ev.persisted && isTauri()) {
            void readThreadIpc(targetThread)
              .then((detail) =>
                setMessagesByThread((prev) => ({ ...prev, [targetThread]: detail.messages })),
              )
              .catch(() => {})
            void refreshThreads()
          }
          break
        }
      }
    },
    [discardBatch, onAuditChanged, refreshThreads],
  )

  const send = useCallback(async () => {
    const key = activeThreadId ?? NEW_DRAFT_KEY
    const prompt = (drafts[key] ?? '').trim()
    if (!prompt || sendingRef.current || activeGen) return
    if (!storageHealthy) {
      setError('Local storage is unavailable. Repair storage before starting a persisted chat.')
      return
    }
    if (!selectedModel) {
      setError('Select an installed local model first.')
      return
    }

    sendingRef.current = true
    activeThreadRef.current = activeThreadId
    setError(null)
    setLastPersistedWarning(false)
    lastSeqRef.current = 0
    pendingEventsRef.current = []

    const optimisticUser: MessageRecord = {
      id: `opt-u-${Date.now()}`,
      threadId: activeThreadId ?? NEW_DRAFT_KEY,
      seq: (messagesByThread[activeThreadId ?? '']?.length ?? 0) + 1,
      role: 'user',
      content: prompt,
      model: null,
      status: 'completed',
      createdAtUtc: new Date().toISOString(),
    }

    if (activeThreadId) {
      setMessagesByThread((prev) => ({
        ...prev,
        [activeThreadId]: [...(prev[activeThreadId] ?? []), optimisticUser],
      }))
    }

    setActiveGen({
      requestId: null,
      threadId: activeThreadId ?? NEW_DRAFT_KEY,
      assistantMessageId: '',
      phase: 'waiting',
      text: '',
      truncatedTurns: 0,
    })

    try {
      const res = await startChat(
        {
          model: selectedModel,
          threadId: activeThreadId,
          prompt,
          snapshotId: snapshot?.snapshotId ?? null,
          keepAlive,
        },
        handleEvent,
      )
      activeReqIdRef.current = res.requestId
      setActiveGen((prev) => (prev ? { ...prev, requestId: res.requestId } : null))
      setDrafts((prev) => ({ ...prev, [key]: '' }))
      setSnapshot(null)
      const buffered = pendingEventsRef.current
      pendingEventsRef.current = []
      for (const ev of buffered) {
        handleEvent(ev)
      }
    } catch (e) {
      activeReqIdRef.current = null
      setActiveGen(null)
      setError(`Could not send message (${String(e)}). Your draft was preserved.`)
    } finally {
      sendingRef.current = false
    }
  }, [
    activeGen,
    activeThreadId,
    drafts,
    handleEvent,
    keepAlive,
    messagesByThread,
    selectedModel,
    snapshot?.snapshotId,
    storageHealthy,
  ])

  const stop = useCallback(async () => {
    const reqId = activeGen?.requestId ?? activeReqIdRef.current
    if (!reqId) return
    await cancelChat(reqId).catch(() => {})
  }, [activeGen?.requestId])

  const updateProposalStatus = useCallback(
    (threadId: string, proposalId: string, status: ActionProposal['status']) => {
      setProposalsByThread((prev) => ({
        ...prev,
        [threadId]: (prev[threadId] ?? []).map((p) =>
          p.proposalId === proposalId ? { ...p, status } : p,
        ),
      }))
    },
    [],
  )

  const approveProposal = useCallback(
    async (proposal: ActionProposal) => {
      setError(null)
      updateProposalStatus(proposal.threadId, proposal.proposalId, 'executing')
      try {
        const res = await requestLaunch(proposal.proposalId)
        updateProposalStatus(proposal.threadId, proposal.proposalId, res.status)
      } catch (e) {
        const code = String(e)
        const nextStatus: ActionProposal['status'] =
          code === 'proposal_expired'
            ? 'expired'
            : code === 'denied' || code === 'disabled' || code === 'confirmation_unavailable'
              ? 'denied'
              : code === 'audit_uncertain'
                ? 'unknown_outcome'
                : 'failed'
        updateProposalStatus(proposal.threadId, proposal.proposalId, nextStatus)
        setError(
          code === 'audit_uncertain'
            ? 'Launch outcome unknown. Check Activity before trying again. Further launches are blocked until restart.'
            : `Action not executed (${code}).`,
        )
      } finally {
        onAuditChanged?.()
      }
    },
    [onAuditChanged, updateProposalStatus],
  )

  const denyProposal = useCallback(
    async (proposal: ActionProposal) => {
      setError(null)
      try {
        const res = await denyProposalIpc(proposal.proposalId)
        updateProposalStatus(proposal.threadId, proposal.proposalId, res.status)
      } catch (e) {
        setError(`Could not deny proposal (${String(e)}).`)
      } finally {
        onAuditChanged?.()
      }
    },
    [onAuditChanged, updateProposalStatus],
  )

  const currentDraft = drafts[activeThreadId ?? NEW_DRAFT_KEY] ?? ''
  const currentMessages = activeThreadId ? (messagesByThread[activeThreadId] ?? []) : []
  const currentProposals = activeThreadId ? (proposalsByThread[activeThreadId] ?? []) : []

  return {
    threads,
    activeThreadId,
    currentMessages,
    currentProposals,
    currentDraft,
    activeGen,
    ollama,
    loadingModels,
    selectedModel,
    keepAlive,
    snapshot,
    error,
    lastPersistedWarning,
    refreshModels,
    selectThread,
    newThread,
    editDraft,
    selectModel,
    setKeepAlive,
    attachSnapshot,
    clearSnapshot,
    renameThread,
    deleteThread,
    send,
    stop,
    approveProposal,
    denyProposal,
  }
}

export type ChatState = ReturnType<typeof useChat>
