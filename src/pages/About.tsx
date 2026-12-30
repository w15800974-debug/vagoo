import { openLink } from "../lib/api";
import logo from "../assets/logo.png";
import { Card } from "../components/ui";

const PROFILE = "https://github.com/w15800974-debug";

export function About() {
  return (
    <Card className="text-center">
      <img src={logo} alt="" className="mx-auto size-24" />
      <h1 className="text-2xl font-black">واگو <span dir="ltr">(Vagoo)</span></h1>
      <p className="text-sm text-zinc-500">نسخه‌ی ۱.۱.۰ — گفتار شما، نوشته می‌شود.</p>
      <p>سازنده: <b>علی حاجیان (Ali Hajjian)</b></p>
      <p>
        <a
          href={PROFILE}
          dir="ltr"
          onClick={(e) => {
            e.preventDefault();
            openLink(PROFILE);
          }}
          className="text-emerald-600 underline dark:text-emerald-400"
        >
          {PROFILE}
        </a>
      </p>
      <p className="text-xs leading-6 text-zinc-500">متن‌باز با پروانه‌ی MIT · فونت وزیرمتن (OFL) · ساخته‌شده با Tauri<br />صدا و متن فقط به سرویسی که خودتان تنظیم کرده‌اید فرستاده می‌شود.</p>
    </Card>
  );
}
