import { useEffect, useRef, useState, type ReactNode } from "react";
import { cn } from "../utils/cn";

export function Icon({ name, className }: { name: keyof typeof paths; className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" className={cn("size-5 shrink-0", className)} aria-hidden>
      <path d={paths[name]} />
    </svg>
  );
}

const paths = {
  mic: "M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM5 11v1a7 7 0 0 0 14 0v-1M12 19v3",
  stop: "M7 7h10v10H7z",
  home: "M4 11l8-7 8 7M6 10v10h12V10",
  history: "M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2",
  settings: "M4 7h10M18 7h2M4 17h2M10 17h10M16 5v4M8 15v4",
  info: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 11v5M12 8h.01",
  copy: "M9 9h11v11H9zM5 15H4V4h11v1",
  file: "M14 3H6v18h12V7l-4-4ZM14 3v4h4",
  pin: "M9 4h6l-1 6 3 3H7l3-3-1-6ZM12 13v7",
  close: "M6 6l12 12M18 6L6 18",
  check: "M5 12l5 5 9-10",
  chevron: "M6 9l6 6 6-6",
  undo: "M9 7L4 12l5 5M4 12h11a5 5 0 0 1 0 10",
  sparkle: "M12 3l2 6 6 2-6 2-2 6-2-6-6-2 6-2 2-6Z",
} as const;

export function Button({ children, onClick, variant = "soft", disabled, className, title }: {
  children: ReactNode; onClick?: () => void; variant?: "primary" | "soft" | "ghost"; disabled?: boolean; className?: string; title?: string;
}) {
  return (
    <button
      type="button"
      title={title}
      disabled={disabled}
      onClick={onClick}
      className={cn(
        "inline-flex items-center justify-center gap-2 rounded-xl px-3.5 py-2 text-sm font-medium transition disabled:opacity-40 focus-visible:outline-2 focus-visible:outline-emerald-500",
        variant === "primary" && "bg-emerald-600 text-white hover:bg-emerald-700",
        variant === "soft" && "bg-zinc-100 text-zinc-800 hover:bg-zinc-200 dark:bg-zinc-800 dark:text-zinc-100 dark:hover:bg-zinc-700",
        variant === "ghost" && "text-zinc-600 hover:bg-zinc-100 dark:text-zinc-300 dark:hover:bg-zinc-800",
        className,
      )}
    >
      {children}
    </button>
  );
}

export function Card({ title, hint, children, className }: { title?: string; hint?: string; children: ReactNode; className?: string }) {
  return (
    <section className={cn("rounded-2xl border border-zinc-200 bg-white p-5 dark:border-zinc-800 dark:bg-zinc-900", className)}>
      {title && <h2 className="font-bold">{title}</h2>}
      {hint && <p className="mt-1 text-xs leading-6 text-zinc-500 dark:text-zinc-400">{hint}</p>}
      <div className={cn(title && "mt-4", "space-y-4")}>{children}</div>
    </section>
  );
}

export function Toggle({ checked, onChange, label, hint }: { checked: boolean; onChange: (v: boolean) => void; label: string; hint?: string }) {
  return (
    <button type="button" role="switch" aria-checked={checked} onClick={() => onChange(!checked)} className="flex w-full items-center justify-between gap-4 text-start">
      <span>
        <span className="block text-sm font-medium">{label}</span>
        {hint && <span className="block text-xs leading-6 text-zinc-500 dark:text-zinc-400">{hint}</span>}
      </span>
      <span className={cn("relative h-6 w-11 shrink-0 rounded-full transition", checked ? "bg-emerald-600" : "bg-zinc-300 dark:bg-zinc-700")}>
        <span className={cn("absolute top-0.5 size-5 rounded-full bg-white shadow transition-all", checked ? "start-[22px]" : "start-0.5")} />
      </span>
    </button>
  );
}

export function Field({ label, children, hint }: { label: string; children: ReactNode; hint?: ReactNode }) {
  return (
    <div>
      <div className="mb-1.5 text-sm font-medium">{label}</div>
      {children}
      {hint && <div className="mt-1.5 text-xs leading-6 text-zinc-500 dark:text-zinc-400">{hint}</div>}
    </div>
  );
}

export const inputClass =
  "selectable w-full rounded-xl border border-zinc-300 bg-white px-3 py-2 text-sm text-zinc-900 outline-none placeholder:text-zinc-400 focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100";

export function SecretInput({ value, onChange, placeholder }: { value: string; onChange: (v: string) => void; placeholder?: string }) {
  const [show, setShow] = useState(false);
  return (
    <div className="flex gap-2">
      <input dir="ltr" type={show ? "text" : "password"} autoComplete="off" spellCheck={false} value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} className={inputClass} />
      <Button onClick={() => setShow(!show)}>{show ? "پنهان" : "نمایش"}</Button>
    </div>
  );
}

/** Custom dropdown: native popups follow the OS theme and can be unreadable in dark mode. */
export function Select({ value, options, onChange, ltr }: {
  value: string; options: { value: string; label: string }[]; onChange: (v: string) => void; ltr?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !root.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", close);
    document.addEventListener("keydown", close);
    return () => {
      document.removeEventListener("pointerdown", close);
      document.removeEventListener("keydown", close);
    };
  }, [open]);
  const current = options.find((o) => o.value === value)?.label ?? value;
  return (
    <div ref={root} className="relative">
      <button type="button" aria-haspopup="listbox" aria-expanded={open} onClick={() => setOpen(!open)} className={cn(inputClass, "flex items-center justify-between gap-2")}>
        <span dir={ltr ? "ltr" : "rtl"} className="truncate">{current}</span>
        <Icon name="chevron" className="size-4" />
      </button>
      {open && (
        <ul role="listbox" className="absolute inset-x-0 z-30 mt-1 max-h-60 overflow-auto rounded-xl border border-zinc-200 bg-white p-1 text-zinc-900 shadow-xl dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100">
          {options.map((o) => (
            <li key={o.value}>
              <button
                type="button"
                role="option"
                aria-selected={o.value === value}
                dir={ltr ? "ltr" : "rtl"}
                onClick={() => {
                  onChange(o.value);
                  setOpen(false);
                }}
                className={cn("block w-full truncate rounded-lg px-3 py-2 text-start text-sm hover:bg-zinc-100 dark:hover:bg-zinc-700", o.value === value && "bg-emerald-50 text-emerald-800 dark:bg-emerald-900/50 dark:text-emerald-200")}
              >
                {o.label}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

const keyName = (code: string) => {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^F\d{1,2}$/.test(code)) return code;
  if (["Space", "Insert", "Home", "End", "PageUp", "PageDown", "Pause"].includes(code)) return code;
  if (code === "Backquote") return "`";
  return null;
};

// Shortcuts that would fight with pasting, editing or switching the keyboard language.
const RESERVED = new Set([
  "Ctrl+A", "Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+Z", "Ctrl+Shift+V", "Ctrl+Insert", "Shift+Insert",
  "Super+Space", "Shift+Super+Space", "Alt+Space",
]);

export function HotkeyInput({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const [listening, setListening] = useState(false);
  const [rejected, setRejected] = useState("");
  return (
    <>
    <button
      type="button"
      dir="ltr"
      onClick={() => {
        setRejected("");
        setListening(true);
      }}
      onBlur={() => setListening(false)}
      onKeyDown={(e) => {
        if (!listening) return;
        e.preventDefault();
        if (e.key === "Escape") return setListening(false);
        const key = keyName(e.code);
        const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
        // A bare letter would hijack normal typing.
        if (key && (mods.some((m) => m !== "Shift") || /^F\d/.test(key) || key === "Pause")) {
          const combo = [...mods, key].join("+");
          if (RESERVED.has(combo)) return setRejected(combo);
          onChange(combo);
          setRejected("");
          setListening(false);
        }
      }}
      className={cn(inputClass, "text-center font-mono", listening && "border-emerald-500 ring-2 ring-emerald-500/30")}
    >
      {listening ? "کلیدهای ترکیبی را بزنید… (Esc برای لغو)" : value}
    </button>
    {rejected && (
      <p role="alert" className="mt-1.5 text-xs leading-6 text-amber-700 dark:text-amber-400">
        <span dir="ltr">{rejected}</span> برای کپی/چسباندن یا تغییر زبان کیبورد استفاده می‌شود؛ ترکیب دیگری بزنید.
      </p>
    )}
    </>
  );
}
