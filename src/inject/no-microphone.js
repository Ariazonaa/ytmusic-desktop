// Keeps every page and frame from recording. On Windows YouTube Music has the
// microphone permission while a sound device is chosen, as it sees the devices
// only with it (`audio_output.rs`), and a frame of the page shares that
// permission. So the backend runs this in all frames, before their own
// scripts; on the top page alone, an empty frame would hand out a fresh,
// working `getUserMedia`. YouTube Music needs none of this.
(() => {
  const refusal = () => new DOMException("The microphone is not available", "NotAllowedError");
  const lock = (target, name, descriptor) => {
    if (target && name in target) Object.defineProperty(target, name, { ...descriptor, configurable: false });
  };
  const refuse = { value: () => Promise.reject(refusal()), writable: false };
  lock(window.MediaDevices?.prototype, "getUserMedia", refuse);
  // The older functions report through callbacks.
  const refuseByCallback = { value: (_constraints, _success, failure) => void failure?.(refusal()), writable: false };
  for (const legacy of ["getUserMedia", "webkitGetUserMedia"]) {
    lock(window.Navigator?.prototype, legacy, refuseByCallback);
  }
  // <usermedia> hands out a stream after a click on it.
  lock(window.HTMLUserMediaElement?.prototype, "stream", { get: () => null });
  // Speech recognition listens with the same permission.
  const refuseStart = {
    value: () => {
      throw refusal();
    },
    writable: false,
  };
  for (const name of ["SpeechRecognition", "webkitSpeechRecognition"]) lock(window[name]?.prototype, "start", refuseStart);
})();
