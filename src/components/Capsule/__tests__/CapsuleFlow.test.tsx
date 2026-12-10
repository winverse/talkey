import React from 'react'
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { useAppStore } from '../../../stores/appStore'
import {
  abortRecording,
  getMicMuted,
  setActiveTranslationTarget,
  stopAskFlow,
} from '../../../lib/tauri'
import { Capsule } from '../index'

vi.mock('framer-motion', () => ({
  AnimatePresence: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  motion: new Proxy(
    {},
    {
      get:
        (_target, tag: string) =>
        ({ children, ...props }: React.HTMLAttributes<HTMLElement>) =>
          React.createElement(tag, props, children),
    },
  ),
  useReducedMotion: () => true,
}))

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
  }),
}))

vi.mock('../../../hooks/useCapsuleResize', () => ({
  useCapsuleResize: () => ({ width: 200, height: 36 }),
}))

vi.mock('../../../lib/tauri', () => ({
  abortAskDictation: vi.fn().mockResolvedValue(undefined),
  abortRecording: vi.fn().mockResolvedValue(undefined),
  getInputDeviceName: vi.fn().mockResolvedValue('MacBook Pro Microphone'),
  getMicMuted: vi.fn().mockResolvedValue(false),
  setActiveTranslationTarget: vi.fn().mockResolvedValue({
    targets: ['en', 'ja'],
    active_target: 'ja',
  }),
  setCapsuleAutoHide: vi.fn().mockResolvedValue(undefined),
  stopAskFlow: vi.fn().mockResolvedValue(undefined),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}))

const eventHandlers = vi.hoisted(() => new Map<string, (e: { payload: unknown }) => void>())

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn((event: string, handler: (e: { payload: unknown }) => void) => {
    eventHandlers.set(event, handler)
    return Promise.resolve(() => eventHandlers.delete(event))
  }),
}))

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
  useAppStore.setState(useAppStore.getInitialState())
})

describe('Capsule flow states', () => {
  beforeEach(() => {
    useAppStore.setState({
      pipelineState: 'idle',
      pipelineError: null,
      contextMenuOpen: false,
      contextMenuReady: false,
      translationTargetMenuOpen: false,
      activeVoiceMode: null,
      partialTranscript: '',
    })
  })

  it('renders preparing state with the finish button disabled', () => {
    useAppStore.setState({ pipelineState: 'preparing' })

    render(<Capsule />)

    expect(screen.getByTitle('capsule.preparing')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'capsule.finishRecording' })).toBeDisabled()
  })

  it('shows the microphone name above the recording capsule', async () => {
    useAppStore.setState({ pipelineState: 'recording' })

    render(<Capsule />)

    expect(await screen.findByText('MacBook Pro Microphone')).toBeInTheDocument()
  })

  it('warns that the microphone is muted above the recording capsule', async () => {
    vi.mocked(getMicMuted).mockResolvedValueOnce(true)
    useAppStore.setState({ pipelineState: 'recording' })

    render(<Capsule />)

    expect(await screen.findByText('capsule.micMuted')).toBeInTheDocument()
    expect(screen.queryByText('MacBook Pro Microphone')).not.toBeInTheDocument()
  })

  it('marks the idle capsule when the microphone is muted from outside', async () => {
    render(<Capsule />)

    expect(screen.queryByLabelText('capsule.micMuted')).not.toBeInTheDocument()
    await waitFor(() => expect(eventHandlers.has('mic:muted')).toBe(true))
    act(() => eventHandlers.get('mic:muted')?.({ payload: true }))
    expect(screen.getByLabelText('capsule.micMuted')).toBeInTheDocument()
    act(() => eventHandlers.get('mic:muted')?.({ payload: false }))
    expect(screen.queryByLabelText('capsule.micMuted')).not.toBeInTheDocument()
  })

  it('finishes recording with the check button and cancels with X', async () => {
    useAppStore.setState({ pipelineState: 'recording' })

    render(<Capsule />)

    fireEvent.click(screen.getByRole('button', { name: 'capsule.finishRecording' }))
    expect(invoke).toHaveBeenCalledWith('stop_recording')

    fireEvent.click(screen.getByRole('button', { name: 'capsule.cancelRecording' }))
    await waitFor(() => expect(abortRecording).toHaveBeenCalledTimes(1))
    await waitFor(() => expect(useAppStore.getState().capsuleNotice).toBe('cancelled'))
  })

  it('shows the cancelled notice while idle', () => {
    useAppStore.setState({ pipelineState: 'idle', capsuleNotice: 'cancelled' })

    render(<Capsule />)

    expect(screen.getByText('capsule.cancelled')).toBeInTheDocument()
  })

  it('renders transcribing state with partial transcript when available', () => {
    useAppStore.setState({
      pipelineState: 'transcribing',
      partialTranscript: 'hello world',
    })

    render(<Capsule />)

    expect(screen.getByText(/hello world/)).toBeInTheDocument()
  })

  it('renders thinking state during polishing', () => {
    useAppStore.setState({ pipelineState: 'polishing' })

    render(<Capsule />)

    expect(screen.getByText('capsule.thinking')).toBeInTheDocument()
  })

  it('does not start dictation when the idle capsule is clicked', () => {
    const { container } = render(<Capsule />)
    const shell = container.querySelector('.jelly-capsule')
    expect(shell).toBeTruthy()

    const pointerUp = new Event('pointerup', { bubbles: true })
    Object.defineProperty(pointerUp, 'button', { value: 0 })
    fireEvent(shell as Element, pointerUp)

    expect(invoke).not.toHaveBeenCalledWith('start_recording')
  })

  it('renders Ask recording in the capsule and stops Ask when clicked', () => {
    useAppStore.setState({ pipelineState: 'ask_recording' })

    const { container } = render(<Capsule />)

    expect(screen.getByLabelText('ask.title')).toBeInTheDocument()

    const pointerUp = new Event('pointerup', { bubbles: true })
    Object.defineProperty(pointerUp, 'button', { value: 0 })
    fireEvent(container.querySelector('.capsule-dark') as Element, pointerUp)

    expect(stopAskFlow).toHaveBeenCalledTimes(1)
  })

  it('renders Ask thinking in the capsule', () => {
    useAppStore.setState({ pipelineState: 'ask_thinking' })

    render(<Capsule />)

    expect(screen.getByText('ask.title')).toBeInTheDocument()
    expect(screen.getByText('ask.title')).toHaveClass('whitespace-nowrap')
    expect(screen.getByText('ask.thinking')).toBeInTheDocument()
  })

  it('shows the language chip only while Translate is recording', () => {
    useAppStore.setState({
      pipelineState: 'recording',
      activeVoiceMode: 'dictate',
      config: {
        ...useAppStore.getState().config,
        translation: { targets: ['en', 'ja'], active_target: 'en' },
      },
    })
    const { rerender } = render(<Capsule />)

    expect(screen.queryByRole('button', { name: 'capsule.translationTarget en' })).toBeNull()

    useAppStore.setState({ activeVoiceMode: 'translate' })
    rerender(<Capsule />)
    expect(screen.getByRole('button', { name: 'capsule.translationTarget en' })).toBeInTheDocument()

    useAppStore.setState({ pipelineState: 'transcribing' })
    rerender(<Capsule />)
    expect(screen.queryByRole('button', { name: 'capsule.translationTarget en' })).toBeNull()
  })

  it('switches the active target without restarting or stopping recording', async () => {
    useAppStore.setState({
      pipelineState: 'recording',
      activeVoiceMode: 'translate',
      config: {
        ...useAppStore.getState().config,
        translation: { targets: ['en', 'ja'], active_target: 'en' },
      },
    })
    render(<Capsule />)

    fireEvent.pointerDown(screen.getByRole('button', { name: 'capsule.translationTarget en' }))
    fireEvent.click(screen.getByRole('button', { name: 'capsule.translationTarget en' }))
    fireEvent.click(screen.getByRole('menuitemradio', { name: '日本語' }))

    await waitFor(() => expect(setActiveTranslationTarget).toHaveBeenCalledWith('ja'))
    expect(invoke).not.toHaveBeenCalledWith('stop_recording')
    expect(invoke).not.toHaveBeenCalledWith('start_recording')
    expect(useAppStore.getState().config.translation.active_target).toBe('ja')
  })

  it('widens the capsule shell for the language chip and closes the target menu on Escape', async () => {
    useAppStore.setState({
      pipelineState: 'recording',
      activeVoiceMode: 'translate',
      config: {
        ...useAppStore.getState().config,
        translation: { targets: ['en', 'ja'], active_target: 'en' },
      },
    })
    const { container } = render(<Capsule />)
    const chip = screen.getByRole('button', { name: 'capsule.translationTarget en' })

    fireEvent.click(chip)
    expect(screen.getByRole('menu', { name: 'capsule.translationTargets' })).toBeInTheDocument()

    fireEvent.keyDown(window, { key: 'Escape' })
    expect(screen.queryByRole('menu', { name: 'capsule.translationTargets' })).toBeNull()
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'capsule.translationTarget en' })).toHaveFocus(),
    )

    const shell = container.querySelector('.capsule-dark') as HTMLElement
    expect(shell.style.width).toBe('190px')
    expect(shell.style.height).toBe('36px')
  })
})
