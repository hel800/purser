import { describe, expect, it } from "vitest";
import { comboFromEvent, keyToken, type ComboKeys } from "./shortcuts";

const press = (key: string, code: string, keyCode: number, mods: Partial<ComboKeys> = {}): ComboKeys => ({
  key,
  code,
  keyCode,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

describe("keyToken", () => {
  it("reads letters and digits by their virtual key", () => {
    expect(keyToken(press("n", "KeyN", 78))).toBe("n");
    expect(keyToken(press("7", "Digit7", 55))).toBe("7");
  });

  it("follows the layout, not the key position (#113)", () => {
    // German QWERTZ: the key labelled Z sits where a US keyboard has Y
    expect(keyToken(press("z", "KeyY", 90))).toBe("z");
    expect(keyToken(press("y", "KeyZ", 89))).toBe("y");
    // French AZERTY: A sits on the US Q position, digits need Shift
    expect(keyToken(press("a", "KeyQ", 65))).toBe("a");
    expect(keyToken(press("&", "Digit1", 49))).toBe("1");
  });

  it("ignores what AltGr (Ctrl+Alt) makes of the key", () => {
    expect(keyToken(press("@", "KeyQ", 81))).toBe("q");
    expect(keyToken(press("€", "KeyE", 69))).toBe("e");
  });

  it("reads F1–F24 and the navigation and editing keys by position", () => {
    expect(keyToken(press("F1", "F1", 112))).toBe("f1");
    expect(keyToken(press("F24", "F24", 135))).toBe("f24");
    expect(keyToken(press(" ", "Space", 32))).toBe("space");
    expect(keyToken(press("ArrowLeft", "ArrowLeft", 37))).toBe("left");
    expect(keyToken(press("PageDown", "PageDown", 34))).toBe("pagedown");
  });

  it("takes layout-specific punctuation keys by virtual key on Windows", () => {
    // German: ö is VK_OEM_3 (US `), + is VK_OEM_PLUS (US =), ü is VK_OEM_1 (US ;)
    expect(keyToken(press("ö", "Semicolon", 192), true)).toBe("backquote");
    expect(keyToken(press("+", "BracketRight", 187), true)).toBe("equal");
    expect(keyToken(press("~", "BracketRight", 187), true)).toBe("equal"); // AltGr
    expect(keyToken(press("ü", "BracketLeft", 186), true)).toBe("semicolon");
    expect(keyToken(press("ä", "Quote", 222), true)).toBe("quote");
    expect(keyToken(press(";", "Semicolon", 186), true)).toBe("semicolon");
  });

  it("takes a punctuation key elsewhere only when it types its US character", () => {
    expect(keyToken(press(";", "Semicolon", 186), false)).toBe("semicolon");
    expect(keyToken(press("+", "BracketRight", 187), false)).toBeNull();
    expect(keyToken(press("ö", "Semicolon", 192), false)).toBeNull();
  });

  it("rejects keys the backend can't register", () => {
    expect(keyToken(press("F25", "F25", 0))).toBeNull();
    expect(keyToken(press("1", "Numpad1", 97))).toBeNull();
    expect(keyToken(press("<", "IntlBackslash", 226), true)).toBeNull();
    expect(keyToken(press("Process", "KeyA", 229), true)).toBeNull(); // IME composing
  });
});

describe("comboFromEvent", () => {
  it("waits while only modifiers are down", () => {
    expect(comboFromEvent(press("Control", "ControlLeft", 17, { ctrlKey: true }))).toEqual({});
    expect(comboFromEvent(press("Shift", "ShiftLeft", 16, { shiftKey: true }))).toEqual({});
    expect(comboFromEvent(press("AltGraph", "AltRight", 18, { ctrlKey: true, altKey: true }))).toEqual({});
  });

  it("joins the modifiers in a fixed order with the key", () => {
    const all = { ctrlKey: true, altKey: true, shiftKey: true, metaKey: true };
    expect(comboFromEvent(press("N", "KeyN", 78, all))).toEqual({ combo: "ctrl+alt+shift+super+n" });
    expect(comboFromEvent(press("F5", "F5", 116, { altKey: true }))).toEqual({ combo: "alt+f5" });
  });

  it("records Ctrl+Alt+Z on a German keyboard as Z (#113)", () => {
    const ctrlAlt = { ctrlKey: true, altKey: true };
    expect(comboFromEvent(press("z", "KeyY", 90, ctrlAlt))).toEqual({ combo: "ctrl+alt+z" });
    expect(comboFromEvent(press("ö", "Semicolon", 192, ctrlAlt), true)).toEqual({ combo: "ctrl+alt+backquote" });
    expect(comboFromEvent(press("~", "BracketRight", 187, ctrlAlt), true)).toEqual({ combo: "ctrl+alt+equal" });
  });

  it("needs a modifier", () => {
    expect(comboFromEvent(press("n", "KeyN", 78)).reason).toMatch(/modifier/);
  });

  it("explains an unsupported key", () => {
    expect(comboFromEvent(press("<", "IntlBackslash", 226, { ctrlKey: true }), true).reason).toMatch(/Unsupported key/);
  });
});
