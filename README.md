<div dir="rtl">

<p align="center"><img src="src-tauri/icons/128x128.png" alt="Vagoo"></p>

# واگو (Vagoo)

تایپ صوتی فارسی و انگلیسی برای **اوبونتو (GNOME / Wayland)** و **ویندوز ۱۰ و ۱۱**. یک میانبر بزنید، حرف بزنید، و متن در همان پنجره‌ای که هستید درج می‌شود.

## دانلود

از صفحه‌ی [Releases](https://github.com/w15800974-debug/vagoo/releases/latest):

| سیستم | دانلود مستقیم |
|---|---|
| اوبونتو (`.deb`) | [Vagoo_1.1.0_amd64.deb](https://github.com/w15800974-debug/vagoo/releases/download/v1.1.0/Vagoo_1.1.0_amd64.deb) |
| ویندوز — نصاب | [Vagoo_1.1.0_x64-setup.exe](https://github.com/w15800974-debug/vagoo/releases/download/v1.1.0/Vagoo_1.1.0_x64-setup.exe) |
| ویندوز — پرتابل | [Vagoo_1.1.0_x64-portable.zip](https://github.com/w15800974-debug/vagoo/releases/download/v1.1.0/Vagoo_1.1.0_x64-portable.zip) |

## امکانات

- رابط کاملاً فارسی و راست‌به‌چپ، فونت وزیرمتن به صورت آفلاین، تم روشن و تاریک
- ضبط زنده با `gemini-transcribe-live-1` و تبدیل فایل با `gemini-transcribe-1`
- گفتار ترکیبی فارسی و انگلیسی
- میانبر سراسری قابل تنظیم (پیش‌فرض `Ctrl+Alt+Space`)، آیکون System Tray و پنجره‌ی شناور همیشه‌رو که فوکوس را نمی‌دزدد
- تمیزکاری مستقل متن (اصلاح اصطلاحات / حذف تپق و مرتب‌سازی) با Gemini یا هر API سازگار با OpenAI (9Router، OpenRouter، Ollama و…)، با بازگشت یک‌کلیکه به متن خام

## شروع

۱. برنامه را باز کنید و کلید را از [Google AI Studio](https://aistudio.google.com/apikey) بگیرید و وارد کنید.
۲. مکان‌نما را در برنامه‌ی دلخواه بگذارید، میانبر را بزنید، صحبت کنید و دوباره میانبر را بزنید.

اگر Gemini در منطقه‌ی شما در دسترس نیست، VPN روشن کنید یا در تنظیمات پروکسی (`http://` یا `socks5h://`) وارد کنید.

## ویندوز: هشدار SmartScreen

فایل‌ها امضای دیجیتال پولی ندارند، بنابراین ممکن است پیام «Windows protected your PC» ببینید. روی **More info** و سپس **Run anyway** بزنید. برای اطمینان می‌توانید هش فایل را با `SHA256SUMS.txt` مقایسه کنید. نسخه‌ی پرتابل به WebView2 نیاز دارد (روی ویندوز ۱۱ و ویندوز ۱۰ به‌روز نصب است). تنظیمات نسخه‌ی پرتابل هم در `%APPDATA%` ذخیره می‌شود.

درج متن به‌صورت پیش‌فرض با کلیپ‌بورد + `Ctrl+V` است (در Git Bash و PuTTY با `Shift+Insert`)؛ «تایپ مستقیم» هم در تنظیمات هست.

درج در پنجره‌هایی که با دسترسی Administrator اجرا شده‌اند به دلیل محدودیت ویندوز ممکن نیست؛ متن در کلیپ‌بورد می‌ماند.

## وقتی درج انجام نشود

کلیپ‌بورد قبلی شما فقط زمانی برمی‌گردد که برنامه‌ی مقصد متن را **واقعاً خوانده باشد**. در غیر این صورت (مکان‌نما خارج از کادر متن، پنجره‌ی ادمین و…) متن دیکته‌شده در کلیپ‌بورد می‌ماند، پنجره‌ی شناور خبر می‌دهد و متن در تاریخچه هم هست.

## اوبونتو و Wayland

```bash
sudo apt install ./Vagoo_1.1.0_amd64.deb
```

پس از نصب یک بار خروج و ورود کنید. نکته‌های فنی:

- **میانبر:** در GNOME به‌صورت Custom Shortcut سیستم ثبت می‌شود (دستور `vagoo --toggle`). در دسکتاپ‌های Wayland غیر از GNOME همین دستور را دستی به یک میانبر بدهید.
- **پنجره‌ی شناور:** برنامه روی XWayland اجرا می‌شود تا «همیشه‌رو» و جابه‌جایی پنجره در GNOME کار کند.
- **درج متن:** کلیپ‌بورد + `Shift+Insert`؛ به زبان کیبورد وابسته نیست. در Wayland کلید با کیبورد مجازی (`uinput`) و در نشست X11 با XTEST ارسال می‌شود.
- **نکته‌ی امنیتی:** بسته یک قانون udev نصب می‌کند که به کاربرِ نشست فعال اجازه‌ی استفاده از `/dev/uinput` می‌دهد؛ یعنی برنامه‌های همان کاربر هم می‌توانند ورودی کیبورد شبیه‌سازی کنند. اگر نمی‌خواهید، فایل `/usr/lib/udev/rules.d/70-vagoo-uinput.rules` را حذف کنید (متن فقط کپی می‌شود).

## حریم خصوصی

صدا به Google Gemini و متنِ تمیزکاری به سرویسی که انتخاب کرده‌اید فرستاده می‌شود. کلیدها و تاریخچه فقط روی رایانه‌ی شما (در پوشه‌ی تنظیمات برنامه، بدون رمزنگاری) ذخیره می‌شوند. در پلن رایگان Gemini، گوگل ممکن است از داده‌ها برای بهبود محصولاتش استفاده کند.

## توسعه

</div>

```bash
npm ci
npx tauri dev     # run
npx tauri build   # package

# tests (the ignored ones drive real windows, the keyboard and the clipboard)
cargo test --manifest-path src-tauri/Cargo.toml --workspace
cargo test --manifest-path src-tauri/Cargo.toml -p vagoo-inject -- --ignored --test-threads=1
```

Stack: Tauri 2 (Rust) · React · Vite · Tailwind CSS

<div dir="rtl">

## سازنده

**علی حاجیان (Ali Hajjian)** — [github.com/w15800974-debug](https://github.com/w15800974-debug)

پروانه: MIT

</div>
