import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";

export interface Settings {
  apiKey: string;
  proxy: string;
  hotkey: string;
  insertMode: "type" | "paste";
  autoInsert: boolean;
  fixTerms: boolean;
  tidy: boolean;
  vocabulary: string;
  mic: string;
  theme: "system" | "dark" | "light";
  provider: "gemini" | "openai";
  geminiModel: string;
  openaiBaseUrl: string;
  openaiKey: string;
  openaiModel: string;
  thinking: string;
  autostart: boolean;
  onboarded: boolean;
}

export interface Status {
  phase: "idle" | "recording" | "processing" | "done" | "error";
  message: string;
  committed: string;
  interim: string;
  raw: string;
  text: string;
  pinned: boolean;
}

export interface HistoryItem {
  id: number;
  raw: string;
  text: string;
  source: string;
}

export interface Snapshot {
  settings: Settings;
  status: Status;
  history: HistoryItem[];
  platform: "windows" | "linux" | "web";
  hotkeyError: string;
}

export const isDesktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function call<T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return isDesktop ? tauriInvoke<T>(cmd, args) : (demoCall(cmd, args) as Promise<T>);
}

export function on<T>(event: string, handler: (payload: T) => void): () => void {
  if (isDesktop) {
    const off = tauriListen<T>(event, (e) => handler(e.payload));
    return () => void off.then((f) => f());
  }
  const listener = (e: Event) => handler((e as CustomEvent).detail);
  window.addEventListener("demo:" + event, listener);
  return () => window.removeEventListener("demo:" + event, listener);
}

/** Files dragged onto the window (desktop only). */
export function onFileDrop(handler: (path: string) => void, hover: (over: boolean) => void): () => void {
  if (!isDesktop) return () => {};
  const off = getCurrentWebview().onDragDropEvent((e) => {
    const p = e.payload;
    hover(p.type === "enter" || p.type === "over");
    if (p.type === "drop" && p.paths[0]) handler(p.paths[0]);
  });
  return () => void off.then((f) => f());
}

export const openLink = (url: string) => {
  if (isDesktop) void call("open_link", { url });
  else window.open(url, "_blank", "noopener");
};

/* ------------------------------------------------------------------ */
/* Browser preview: a harmless simulation so the UI can be explored.   */

const DEMO_KEY = "vagoo-demo";
const demoDefaults: Settings = {
  apiKey: "", proxy: "", hotkey: "Ctrl+Alt+Space", insertMode: "paste", autoInsert: true,
  fixTerms: true, tidy: false, vocabulary: "", mic: "", theme: "system", provider: "gemini",
  geminiModel: "gemini-3.5-flash-lite", openaiBaseUrl: "http://localhost:20128/v1",
  openaiKey: "", openaiModel: "", thinking: "default", autostart: false, onboarded: false,
};
const demoRaw = "سلام، اِ من امروز می‌خوام می‌خوام پروژه رو روی گیت هاب دیپلوی کنم و یه پول ریکوئست باز کنم.";
const demoClean = "سلام، من امروز می‌خوام پروژه رو روی GitHub، deploy کنم و یه pull request باز کنم.";

let demoStatus: Status = { phase: "idle", message: "", committed: "", interim: "", raw: "", text: "", pinned: false };
let demoHistory: HistoryItem[] = [];
let demoTimers: number[] = [];

const emit = (event: string, detail: unknown) => window.dispatchEvent(new CustomEvent("demo:" + event, { detail }));
const setDemo = (patch: Partial<Status>) => {
  demoStatus = { ...demoStatus, ...patch };
  emit("status", demoStatus);
};

function demoSettings(): Settings {
  try {
    return { ...demoDefaults, ...JSON.parse(localStorage.getItem(DEMO_KEY) || "{}") };
  } catch {
    return demoDefaults;
  }
}

function stopTimers() {
  demoTimers.forEach((t) => clearInterval(t));
  demoTimers = [];
}

async function demoCall(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "snapshot":
      return { settings: demoSettings(), status: demoStatus, history: demoHistory, platform: "web", hotkeyError: "" };
    case "save_settings": {
      const s = args?.settings as Settings;
      try {
        localStorage.setItem(DEMO_KEY, JSON.stringify({ ...s, apiKey: "", openaiKey: "" }));
      } catch {
        /* storage may be unavailable */
      }
      emit("settings", s);
      return "";
    }
    case "toggle_recording": {
      if (demoStatus.phase === "recording") {
        stopTimers();
        setDemo({ phase: "processing", message: "در حال تمیزکاری متن…" });
        demoTimers.push(window.setTimeout(() => {
          demoHistory = [{ id: Date.now(), raw: demoRaw, text: demoClean, source: "mic" }, ...demoHistory];
          emit("history", null);
          setDemo({ phase: "done", message: "آماده شد (نمایشی)", committed: "", interim: "", raw: demoRaw, text: demoClean });
        }, 900));
      } else {
        const words = demoRaw.split(" ");
        let i = 0;
        setDemo({ phase: "recording", message: "در حال شنیدن… (نمایشی)", committed: "", interim: "", raw: "", text: "" });
        demoTimers.push(window.setInterval(() => emit("level", Math.random() * 0.2), 100));
        demoTimers.push(window.setInterval(() => {
          if (i < words.length) setDemo({ interim: words.slice(0, ++i).join(" ") });
        }, 250));
      }
      return;
    }
    case "cancel_recording":
    case "close_pill":
      stopTimers();
      setDemo({ phase: "idle", message: "", pinned: false });
      return;
    case "set_pinned":
      setDemo({ pinned: Boolean(args?.pinned) });
      return;
    case "copy_text":
      await navigator.clipboard?.writeText(String(args?.text)).catch(() => {});
      return;
    case "clear_history":
      demoHistory = [];
      emit("history", null);
      return;
    case "reclean":
      return demoClean;
    case "list_mics":
      return [];
    case "keyboard_ready":
      return true;
    case "list_models":
      return ["gemini-3.5-flash-lite", "gemini-3.6-flash", "gemini-helium"];
    case "pick_audio_file":
    case "transcribe_path":
      throw "تبدیل فایل فقط در نسخه‌ی دسکتاپ انجام می‌شود.";
    default:
      return;
  }
}
