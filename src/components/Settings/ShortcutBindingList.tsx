import { useCallback, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { MoreHorizontal, Plus, X } from 'lucide-react'
import { bindingFromHotkey, hotkeyFromBinding, isMacPlatform } from '../../stores/appStore'
import type { HotkeyRole } from '../../lib/tauri'
import type { ShortcutBinding } from '../../stores/appStore'
import { pauseHotkey, resumeHotkey } from '../../lib/tauri'
import { hotkeyLabel } from '../../lib/engineLabels'

const STANDALONE_KEYS = new Set([
  'Space',
  'Tab',
  'Enter',
  'Backspace',
  'Escape',
  'Delete',
  'Insert',
  'Home',
  'End',
  'PageUp',
  'PageDown',
  'Up',
  'Down',
  'Left',
  'Right',
  'F1',
  'F2',
  'F3',
  'F4',
  'F5',
  'F6',
  'F7',
  'F8',
  'F9',
  'F10',
  'F11',
  'F12',
])

const MAX_BINDINGS = 3

/** Right-hand modifiers that can be used alone (native hotkey runtime). */
const LONE_MODIFIER_CODES: Record<string, string> = {
  MetaRight: 'RightCommand',
  OSRight: 'RightCommand',
  AltRight: 'RightAlt',
  ControlRight: 'RightCtrl',
  ShiftRight: 'RightShift',
}

/** Keys (by `event.code`) that can follow a held right-hand modifier. */
const COMBO_CODE_KEYS: Record<string, string> = {
  Space: 'Space',
  Slash: '/',
  Period: '.',
  Comma: ',',
  Semicolon: ';',
  Quote: "'",
  BracketLeft: '[',
  BracketRight: ']',
  Minus: '-',
  Equal: '=',
  Backquote: '`',
  Backslash: '\\',
  Enter: 'Enter',
  Tab: 'Tab',
  Escape: 'Escape',
  Backspace: 'Backspace',
  ArrowUp: 'Up',
  ArrowDown: 'Down',
  ArrowLeft: 'Left',
  ArrowRight: 'Right',
}

/**
 * Numeric keypad keys (by `event.code`). They are recorded by position so a
 * keypad `1` or `+` never collapses into the main row's `1` or `=`, and they
 * can be used alone like F1-F12.
 */
const NUMPAD_CODES = new Set([
  'Numpad0',
  'Numpad1',
  'Numpad2',
  'Numpad3',
  'Numpad4',
  'Numpad5',
  'Numpad6',
  'Numpad7',
  'Numpad8',
  'Numpad9',
  'NumpadAdd',
  'NumpadSubtract',
  'NumpadMultiply',
  'NumpadDivide',
  'NumpadDecimal',
  'NumpadEnter',
  'NumpadEqual',
])

function comboKeyFromCode(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3)
  if (/^Digit[0-9]$/.test(code)) return code.slice(5)
  if (/^F([1-9]|1[0-2])$/.test(code)) return code
  return COMBO_CODE_KEYS[code] ?? null
}

interface HotkeyRecorderProps {
  value: string
  onSaved: (hotkey: string) => void
  validateHotkey?: (hotkey: string) => string | null
  specialOptions?: Array<{ value: string; label: string }>
  disabled?: boolean
  autoStart?: boolean
  onCancel?: () => void
}

export function HotkeyRecorder({
  value,
  onSaved,
  validateHotkey,
  specialOptions,
  disabled = false,
  autoStart = false,
  onCancel,
}: HotkeyRecorderProps) {
  const { t } = useTranslation()
  const isMac = isMacPlatform()
  const [recording, setRecording] = useState(false)
  const [pending, setPending] = useState<string | null>(null)
  const [modifierHint, setModifierHint] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const autoConfirmTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const autoStarted = useRef(false)
  const recordingRef = useRef(false)
  // Right-hand modifier pressed with nothing else yet; a release without any
  // other key in between records it as a lone hotkey (e.g. RightCommand).
  const loneModifier = useRef<string | null>(null)
  // Right-hand modifier currently held alone; the next key makes a native
  // combo such as RightCommand+/ instead of the generic Command+/.
  const heldRight = useRef<string | null>(null)

  const clearTimer = useCallback(() => {
    if (!autoConfirmTimer.current) return
    clearTimeout(autoConfirmTimer.current)
    autoConfirmTimer.current = null
  }, [])

  const confirmHotkey = useCallback(
    (hotkey: string) => {
      clearTimer()
      recordingRef.current = false
      setRecording(false)
      setModifierHint(null)
      setPending(null)
      const validationError = validateHotkey?.(hotkey)
      if (validationError) {
        setError(validationError)
        resumeHotkey().catch((resumeError) => setError(String(resumeError)))
        return
      }
      setError(null)
      onSaved(hotkey)
      resumeHotkey().catch((resumeError) => setError(String(resumeError)))
    },
    [clearTimer, onSaved, validateHotkey],
  )

  const proposeHotkey = useCallback(
    (combo: string) => {
      setPending(combo)
      if (autoConfirmTimer.current) clearTimeout(autoConfirmTimer.current)
      autoConfirmTimer.current = setTimeout(() => confirmHotkey(combo), 1500)
    },
    [confirmHotkey],
  )

  const cancelRecording = useCallback(() => {
    clearTimer()
    recordingRef.current = false
    setRecording(false)
    setPending(null)
    setModifierHint(null)
    setError(null)
    resumeHotkey().catch(() => {})
    onCancel?.()
  }, [clearTimer, onCancel])

  const startRecording = useCallback(() => {
    if (disabled) return
    pauseHotkey().catch(() => {})
    recordingRef.current = true
    setRecording(true)
    setPending(null)
    setModifierHint(null)
    setError(null)
  }, [disabled])

  useEffect(() => {
    return () => {
      if (!recordingRef.current) return
      recordingRef.current = false
      resumeHotkey().catch(() => {})
    }
  }, [])

  useEffect(() => {
    if (!autoStart || autoStarted.current) return
    autoStarted.current = true
    startRecording()
  }, [autoStart, startRecording])

  const handleKeyDown = useCallback(
    (event: KeyboardEvent) => {
      event.preventDefault()
      event.stopPropagation()

      const parts: string[] = []
      if (isMac && event.metaKey) parts.push('Command')
      if (event.ctrlKey) parts.push('Ctrl')
      if (event.altKey) parts.push(isMac ? 'Option' : 'Alt')
      if (event.shiftKey) parts.push('Shift')
      if (!isMac && event.metaKey) parts.push('Meta')

      // Match right-hand modifiers by position (`event.code`) too: Korean
      // keyboard types such as kbd101a report right Ctrl/Alt as
      // `HanjaMode`/`HangulMode` (or `Process` under the IME), not `Control`.
      const lone = LONE_MODIFIER_CODES[event.code]
      if (lone || ['Control', 'Shift', 'Alt', 'Meta', 'OS', 'AltGraph'].includes(event.key)) {
        if (lone) {
          heldRight.current = parts.length <= 1 ? lone : null
        } else if (
          event.code === 'ShiftLeft' &&
          heldRight.current &&
          heldRight.current !== 'RightShift' &&
          parts.length === 2
        ) {
          loneModifier.current = null
          proposeHotkey(`${heldRight.current}+LeftShift`)
          return
        } else {
          heldRight.current = null
        }
        loneModifier.current = lone && parts.length <= 1 && !event.repeat ? lone : null
        setModifierHint(parts.length > 0 ? `${parts.join('+')}+...` : null)
        return
      }

      loneModifier.current = null
      setModifierHint(null)
      // The held right key adds no modifier flag when the layout maps it to
      // 한자/한/영, so zero flags also means "only the right key is held".
      if (heldRight.current && parts.length <= 1) {
        const comboKey = comboKeyFromCode(event.code)
        if (comboKey) {
          proposeHotkey(`${heldRight.current}+${comboKey}`)
          return
        }
      }
      if (NUMPAD_CODES.has(event.code)) {
        parts.push(event.code)
        proposeHotkey(parts.join('+'))
        return
      }
      const keyMap: Record<string, string> = {
        ' ': 'Space',
        Tab: 'Tab',
        Enter: 'Enter',
        Backspace: 'Backspace',
        Escape: 'Escape',
        Delete: 'Delete',
        Insert: 'Insert',
        Home: 'Home',
        End: 'End',
        PageUp: 'PageUp',
        PageDown: 'PageDown',
        ArrowUp: 'Up',
        ArrowDown: 'Down',
        ArrowLeft: 'Left',
        ArrowRight: 'Right',
        '。': '.',
        '?': '/',
      }
      let keyName = keyMap[event.key] || event.key
      if (keyName.length === 1) keyName = keyName.toUpperCase()
      if (parts.length === 0 && !STANDALONE_KEYS.has(keyName)) return

      parts.push(keyName)
      proposeHotkey(parts.join('+'))
    },
    [isMac, proposeHotkey],
  )

  const handleKeyUp = useCallback(
    (event: KeyboardEvent) => {
      setModifierHint(null)
      if (heldRight.current && LONE_MODIFIER_CODES[event.code] === heldRight.current) {
        heldRight.current = null
      }
      const lone = loneModifier.current
      loneModifier.current = null
      if (!lone || LONE_MODIFIER_CODES[event.code] !== lone) return
      event.preventDefault()
      event.stopPropagation()
      proposeHotkey(lone)
    },
    [proposeHotkey],
  )

  useEffect(() => {
    if (!recording) return
    loneModifier.current = null
    heldRight.current = null
    window.addEventListener('keydown', handleKeyDown, true)
    window.addEventListener('keyup', handleKeyUp, true)
    return () => {
      window.removeEventListener('keydown', handleKeyDown, true)
      window.removeEventListener('keyup', handleKeyUp, true)
      clearTimer()
    }
  }, [clearTimer, handleKeyDown, handleKeyUp, recording])

  const handleClick = () => {
    if (disabled) return
    if (recording && pending) {
      confirmHotkey(pending)
    } else if (recording) {
      cancelRecording()
    } else {
      startRecording()
    }
  }

  return (
    <div className="min-w-0">
      <div className="flex min-w-0 items-center gap-1">
        <button
          type="button"
          onClick={handleClick}
          disabled={disabled}
          className={`h-9 min-w-0 flex-1 rounded-[8px] border px-3 text-left font-mono text-[12px] transition-colors disabled:opacity-40 ${
            recording
              ? 'border-text-secondary bg-bg-tertiary text-text-primary ring-2 ring-text-secondary/20'
              : 'border-transparent bg-bg-secondary text-text-primary hover:border-border'
          }`}
        >
          {recording
            ? (pending && hotkeyLabel(pending)) || modifierHint || t('settings.pressKeyCombination')
            : hotkeyLabel(value)}
        </button>
        {recording && onCancel && (
          <button
            type="button"
            onClick={cancelRecording}
            aria-label={t('common.cancel')}
            title={t('common.cancel')}
            className="grid h-9 w-8 flex-none place-items-center rounded-[6px] border-none bg-transparent text-text-tertiary hover:bg-bg-hover hover:text-text-primary"
          >
            <X size={14} />
          </button>
        )}
      </div>
      {recording && pending && (
        <p className="mt-1 text-[11px] text-text-tertiary">{t('settings.clickToConfirm')}</p>
      )}
      {recording && specialOptions && specialOptions.length > 0 && (
        <div className="mt-1.5 flex flex-wrap gap-1.5">
          {specialOptions.map((option) => (
            <button
              key={option.value}
              type="button"
              onClick={() => confirmHotkey(option.value)}
              className="rounded-[8px] border border-border bg-bg-secondary px-2 py-1 text-[11px] text-text-secondary hover:border-border-focus hover:text-text-primary"
            >
              {option.label}
            </button>
          ))}
        </div>
      )}
      {error && <p className="mt-1 text-[11px] text-error">{error}</p>}
    </div>
  )
}

interface ShortcutBindingListProps {
  role: Extract<HotkeyRole, 'dictation' | 'ask' | 'translate'>
  label: string
  bindings: ShortcutBinding[]
  otherBindings: ShortcutBinding[]
  required: boolean
  specialOptions: Array<{ value: string; label: string }>
  onChange: (bindings: ShortcutBinding[]) => void
  disabled?: boolean
  trailingAction?: React.ReactNode
}

function bindingIdentity(binding: ShortcutBinding) {
  const semanticModifiers = binding.modifiers.map((modifier) => {
    if (modifier === 'Option') return 'Alt'
    if (modifier === 'Command') return 'Super'
    return modifier
  })
  return [...semanticModifiers, binding.primary].join('+')
}

export function ShortcutBindingList({
  role,
  label,
  bindings,
  otherBindings,
  required,
  specialOptions,
  onChange,
  disabled = false,
  trailingAction,
}: ShortcutBindingListProps) {
  const { t } = useTranslation()
  const [adding, setAdding] = useState(false)
  const [menuIndex, setMenuIndex] = useState<number | null>(null)
  const menuButtonRefs = useRef<Array<HTMLButtonElement | null>>([])
  const atLimit = bindings.length >= MAX_BINDINGS

  useEffect(() => {
    if (atLimit) setAdding(false)
  }, [atLimit])

  const closeMenu = useCallback((restoreFocus = false) => {
    setMenuIndex((current) => {
      if (restoreFocus && current !== null) {
        requestAnimationFrame(() => menuButtonRefs.current[current]?.focus())
      }
      return null
    })
  }, [])

  useEffect(() => {
    if (menuIndex === null) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      closeMenu(true)
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [closeMenu, menuIndex])

  const validate = (hotkey: string, editingIndex: number | null) => {
    const candidate = bindingFromHotkey(hotkey)
    if (!candidate) return t('settings.hotkeyInvalid')
    const identity = bindingIdentity(candidate)
    const ownConflicts = bindings.some(
      (binding, index) => index !== editingIndex && bindingIdentity(binding) === identity,
    )
    const externalConflict = otherBindings.some((binding) => bindingIdentity(binding) === identity)
    return ownConflicts || externalConflict ? t('settings.hotkeyConflict') : null
  }

  const saveAt = (index: number, hotkey: string) => {
    const binding = bindingFromHotkey(hotkey)
    if (!binding) return
    onChange(bindings.map((current, currentIndex) => (currentIndex === index ? binding : current)))
  }

  const makePrimary = (index: number) => {
    if (index <= 0 || index >= bindings.length) return
    onChange([bindings[index], ...bindings.filter((_, currentIndex) => currentIndex !== index)])
  }

  return (
    <div data-hotkey-role={role}>
      <div className="mb-1.5 flex min-h-7 items-center gap-2">
        <p className="min-w-0 flex-1 text-[12px] font-medium text-text-secondary">{label}</p>
        {trailingAction}
        <button
          type="button"
          aria-label={t('settings.shortcutAdd')}
          title={t('settings.shortcutAdd')}
          disabled={disabled || atLimit || adding}
          onClick={() => setAdding(true)}
          className="grid h-7 w-7 place-items-center rounded-[6px] border-none bg-transparent text-text-tertiary hover:bg-bg-hover hover:text-text-primary disabled:opacity-35"
        >
          <Plus size={14} />
        </button>
      </div>

      <div className="space-y-1.5">
        {bindings.map((binding, index) => (
          <div
            key={`${bindingIdentity(binding)}-${index}`}
            className="flex min-w-0 items-start gap-1"
          >
            <div className="min-w-0 flex-1">
              <HotkeyRecorder
                value={hotkeyFromBinding(binding)}
                disabled={disabled}
                specialOptions={specialOptions}
                validateHotkey={(hotkey) => validate(hotkey, index)}
                onSaved={(hotkey) => saveAt(index, hotkey)}
              />
              {bindings.length > 1 && index === 0 && (
                <p className="mt-0.5 text-[10px] text-text-tertiary">
                  {t('settings.shortcutPrimary')}
                </p>
              )}
            </div>
            {(bindings.length > 1 || !required) && (
              <div className="relative flex-none">
                <button
                  ref={(element) => {
                    menuButtonRefs.current[index] = element
                  }}
                  type="button"
                  aria-label={t('settings.shortcutManage')}
                  title={t('settings.shortcutManage')}
                  aria-expanded={menuIndex === index}
                  onClick={() => setMenuIndex((current) => (current === index ? null : index))}
                  disabled={disabled}
                  className="grid h-9 w-8 place-items-center rounded-[6px] border-none bg-transparent text-text-tertiary hover:bg-bg-hover hover:text-text-primary disabled:opacity-35"
                >
                  <MoreHorizontal size={14} />
                </button>
                {menuIndex === index && (
                  <>
                    <div className="fixed inset-0 z-30" onClick={() => closeMenu(true)} />
                    <div className="absolute right-0 top-9 z-40 min-w-[150px] rounded-[8px] border border-border bg-bg-primary py-1 shadow-float">
                      {index > 0 && (
                        <button
                          type="button"
                          onClick={() => {
                            closeMenu()
                            makePrimary(index)
                          }}
                          className="block w-full px-3 py-2 text-left text-[12px] text-text-secondary hover:bg-bg-hover hover:text-text-primary"
                        >
                          {t('settings.shortcutMakePrimary')}
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => {
                          closeMenu()
                          onChange(bindings.filter((_, currentIndex) => currentIndex !== index))
                        }}
                        className="block w-full px-3 py-2 text-left text-[12px] text-text-secondary hover:bg-bg-hover hover:text-error"
                      >
                        {t('settings.shortcutRemove')}
                      </button>
                    </div>
                  </>
                )}
              </div>
            )}
          </div>
        ))}

        {adding && !atLimit && (
          <HotkeyRecorder
            value=""
            disabled={disabled}
            autoStart
            onCancel={() => setAdding(false)}
            specialOptions={specialOptions}
            validateHotkey={(hotkey) => validate(hotkey, null)}
            onSaved={(hotkey) => {
              const binding = bindingFromHotkey(hotkey)
              if (!binding) return
              setAdding(false)
              onChange([...bindings, binding])
            }}
          />
        )}
      </div>

      {atLimit && (
        <p className="mt-1 text-[10px] text-text-tertiary">{t('settings.shortcutMax')}</p>
      )}
    </div>
  )
}
