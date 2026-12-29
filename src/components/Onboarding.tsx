import { useState } from "react";
import { openLink, type Settings } from "../lib/api";
import logo from "../assets/logo.png";
import { Button, Field, HotkeyInput, SecretInput, inputClass } from "./ui";

export function Onboarding({ settings, update }: { settings: Settings; update: (p: Partial<Settings>, now?: boolean) => void }) {
  const [step, setStep] = useState(0);
  const finish = () => update({ onboarded: true }, true);
  return (
    <div className="fixed inset-0 z-50 grid place-items-center overflow-auto bg-black/60 p-4">
      <div role="dialog" aria-modal className="w-full max-w-lg rounded-3xl bg-white p-7 shadow-2xl dark:bg-zinc-900">
        <div className="mb-5 flex gap-1.5">
          {[0, 1, 2].map((i) => (
            <span key={i} className={`h-1.5 flex-1 rounded-full ${i <= step ? "bg-emerald-600" : "bg-zinc-200 dark:bg-zinc-700"}`} />
          ))}
        </div>
        {step === 0 && (
          <div className="space-y-3 text-center">
            <img src={logo} alt="" className="mx-auto size-20" />
            <h1 className="text-2xl font-black">به واگو خوش آمدید</h1>
            <p className="text-sm leading-7 text-zinc-600 dark:text-zinc-300">
              هر جای سیستم که هستید، یک میانبر بزنید و حرف بزنید؛ واگو آن را می‌نویسد و همان‌جا درج می‌کند. فارسی و انگلیسی با هم، هر کدام با خط خودش.
            </p>
          </div>
        )}
        {step === 1 && (
          <div className="space-y-4">
            <h1 className="text-xl font-black">کلید Gemini را وارد کنید</h1>
            <ol className="list-decimal space-y-1 ps-5 text-sm leading-7">
              <li>صفحه‌ی Google AI Studio را باز کنید و با حساب گوگل وارد شوید.</li>
              <li>روی «Create API key» بزنید.</li>
              <li>کلید ساخته‌شده را کپی کنید و اینجا بچسبانید.</li>
            </ol>
            <Button onClick={() => openLink("https://aistudio.google.com/apikey")}>باز کردن صفحه‌ی دریافت کلید ↗</Button>
            <Field label="Gemini API Key" hint="کلید فقط روی رایانه‌ی خودتان ذخیره می‌شود.">
              <SecretInput value={settings.apiKey} onChange={(apiKey) => update({ apiKey: apiKey.trim() })} placeholder="AIza..." />
            </Field>
            <Field label="پروکسی (اختیاری)" hint="اگر Gemini در منطقه‌ی شما در دسترس نیست، VPN روشن کنید یا نشانی پروکسی را بنویسید.">
              <input dir="ltr" className={inputClass} value={settings.proxy} onChange={(e) => update({ proxy: e.target.value })} placeholder="socks5h://127.0.0.1:10808" />
            </Field>
          </div>
        )}
        {step === 2 && (
          <div className="space-y-4">
            <h1 className="text-xl font-black">آماده‌اید!</h1>
            <Field label="میانبر ضبط (قابل تغییر)">
              <HotkeyInput value={settings.hotkey} onChange={(hotkey) => update({ hotkey }, true)} />
            </Field>
            <ol className="list-decimal space-y-1 ps-5 text-sm leading-7">
              <li>در هر برنامه‌ای مکان‌نما را جایی که می‌خواهید بنویسید بگذارید.</li>
              <li>میانبر را بزنید و صحبت کنید.</li>
              <li>دوباره میانبر را بزنید تا متن درج شود.</li>
            </ol>
          </div>
        )}
        <div className="mt-6 flex justify-between">
          <Button variant="ghost" onClick={step ? () => setStep(step - 1) : finish}>{step ? "قبلی" : "رد کردن"}</Button>
          <Button variant="primary" onClick={step === 2 ? finish : () => setStep(step + 1)}>{step === 2 ? "شروع" : "بعدی"}</Button>
        </div>
      </div>
    </div>
  );
}
