import { useState } from "react";
import { call, type HistoryItem } from "../lib/api";
import { Button, Card, Icon } from "../components/ui";

function Item({ item }: { item: HistoryItem }) {
  const [raw, setRaw] = useState(false);
  const text = raw ? item.raw : item.text;
  return (
    <Card>
      <p dir="auto" className="selectable whitespace-pre-wrap text-sm leading-7">{text}</p>
      <div className="flex flex-wrap items-center gap-2 text-xs text-zinc-500">
        <span>{new Date(item.id).toLocaleString("fa-IR")}</span>
        <span>· {item.source === "mic" ? "ضبط زنده" : item.source}</span>
        <span className="ms-auto flex gap-2">
          {item.raw !== item.text && <Button variant="ghost" onClick={() => setRaw(!raw)}>{raw ? "متن نهایی" : "متن خام"}</Button>}
          <Button onClick={() => void call("copy_text", { text })}><Icon name="copy" className="size-4" />کپی</Button>
        </span>
      </div>
    </Card>
  );
}

export function History({ items }: { items: HistoryItem[] }) {
  if (!items.length) return <p className="py-16 text-center text-sm text-zinc-500">هنوز متنی ثبت نشده است.</p>;
  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between">
        <h1 className="text-lg font-bold">تاریخچه</h1>
        <Button variant="ghost" onClick={() => void call("clear_history")}>پاک کردن همه</Button>
      </div>
      {items.map((i) => <Item key={i.id} item={i} />)}
    </div>
  );
}
