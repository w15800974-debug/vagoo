import { useCallback, useEffect, useRef, useState } from "react";
import { call, on, type HistoryItem, type Settings, type Snapshot, type Status } from "./api";

export function useTheme(theme: Settings["theme"] | undefined) {
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const dark = theme === "dark" || (theme !== "light" && media.matches);
      document.documentElement.classList.toggle("dark", dark);
    };
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme]);
}

export function useBackend() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [warning, setWarning] = useState("");
  const pending = useRef<Settings | null>(null);
  const timer = useRef<number>(0);

  const refresh = useCallback(async () => {
    const next = await call<Snapshot>("snapshot");
    setSnap(pending.current ? { ...next, settings: pending.current } : next);
    if (next.hotkeyError) setWarning(next.hotkeyError);
  }, []);

  useEffect(() => {
    void refresh();
    const offStatus = on<Status>("status", (status) => setSnap((s) => s && { ...s, status }));
    const offHistory = on("history", () =>
      call<Snapshot>("snapshot").then((n) => setSnap((s) => s && { ...s, history: n.history as HistoryItem[] })),
    );
    const offSettings = on<Settings>("settings", (settings) => {
      if (!pending.current) setSnap((s) => s && { ...s, settings });
    });
    return () => {
      offStatus();
      offHistory();
      offSettings();
    };
  }, [refresh]);

  const flush = useCallback(async () => {
    const settings = pending.current;
    if (!settings) return;
    window.clearTimeout(timer.current);
    let message = "";
    try {
      message = await call<string>("save_settings", { settings });
    } catch (e) {
      message = String(e);
    }
    if (pending.current === settings) pending.current = null;
    // The backend may have kept an older value (a shortcut that could not be registered).
    if (message) await refresh();
    setWarning(message);
  }, [refresh]);

  /** Optimistic update; text fields are saved after a short pause. */
  const update = useCallback(
    (patch: Partial<Settings>, immediate = false) => {
      setSnap((s) => {
        if (!s) return s;
        const settings = { ...(pending.current ?? s.settings), ...patch };
        pending.current = settings;
        return { ...s, settings };
      });
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(flush, immediate ? 0 : 500);
    },
    [flush],
  );

  return { snap, update, warning, setWarning };
}
