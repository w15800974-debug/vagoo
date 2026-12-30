import { useEffect, useState } from "react";
import { call, openLink, type Settings, type Snapshot } from "../lib/api";
import { Button, Card, Field, HotkeyInput, SecretInput, Select, Toggle, inputClass } from "../components/ui";

const PRESETS = [
  { value: "http://localhost:20128/v1", label: "9Router (محلی)" },
  { value: "http://localhost:11434/v1", label: "Ollama (محلی)" },
  { value: "http://localhost:1234/v1", label: "LM Studio (محلی)" },
  { value: "https://openrouter.ai/api/v1", label: "OpenRouter" },
  { value: "https://api.openai.com/v1", label: "OpenAI" },
];

export function SettingsPage({ snap, update }: { snap: Snapshot; update: (p: Partial<Settings>, now?: boolean) => void }) {
  const s = snap.settings;
  const [mics, setMics] = useState<string[]>([]);
  const [models, setModels] = useState<string[]>([]);
  const [modelsNote, setModelsNote] = useState("");
  const [keyboard, setKeyboard] = useState(true);

  useEffect(() => {
    void call<string[]>("list_mics").then(setMics);
    if (snap.platform === "linux") void call<boolean>("keyboard_ready").then(setKeyboard);
  }, [snap.platform]);
  useEffect(() => {
    setModels([]);
    setModelsNote("");
  }, [s.provider, s.openaiBaseUrl]);

  const loadModels = async () => {
    setModelsNote("در حال دریافت…");
    try {
      const list = await call<string[]>("list_models", { settings: s });
      setModels(list);
      setModelsNote(list.length ? `${list.length.toLocaleString("fa-IR")} مدل دریافت شد؛ از فهرست انتخاب کنید.` : "مدلی برنگشت.");
    } catch (e) {
      setModelsNote(String(e));
    }
  };
  const openai = s.provider === "openai";
  const model = openai ? s.openaiModel : s.geminiModel;
  const setModel = (v: string) => update(openai ? { openaiModel: v } : { geminiModel: v });

  return (
    <div className="space-y-4">
      <Card title="Gemini API" hint="برای تبدیل صوت به متن (gemini-transcribe-live-1 و gemini-transcribe-1).">
        <Field label="API Key" hint={<button type="button" className="text-emerald-600 underline" onClick={() => openLink("https://aistudio.google.com/apikey")}>دریافت کلید از Google AI Studio</button>}>
          <SecretInput value={s.apiKey} onChange={(v) => update({ apiKey: v.trim() })} placeholder="AIza..." />
        </Field>
        <Field label="پروکسی (اختیاری)" hint="http:// یا socks5h://. برای نشانی‌های localhost استفاده نمی‌شود. خالی = تنظیمات سیستم.">
          <input dir="ltr" className={inputClass} value={s.proxy} onChange={(e) => update({ proxy: e.target.value })} placeholder="socks5h://127.0.0.1:10808" />
        </Field>
      </Card>

      <Card title="ضبط و درج">
        <Field label="میانبر سراسری" hint="یک بار برای شروع، بار دوم برای پایان.">
          <HotkeyInput value={s.hotkey} onChange={(hotkey) => update({ hotkey }, true)} />
        </Field>
        <Field label="میکروفون">
          <Select value={s.mic} onChange={(mic) => update({ mic }, true)} options={[{ value: "", label: "پیش‌فرض سیستم" }, ...mics.map((m) => ({ value: m, label: m }))]} />
        </Field>
        <Toggle checked={s.autoInsert} onChange={(autoInsert) => update({ autoInsert }, true)} label="درج خودکار در پنجره‌ی فعال" />
        {snap.platform === "windows" ? (
          <Field label="روش درج">
            <Select value={s.insertMode} onChange={(v) => update({ insertMode: v as Settings["insertMode"] }, true)} options={[{ value: "paste", label: "چسباندن از کلیپ‌بورد (پیشنهادی)" }, { value: "type", label: "تایپ مستقیم (بدون استفاده از کلیپ‌بورد)" }]} />
          </Field>
        ) : (
          <p className="text-xs leading-6 text-zinc-500">در لینوکس متن از طریق کلیپ‌بورد و Shift+Insert درج می‌شود (بدون وابستگی به زبان کیبورد). کلیپ‌بورد قبلی فقط وقتی برمی‌گردد که برنامه‌ی مقصد متن را دریافت کرده باشد.</p>
        )}
        {!keyboard && (
          <div className="rounded-xl bg-amber-100 p-3 text-xs leading-6 text-amber-900 dark:bg-amber-950 dark:text-amber-200">
            دسترسی به کیبورد مجازی فراهم نیست؛ پس از نصب بسته‌ی deb یک بار سیستم را راه‌اندازی مجدد کنید. تا آن زمان متن فقط در کلیپ‌بورد قرار می‌گیرد.
          </div>
        )}
      </Card>

      <Card title="موتور تمیزکاری متن" hint="کاملاً مستقل از تبدیل صوت؛ هر کدام را جداگانه روشن یا خاموش کنید.">
        <Toggle checked={s.fixTerms} onChange={(fixTerms) => update({ fixTerms }, true)} label="اصلاح اصطلاحات و کلمات انگلیسی" />
        <Toggle checked={s.tidy} onChange={(tidy) => update({ tidy }, true)} label="حذف تکرار و تپق و مرتب‌سازی" />
        <Field label="ارائه‌دهنده">
          <Select value={s.provider} onChange={(v) => update({ provider: v as Settings["provider"] }, true)} options={[{ value: "gemini", label: "Gemini" }, { value: "openai", label: "سازگار با OpenAI (ابری یا محلی)" }]} />
        </Field>
        {openai && (
          <>
            <Field label="سرویس آماده">
              <Select value={PRESETS.some((p) => p.value === s.openaiBaseUrl) ? s.openaiBaseUrl : "custom"} onChange={(v) => v !== "custom" && update({ openaiBaseUrl: v }, true)} options={[...PRESETS, { value: "custom", label: "دلخواه" }]} />
            </Field>
            <Field label="Base URL">
              <input dir="ltr" className={inputClass} value={s.openaiBaseUrl} onChange={(e) => update({ openaiBaseUrl: e.target.value })} />
            </Field>
            <Field label="کلید (برای سرویس‌های محلی می‌تواند خالی باشد)">
              <SecretInput value={s.openaiKey} onChange={(v) => update({ openaiKey: v.trim() })} />
            </Field>
          </>
        )}
        <Field label="مدل" hint={modelsNote}>
          <div className="flex gap-2">
            <input dir="ltr" className={inputClass} value={model} onChange={(e) => setModel(e.target.value)} placeholder="model id" />
            <Button onClick={loadModels} className="shrink-0">دریافت فهرست</Button>
          </div>
          {models.length > 0 && (
            <div className="mt-2">
              <Select ltr value={model} onChange={setModel} options={models.map((m) => ({ value: m, label: m }))} />
            </div>
          )}
        </Field>
        <Field label="سطح فکر (thinking / reasoning)" hint="همه‌ی مدل‌ها همه‌ی سطح‌ها را نمی‌پذیرند؛ اگر خطا دیدید «پیش‌فرض» را انتخاب کنید.">
          <Select
            value={s.thinking}
            onChange={(thinking) => update({ thinking }, true)}
            options={[
              { value: "default", label: "پیش‌فرض مدل" },
              ...(openai ? [{ value: "none", label: "خاموش (none)" }] : []),
              { value: "minimal", label: "حداقل (minimal)" },
              { value: "low", label: "کم (low)" },
              { value: "medium", label: "متوسط (medium)" },
              { value: "high", label: "زیاد (high)" },
              { value: "xhigh", label: "بسیار زیاد (xhigh)" },
            ]}
          />
        </Field>
        <Field label="واژه‌نامه‌ی شخصی" hint="نام‌ها و اصطلاحات خاص، هر کدام در یک خط. هم در تشخیص گفتار و هم در تمیزکاری استفاده می‌شود.">
          <textarea dir="auto" rows={3} className={inputClass} value={s.vocabulary} onChange={(e) => update({ vocabulary: e.target.value })} placeholder={"Kubernetes\nFigma"} />
        </Field>
      </Card>

      <Card title="ظاهر و سیستم">
        <Field label="تم">
          <Select value={s.theme} onChange={(v) => update({ theme: v as Settings["theme"] }, true)} options={[{ value: "system", label: "هماهنگ با سیستم" }, { value: "light", label: "روشن" }, { value: "dark", label: "تاریک" }]} />
        </Field>
        <Toggle checked={s.autostart} onChange={(autostart) => update({ autostart }, true)} label="اجرای خودکار هنگام روشن شدن سیستم" />
      </Card>
    </div>
  );
}
