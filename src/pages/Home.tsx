import { useEffect, useState } from "react";
import { call, onFileDrop, type Settings, type Snapshot } from "../lib/api";
import { cn } from "../utils/cn";
import { Button, Card, Icon, Toggle } from "../components/ui";

export function Home({ snap, update }: { snap: Snapshot; update: (p: Partial<Settings>, now?: boolean) => void }) {
  const { status, settings, history } = snap;
  const recording = status.phase === "recording";
  const busy = status.phase === "processing";
  const latest = history[0];
  const [view, setView] = useState<"text" | "raw">("text");
  const [custom, setCustom] = useState<string | null>(null);
  const [cleaning, setCleaning] = useState(false);
  const [note, setNote] = useState("");
  const [over, setOver] = useState(false);

  useEffect(() => {
    setView("text");
    setCustom(null);
    setNote("");
  }, [latest?.id]);
  useEffect(() => onFileDrop((path) => void call("transcribe_path", { path }), setOver), []);

  const flash = (m: string) => {
    setNote(m);
    setTimeout(() => setNote(""), 4000);
  };
  const final = custom ?? latest?.text ?? "";
  const shown = view === "raw" ? latest?.raw ?? "" : final;
  const live = [status.committed, status.interim].filter(Boolean).join(" ");

  const reclean = async (fixTerms: boolean, tidy: boolean) => {
    if (!latest) return;
    setCleaning(true);
    try {
      setCustom(await call<string>("reclean", { text: latest.raw, fixTerms, tidy }));
      setView("text");
    } catch (e) {
      flash(String(e));
    }
    setCleaning(false);
  };

  return (
    <div className="space-y-4">
      <Card className="text-center">
        <button
          type="button"
          disabled={busy}
          onClick={() => void call("toggle_recording")}
          aria-label={recording ? "توقف ضبط" : "شروع ضبط"}
          className={cn("mx-auto grid size-24 place-items-center rounded-full text-white shadow-lg transition hover:scale-105 disabled:opacity-60", recording ? "bg-rose-600 ring-8 ring-rose-500/20" : "bg-emerald-600 ring-8 ring-emerald-500/15")}
        >
          {busy ? <span className="size-8 animate-spin rounded-full border-4 border-white border-t-transparent" /> : <Icon name={recording ? "stop" : "mic"} className="size-10" />}
        </button>
        <div className={cn("text-sm", status.phase === "error" && "text-rose-600 dark:text-rose-400")} role="status">
          {status.phase === "idle" ? (
            <>برای ضبط دکمه را بزنید، یا از هر جای سیستم: <kbd dir="ltr" className="inline-block rounded-md border border-zinc-300 px-2 font-mono text-xs dark:border-zinc-700">{settings.hotkey}</kbd></>
          ) : status.message}
        </div>
        {(recording || busy) && live && <p dir="auto" className="selectable max-h-40 overflow-auto text-lg leading-9">{live}</p>}
      </Card>

      <Card>
        <div className="grid gap-4 sm:grid-cols-2">
          <Toggle checked={settings.fixTerms} onChange={(fixTerms) => update({ fixTerms }, true)} label="اصلاح اصطلاحات انگلیسی" hint="«گیت‌هاب» ← GitHub" />
          <Toggle checked={settings.tidy} onChange={(tidy) => update({ tidy }, true)} label="مرتب‌سازی متن" hint="حذف تپق، تکرار و حرف اضافه" />
        </div>
      </Card>

      {latest && (
        <Card>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex rounded-xl bg-zinc-100 p-1 text-sm dark:bg-zinc-800">
              {(["text", "raw"] as const).map((v) => (
                <button key={v} type="button" onClick={() => setView(v)} className={cn("rounded-lg px-3 py-1", view === v && "bg-white font-bold shadow dark:bg-zinc-600")}>
                  {v === "text" ? "متن نهایی" : "متن خام"}
                </button>
              ))}
            </div>
            <div className="flex flex-wrap gap-2">
              {view === "text" && final !== latest.raw && (
                <Button onClick={() => { setView("raw"); void call("copy_text", { text: latest.raw }); flash("متن خام برگشت و کپی شد."); }}>
                  <Icon name="undo" className="size-4" /> بازگشت به متن خام
                </Button>
              )}
              <Button variant="primary" onClick={() => { void call("copy_text", { text: shown }); flash("کپی شد."); }}>
                <Icon name="copy" className="size-4" /> کپی
              </Button>
            </div>
          </div>
          <p dir="auto" className="selectable max-h-72 overflow-auto whitespace-pre-wrap text-base leading-8">{shown}</p>
          <div className="flex flex-wrap items-center gap-2 border-t border-zinc-200 pt-3 dark:border-zinc-800">
            <span className="text-xs text-zinc-500">تمیزکاری دوباره:</span>
            <Button variant="ghost" disabled={cleaning} onClick={() => reclean(true, false)}>اصلاح اصطلاحات</Button>
            <Button variant="ghost" disabled={cleaning} onClick={() => reclean(false, true)}>مرتب‌سازی</Button>
            <Button variant="ghost" disabled={cleaning} onClick={() => reclean(true, true)}><Icon name="sparkle" className="size-4" />هر دو</Button>
            {cleaning && <span className="text-xs">در حال انجام…</span>}
          </div>
        </Card>
      )}

      <button
        type="button"
        disabled={busy || recording}
        onClick={() => call("pick_audio_file").catch((e) => flash(String(e)))}
        className={cn("flex w-full flex-col items-center gap-2 rounded-2xl border-2 border-dashed p-6 text-sm transition disabled:opacity-50", over ? "border-emerald-500 bg-emerald-500/10" : "border-zinc-300 hover:border-emerald-500 dark:border-zinc-700")}
      >
        <Icon name="file" className="size-7" />
        <span className="font-medium">تبدیل فایل صوتی به متن</span>
        <span className="text-xs text-zinc-500">کلیک کنید یا فایل را اینجا رها کنید — MP3, WAV, M4A, OGG, FLAC…</span>
      </button>
      {note && <div role="status" className="fixed bottom-4 left-1/2 z-40 -translate-x-1/2 rounded-xl bg-zinc-800 px-4 py-2 text-sm text-white shadow-lg dark:bg-zinc-100 dark:text-zinc-900">{note}</div>}
    </div>
  );
}
