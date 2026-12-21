const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), [tabindex]:not([tabindex="-1"])';

/**
 * Wraps Tab between the window's focusable elements, so focus never leaves
 * the webview. In the small always-on-top windows (keyboard-shortcut sheet,
 * Settings) leaving it would count as losing focus and close the window.
 */
export function keepTabInside(e: KeyboardEvent): void {
  const focusables = Array.from(document.querySelectorAll<HTMLElement>(FOCUSABLE));
  if (focusables.length === 0) return;
  const active = document.activeElement as HTMLElement | null;
  if (e.shiftKey && active === focusables[0]) {
    e.preventDefault();
    focusables[focusables.length - 1].focus();
  } else if (!e.shiftKey && active === focusables[focusables.length - 1]) {
    e.preventDefault();
    focusables[0].focus();
  }
}
