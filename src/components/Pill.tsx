import { useEffect, useRef, useState, type PointerEvent } from "react";
import { call, on, type Status } from "../lib/api";
import { cn } from "../utils/cn";
import { Icon } from "./ui";

function Meter({ active }: { active: boolean }) {
  const [levels, setLevels] = useState<number[]>(Array(14).fill(0));
  useEffect(() => on<number>("level", (l) => setLevels((p) => [...p.slice(1), Math.min(1, Math.sqrt(l) * 2.4)])), []);
  return (
    <div className="flex h-6 items-center gap-[3px]" dir="ltr" aria-hidden>
      {levels.map((l, i) => (
        <span key={i} className={cn("w-[3px] rounded-full", active ? "bg-emerald-500" : "bg-zinc-400/50")} style={{ height: `${active ? 4 + l * 20 : 4}px` }} />
      ))}
    </div>
  );
}

export function Pill({ status }: { status: Status }) {
  const dragging = useRef(false);
  const frame = useRef(0);
  const [copied, setCopied] = useState(false);
  const recording = status.phase === "recording";
  const live = [status.committed, status.interim].filter(Boolean).join(" ");
  const warning = status.phase === "done" && !["درج شد", "آماده شد"].some((m) => status.message.startsWith(m));
  const body = status.phase === "done" ? status.text : recording && live ? live : status.message || "آماده‌ی ضبط";

  const down = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    dragging.current = true;
    e.currentTarget.setPointerCapture(e.pointerId);
    void call("pill_drag", { start: true });
  };
  const move = () => {
    if (!dragging.current || frame.current) return;
    frame.current = requestAnimationFrame(() => {
      frame.current = 0;
      void call("pill_drag", { start: false });
    });
  };

  const iconButton = "rounded-full p-1.5 text-zinc-500 hover:bg-zinc-200 dark:text-zinc-300 dark:hover:bg-zinc-700";

  return (
    <div
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={() => (dragging.current = false)}
      onPointerCancel={() => (dragging.current = false)}
      className="flex h-full cursor-move flex-col gap-1 rounded-3xl border border-zinc-300 bg-white px-3 py-2 text-zinc-900 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
    >
      <div className="flex items-center gap-2">
        <button
          type="button"
          aria-label={recording ? "توقف ضبط" : "شروع ضبط"}
          disabled={status.phase === "processing"}
          onClick={() => void call("toggle_recording")}
          className={cn("grid size-10 cursor-pointer place-items-center rounded-full text-white disabled:opacity-60", recording ? "bg-rose-600" : "bg-emerald-600")}
        >
          {status.phase === "processing" ? <span className="size-4 animate-spin rounded-full border-2 border-white border-t-transparent" /> : <Icon name={recording ? "stop" : "mic"} />}
        </button>
        <Meter active={recording} />
        <div className="ms-auto flex items-center gap-0.5">
          {status.phase === "done" && status.raw !== status.text && (
            <button
              type="button"
              onClick={() => {
                void call("copy_text", { text: status.raw });
                setCopied(true);
                setTimeout(() => setCopied(false), 1500);
              }}
              className="rounded-full bg-zinc-100 px-2 py-1 text-[11px] hover:bg-zinc-200 dark:bg-zinc-800 dark:hover:bg-zinc-700"
            >
              {copied ? "کپی شد" : "کپی متن خام"}
            </button>
          )}
          <button type="button" title={status.pinned ? "برداشتن سنجاق" : "سنجاق کردن"} aria-pressed={status.pinned} onClick={() => void call("set_pinned", { pinned: !status.pinned })} className={cn(iconButton, status.pinned && "bg-emerald-100 !text-emerald-700 dark:bg-emerald-900 dark:!text-emerald-300")}>
            <Icon name="pin" className="size-4" />
          </button>
          <button type="button" title={recording ? "لغو ضبط" : "بستن"} onClick={() => void call("close_pill")} className={iconButton}>
            <Icon name="close" className="size-4" />
          </button>
        </div>
      </div>
      <div className="flex min-h-0 flex-1 flex-col justify-end overflow-hidden">
        {warning && (
          <p className="line-clamp-2 text-[11px] leading-5 text-amber-700 dark:text-amber-400">{status.message}</p>
        )}
        <p dir="auto" className={cn("text-[13px] leading-6", status.phase === "error" ? "line-clamp-2 text-rose-600 dark:text-rose-400" : !recording && (warning ? "line-clamp-1" : "line-clamp-2"))}>
          {body}
        </p>
      </div>
    </div>
  );
}
