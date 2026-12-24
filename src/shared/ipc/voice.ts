import { invoke } from '@tauri-apps/api/core'
import type { TranscriptionResult, VoiceDeviceList, VoiceInfo, VoiceStatus } from './bindings'

const protocol = 1

export function getVoiceStatus(): Promise<VoiceStatus> {
  return invoke<VoiceStatus>('get_voice_status', { request: { protocol } })
}

export function listAudioDevices(): Promise<VoiceDeviceList> {
  return invoke<VoiceDeviceList>('list_audio_devices', { request: { protocol } })
}

export function setVoiceDevices(
  inputId: string | null,
  outputId: string | null,
): Promise<VoiceStatus> {
  return invoke<VoiceStatus>('set_voice_devices', {
    request: { protocol, inputId, outputId },
  })
}

export function startVoiceRecording(threadId: string | null): Promise<VoiceStatus> {
  return invoke<VoiceStatus>('start_voice_recording', {
    request: { protocol, threadId },
  })
}

export function stopVoice(): Promise<VoiceStatus> {
  return invoke<VoiceStatus>('stop_voice', { request: { protocol } })
}

export function playVoiceTest(): Promise<VoiceStatus> {
  return invoke<VoiceStatus>('play_voice_test', { request: { protocol } })
}

export function transcribeVoice(threadId: string | null): Promise<TranscriptionResult> {
  return invoke<TranscriptionResult>('transcribe_voice', {
    request: { protocol, threadId },
  })
}

export function listVoices(): Promise<VoiceInfo[]> {
  return invoke<VoiceInfo[]>('list_voices', { request: { protocol } })
}

export function setSpeechSettings(
  enabled: boolean,
  voiceId: string,
  rate: number,
  volume: number,
): Promise<VoiceStatus> {
  return invoke<VoiceStatus>('set_speech_settings', {
    request: { protocol, enabled, voiceId, rate, volume },
  })
}

export function testTtsVoice(): Promise<VoiceStatus> {
  return invoke<VoiceStatus>('test_tts_voice', { request: { protocol } })
}
