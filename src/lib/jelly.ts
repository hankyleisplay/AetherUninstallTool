const JELLY_SELECTOR =
  'button:not(:disabled), input.aether-checkbox:not(:disabled), input.aether-switch:not(:disabled)';

const timers = new WeakMap<HTMLElement, number>();

/** Attaches a global click listener triggering tactile jelly squish-and-bounce feedback. */
export function initJellyEffects(): () => void {
  if (typeof document === 'undefined' || typeof window === 'undefined') {
    return () => {};
  }

  const handleClick = (event: MouseEvent) => {
    if (
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    ) {
      return;
    }
    const target = event.target;
    if (!(target instanceof Element)) {
      return;
    }
    const el = target.closest(JELLY_SELECTOR);
    if (!(el instanceof HTMLElement)) {
      return;
    }

    const prevTimer = timers.get(el);
    if (prevTimer != null) {
      window.clearTimeout(prevTimer);
    }

    el.removeAttribute('data-jelly');
    // Force a single-element reflow so rapid consecutive clicks restart the bounce.
    void el.offsetWidth;
    el.setAttribute('data-jelly', 'pop');

    const cleanup = () => {
      el.removeAttribute('data-jelly');
      el.removeEventListener('animationend', onEnd);
      timers.delete(el);
    };
    const onEnd = (animEvent: AnimationEvent) => {
      if (animEvent.animationName === 'aether-jelly-pop') {
        cleanup();
      }
    };
    el.addEventListener('animationend', onEnd);
    const id = window.setTimeout(cleanup, 460);
    timers.set(el, id);
  };

  document.addEventListener('click', handleClick, true);
  return () => {
    document.removeEventListener('click', handleClick, true);
  };
}
