/** The modifier and key fields of a keyboard event that a combo is built from. */
export type ComboKeys = Pick<
  KeyboardEvent,
  "key" | "code" | "keyCode" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey"
>;

// keys that sit in the same place and mean the same on every layout
const NAMED_KEYS: Record<string, string> = {
  Space: "space",
  Enter: "enter",
  Tab: "tab",
  Backspace: "backspace",
  Delete: "delete",
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  Home: "home",
  End: "end",
  PageUp: "pageup",
  PageDown: "pagedown",
};

// The punctuation keys by virtual key: the backend's token and the character
// the key carries on a US layout. Which character it carries elsewhere is up
// to the layout: 192 is ` on a US keyboard and ö on a German one.
const PUNCTUATION_KEYS: Record<number, [token: string, usChar: string]> = {
  186: ["semicolon", ";"],
  187: ["equal", "="],
  188: ["comma", ","],
  189: ["minus", "-"],
  190: ["period", "."],
  191: ["slash", "/"],
  192: ["backquote", "`"],
  219: ["bracketleft", "["],
  220: ["backslash", "\\"],
  221: ["bracketright", "]"],
  222: ["quote", "'"],
};

const isWindows = () => typeof navigator !== "undefined" && /Windows/.test(navigator.userAgent);

/**
 * Combo token for a non-modifier key, or null for keys the backend cannot
 * register.
 *
 * Letters, digits and punctuation go by the virtual key (`keyCode`), not the
 * physical position (`code`): the OS registers a hotkey by virtual key, which
 * follows the active layout. Recording the position stored the US letter of
 * that position, so on a German keyboard pressing Z saved (and later fired
 * on) Y. `key` is no alternative, because Ctrl+Alt is AltGr there and turns
 * Q into "@" and + into "~".
 *
 * A punctuation key is registered by virtual key on Windows only; elsewhere
 * by the character it carries on a US layout, so there it is only taken when
 * it types that character.
 */
export function keyToken(e: Pick<ComboKeys, "key" | "code" | "keyCode">, windows = isWindows()): string | null {
  if (/^F([1-9]|1\d|2[0-4])$/.test(e.code)) return e.code.toLowerCase();
  const named = NAMED_KEYS[e.code];
  if (named) return named;
  // the numpad has virtual keys of its own (96–111) and stays unsupported
  if (e.code.startsWith("Numpad")) return null;
  const vk = e.keyCode;
  if (vk >= 65 && vk <= 90) return String.fromCharCode(vk).toLowerCase();
  if (vk >= 48 && vk <= 57) return String.fromCharCode(vk);
  const punctuation = PUNCTUATION_KEYS[vk];
  if (punctuation && (windows || e.key === punctuation[1])) return punctuation[0];
  return null;
}

/** The pressed combo ("ctrl+alt+n"), a reason it can't be used, or neither
 *  while only modifiers are down. */
export function comboFromEvent(e: ComboKeys, windows = isWindows()): { combo?: string; reason?: string } {
  if (["Control", "Alt", "Shift", "Meta", "AltGraph"].includes(e.key)) return {}; // wait for the main key
  const mods = [
    e.ctrlKey && "ctrl",
    e.altKey && "alt",
    e.shiftKey && "shift",
    e.metaKey && "super",
  ].filter(Boolean) as string[];
  if (mods.length === 0) {
    return { reason: "Hold down a modifier (Ctrl, Alt, Shift or Win) with a key." };
  }
  const token = keyToken(e, windows);
  if (!token) return { reason: "Unsupported key — try a letter, number, punctuation or F-key." };
  return { combo: [...mods, token].join("+") };
}
