import { describe, expect, it, vi } from "vitest";
import script from "./no-microphone.js?raw";

/** A frame's window with the browser's ways to the microphone, all of which work until the script ran. */
function frame() {
  const real = vi.fn(() => Promise.resolve("a stream"));
  class MediaDevices {}
  class Navigator {}
  class HTMLUserMediaElement {}
  class SpeechRecognition {}
  Object.assign(MediaDevices.prototype, { getUserMedia: real });
  Object.assign(Navigator.prototype, { webkitGetUserMedia: real });
  Object.defineProperty(HTMLUserMediaElement.prototype, "stream", { get: real, configurable: true });
  Object.assign(SpeechRecognition.prototype, { start: real });
  const window = { MediaDevices, Navigator, HTMLUserMediaElement, webkitSpeechRecognition: SpeechRecognition };
  new Function("window", script)(window);
  return { real, window };
}

describe("no-microphone", () => {
  it("refuses every way to the microphone, also through the prototypes", async () => {
    const { real, window } = frame();
    const devices = new window.MediaDevices() as unknown as MediaDevices;
    await expect(devices.getUserMedia({ audio: true })).rejects.toMatchObject({ name: "NotAllowedError" });
    const failure = vi.fn();
    const legacy = (window.Navigator.prototype as unknown as { webkitGetUserMedia: (...args: unknown[]) => void }).webkitGetUserMedia;
    legacy.call({}, { audio: true }, vi.fn(), failure);
    expect(failure).toHaveBeenCalledWith(expect.objectContaining({ name: "NotAllowedError" }));
    expect((new window.HTMLUserMediaElement() as unknown as { stream: unknown }).stream).toBeNull();
    expect(() => (new window.webkitSpeechRecognition() as unknown as { start(): void }).start()).toThrow("not available");
    expect(real).not.toHaveBeenCalled();
  });

  it("cannot be taken back", () => {
    const { real, window } = frame();
    const redefine = (target: object, name: string) => () => Object.defineProperty(target, name, { value: real });
    expect(redefine(window.MediaDevices.prototype, "getUserMedia")).toThrow();
    expect(redefine(window.Navigator.prototype, "webkitGetUserMedia")).toThrow();
    expect(redefine(window.HTMLUserMediaElement.prototype, "stream")).toThrow();
    expect(redefine(window.webkitSpeechRecognition.prototype, "start")).toThrow();
  });

  it("does nothing where the browser has none of them", () => {
    expect(() => new Function("window", script)({})).not.toThrow();
  });
});
