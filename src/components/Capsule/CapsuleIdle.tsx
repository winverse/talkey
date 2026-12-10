import { motion, useReducedMotion } from 'framer-motion'
import { spring } from '../../lib/animations'
import { MicOff } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { CapsuleLogo } from './CapsuleLogo'
import { useMicMuted } from './useMicMuted'

export function CapsuleIdle() {
  const reduced = useReducedMotion()
  const { t } = useTranslation()
  const muted = useMicMuted()

  return (
    <motion.div
      className="relative z-10 flex items-center justify-center w-9 h-9 cursor-grab active:cursor-grabbing"
      whileHover={reduced ? undefined : { scale: 1.06 }}
      transition={spring.smooth}
    >
      {/* Subtle breathing wrapper */}
      <motion.div
        animate={
          reduced
            ? undefined
            : {
                scale: [1, 1.02, 1],
              }
        }
        transition={{ repeat: Infinity, duration: 3, ease: 'easeInOut' }}
      >
        <CapsuleLogo size={18} className="drop-shadow-sm" />
      </motion.div>
      {muted && (
        <span
          className="absolute -right-0.5 -bottom-0.5 flex h-4 w-4 items-center justify-center rounded-full bg-red-600 ring-1 ring-black/40"
          title={t('capsule.micMuted')}
          aria-label={t('capsule.micMuted')}
        >
          <MicOff size={9} strokeWidth={2.6} className="text-white" />
        </span>
      )}
    </motion.div>
  )
}
