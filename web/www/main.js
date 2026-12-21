// LoomTrak browser shell: feeds keyboard, mouse and audio callbacks to the
// WebAssembly build and paints its frames onto a canvas.
import init, { WebTracker } from "./loomtrak_web.js";

const canvas = document.getElementById("screen");
const ctx2d = canvas.getContext("2d", { alpha: false });
const power = document.getElementById("power");
const powerHint = document.getElementById("powerhint");
const statusEl = document.getElementById("status");
const crtBtn = document.getElementById("crt");
const skinBtn = document.getElementById("skin");
const playBtn = document.getElementById("play");
const playLed = document.getElementById("playled");
const fileInput = document.getElementById("file");
const fullBtn = document.getElementById("full");
const caseEl = document.getElementById("case");

let wasm = null;
let tracker = null;
let audioCtx = null;
let image = null;
let slowFrames = 0;
let forceSmall = false;
let lastStatus = "";
let lastSkin = "";

function setStatus(text) {
  if (text !== lastStatus) {
    statusEl.textContent = text;
    lastStatus = text;
  }
}

async function boot() {
  try {
    wasm = await init();
    setStatus("ready: press POWER ON");
  } catch (err) {
    console.error(err);
    powerHint.textContent = "this browser could not load the tracker (WebAssembly failed)";
    setStatus("load failed");
  }
}

function startAudio() {
  const AC = window.AudioContext || window.webkitAudioContext;
  audioCtx = new AC({ latencyHint: "interactive" });
  const node = audioCtx.createScriptProcessor(2048, 0, 2);
  node.onaudioprocess = (e) => {
    const out = e.outputBuffer;
    if (!tracker) return;
    tracker.audio(out.getChannelData(0), out.getChannelData(1));
  };
  node.connect(audioCtx.destination);
  audioCtx.resume();
  return audioCtx.sampleRate;
}

power.addEventListener("click", () => {
  if (!wasm || tracker) return;
  let rate = 48000;
  try {
    rate = startAudio();
  } catch (err) {
    console.error(err);
    powerHint.textContent = "no audio device: running silent";
  }
  tracker = new WebTracker(rate);
  try {
    const saved = localStorage.getItem("loomtrak.skin");
    if (saved) tracker.set_skin(saved);
  } catch (_) {}
  power.remove();
  canvas.focus();
  updateButtons();
  requestAnimationFrame(loop);
});

// Output scale: render the CRT at 2x when the canvas is shown large enough
// for it to matter, and drop back to 1x if frames get slow.
function wantedFactor() {
  if (forceSmall) return 1;
  const px = canvas.clientWidth * (window.devicePixelRatio || 1);
  return px >= 1400 ? 2 : 1;
}

function loop(now) {
  const factor = wantedFactor();
  const t0 = performance.now();
  tracker.frame(factor);
  const w = tracker.width();
  const h = tracker.height();
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
    image = null;
  }
  const bytes = new Uint8ClampedArray(wasm.memory.buffer, tracker.pixels_ptr(), w * h * 4);
  if (!image || image.width !== w || image.height !== h) image = new ImageData(w, h);
  image.data.set(bytes);
  ctx2d.putImageData(image, 0, 0);
  const spent = performance.now() - t0;
  if (factor === 2) {
    slowFrames = spent > 24 ? slowFrames + 1 : Math.max(0, slowFrames - 1);
    if (slowFrames > 30) forceSmall = true;
  }
  canvas.classList.toggle("flat", !tracker.crt_enabled());
  updateButtons();
  requestAnimationFrame(loop);
}

function updateButtons() {
  if (!tracker) return;
  const playing = tracker.is_playing();
  playLed.classList.toggle("on", playing);
  crtBtn.textContent = "CRT: " + tracker.crt_label();
  const skinKey = tracker.skin_key();
  if (skinKey !== lastSkin) {
    lastSkin = skinKey;
    skinBtn.textContent = "SKIN: " + tracker.skin_label().toUpperCase();
    try {
      localStorage.setItem("loomtrak.skin", skinKey);
    } catch (_) {}
  }
  setStatus(playing ? "playing" : "stopped");
}

// ---- keyboard ---------------------------------------------------------------

function keyboardTarget(e) {
  if (!tracker) return false;
  const t = e.target;
  return t === canvas || t === document.body || t === document.documentElement;
}

window.addEventListener("keydown", (e) => {
  if (!keyboardTarget(e)) return;
  if (tracker.key_down(e.code, e.repeat)) e.preventDefault();
});
window.addEventListener("keyup", (e) => {
  if (!tracker) return;
  tracker.key_up(e.code);
});
window.addEventListener("blur", () => tracker && tracker.release_all());
document.addEventListener("visibilitychange", () => {
  if (document.hidden && tracker) tracker.release_all();
});

// ---- mouse ------------------------------------------------------------------

function pointerPos(e) {
  const r = canvas.getBoundingClientRect();
  tracker.pointer_move(e.clientX - r.left, e.clientY - r.top, r.width, r.height);
}

canvas.addEventListener("pointermove", (e) => tracker && pointerPos(e));
canvas.addEventListener("pointerdown", (e) => {
  if (!tracker) return;
  canvas.focus();
  canvas.setPointerCapture(e.pointerId);
  pointerPos(e);
  tracker.pointer_button(e.button, true);
  e.preventDefault();
});
canvas.addEventListener("pointerup", (e) => {
  if (!tracker) return;
  pointerPos(e);
  tracker.pointer_button(e.button, false);
});
canvas.addEventListener("contextmenu", (e) => e.preventDefault());
canvas.addEventListener(
  "wheel",
  (e) => {
    if (!tracker) return;
    pointerPos(e);
    tracker.wheel(e.deltaX, e.deltaY);
    e.preventDefault();
  },
  { passive: false }
);

// ---- buttons, files ---------------------------------------------------------

crtBtn.addEventListener("click", () => {
  if (!tracker) return;
  tracker.cycle_crt();
  updateButtons();
  canvas.focus();
});

skinBtn.addEventListener("click", () => {
  if (!tracker) return;
  tracker.cycle_skin();
  updateButtons();
  canvas.focus();
});

playBtn.addEventListener("click", () => {
  if (!tracker) return;
  tracker.key_down(tracker.is_playing() ? "F8" : "F5", false);
  tracker.key_up("F8");
  tracker.key_up("F5");
  canvas.focus();
});

fullBtn.addEventListener("click", () => {
  const el = canvas.parentElement;
  if (document.fullscreenElement) document.exitFullscreen();
  else if (el.requestFullscreen) el.requestFullscreen().catch(() => {});
  canvas.focus();
});

async function loadFile(file) {
  if (!file || !tracker) return;
  const data = new Uint8Array(await file.arrayBuffer());
  tracker.load_module(file.name, data);
  canvas.focus();
}

fileInput.addEventListener("change", () => {
  loadFile(fileInput.files[0]);
  fileInput.value = "";
});

caseEl.addEventListener("dragover", (e) => {
  e.preventDefault();
  caseEl.classList.add("drop");
});
caseEl.addEventListener("dragleave", () => caseEl.classList.remove("drop"));
caseEl.addEventListener("drop", (e) => {
  e.preventDefault();
  caseEl.classList.remove("drop");
  loadFile(e.dataTransfer.files[0]);
});

boot();
