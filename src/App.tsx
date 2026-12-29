import { useEffect, useState } from "react";
import logo from "./assets/logo.png";
import { Onboarding } from "./components/Onboarding";
import { Pill } from "./components/Pill";
import { Icon } from "./components/ui";
import { isDesktop } from "./lib/api";
import { useBackend, useTheme } from "./lib/store";
import { About } from "./pages/About";
import { History } from "./pages/History";
import { Home } from "./pages/Home";
import { SettingsPage } from "./pages/SettingsPage";
import { cn } from "./utils/cn";

const isPillWindow = window.location.hash === "#pill";
const tabs = [
  { id: "home", label: "خانه", icon: "home" },
  { id: "history", label: "تاریخچه", icon: "history" },
  { id: "settings", label: "تنظیمات", icon: "settings" },
  { id: "about", label: "درباره", icon: "info" },
] as const;

export default function App() {
  const { snap, update, warning, setWarning } = useBackend();
  const [tab, setTab] = useState<(typeof tabs)[number]["id"]>("home");
  useTheme(snap?.settings.theme);
  useEffect(() => {
    if (isPillWindow) document.documentElement.classList.add("pill");
  }, []);

  if (!snap) return null;
  if (isPillWindow) return <Pill status={snap.status} />;

  const showDemoPill = !isDesktop && (snap.status.phase !== "idle" || snap.status.pinned);

  return (
    <div className="flex h-full flex-col bg-zinc-50 text-zinc-900 dark:bg-zinc-950 dark:text-zinc-100">
      <header className="flex flex-wrap items-center gap-3 border-b border-zinc-200 bg-white px-4 py-2 dark:border-zinc-800 dark:bg-zinc-900">
        <img src={logo} alt="" className="size-9" />
        <span className="text-lg font-black">واگو</span>
        <nav className="ms-auto flex gap-1">
          {tabs.map((t) => (
            <button key={t.id} type="button" onClick={() => setTab(t.id)} aria-current={tab === t.id} className={cn("flex items-center gap-1.5 rounded-xl px-3 py-2 text-sm", tab === t.id ? "bg-emerald-600 text-white" : "text-zinc-600 hover:bg-zinc-100 dark:text-zinc-300 dark:hover:bg-zinc-800")}>
              <Icon name={t.icon} className="size-4" />
              <span className="max-sm:sr-only">{t.label}</span>
            </button>
          ))}
        </nav>
      </header>
      {!isDesktop && (
        <div className="bg-amber-100 px-4 py-1.5 text-center text-xs text-amber-900 dark:bg-amber-950 dark:text-amber-200">
          پیش‌نمایش مرورگر: ضبط و نتیجه‌ها نمایشی‌اند. نسخه‌ی واقعی را از بخش Releases گیت‌هاب نصب کنید.
        </div>
      )}
      {warning && (
        <div className="flex items-center gap-2 bg-rose-100 px-4 py-2 text-xs text-rose-900 dark:bg-rose-950 dark:text-rose-200">
          <span className="flex-1">{warning}</span>
          <button type="button" aria-label="بستن" onClick={() => setWarning("")}><Icon name="close" className="size-4" /></button>
        </div>
      )}
      <main className="flex-1 overflow-auto p-4">
        <div className="mx-auto max-w-2xl pb-8">
          {tab === "home" && <Home snap={snap} update={update} />}
          {tab === "history" && <History items={snap.history} />}
          {tab === "settings" && <SettingsPage snap={snap} update={update} />}
          {tab === "about" && <About />}
        </div>
      </main>
      {showDemoPill && (
        <div className="fixed bottom-4 right-4 z-40 h-32 w-[360px] max-w-[calc(100%-2rem)] drop-shadow-2xl">
          <Pill status={snap.status} />
        </div>
      )}
      {!snap.settings.onboarded && <Onboarding settings={snap.settings} update={update} />}
    </div>
  );
}
