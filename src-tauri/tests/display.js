// Only injected into the offline preview or layout test WebView.
// Exercise the shipped reduced-motion rule without changing OS settings.
window.reducePreviewMotion = () => {
  const motion = Array.from(document.styleSheets)
    .flatMap((sheet) => Array.from(sheet.cssRules))
    .find((rule) => rule.conditionText?.includes('prefers-reduced-motion: reduce'))
  if (!motion) throw new Error('Missing reduced-motion stylesheet')
  const original = motion.media.mediaText
  motion.media.mediaText = 'all'
  const probe = document.createElement('span')
  probe.style.cssText = 'animation: probe 5s; transition: opacity 1s; scroll-behavior: smooth'
  document.body.appendChild(probe)
  try {
    const style = getComputedStyle(probe)
    if (style.animationName !== 'none' || style.transitionDuration !== '0s' || style.scrollBehavior !== 'auto') {
      throw new Error('Reduced motion must suppress animations and transitions')
    }
  } finally {
    probe.remove()
  }
  return () => {
    motion.media.mediaText = original
  }
}
