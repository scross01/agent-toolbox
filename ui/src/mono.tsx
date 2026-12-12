import { useEffect, useRef, useState } from "react";
import { shortPath } from "./format";

export function copyText(text: string) {
  if (navigator.clipboard?.writeText) {
    void navigator.clipboard.writeText(text);
    return;
  }
  const area = document.createElement("textarea");
  area.value = text;
  area.style.position = "fixed";
  area.style.opacity = "0";
  document.body.appendChild(area);
  area.select();
  document.execCommand("copy");
  area.remove();
}

function CopyIcon() {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      aria-hidden="true"
    >
      <rect x="5.5" y="5.5" width="8" height="8" rx="1.4" />
      <path d="M10.5 3.5H3.9c-.8 0-1.4.6-1.4 1.4v6.6" />
    </svg>
  );
}

export function CopyPath({ text, label }: { text: string; label?: string }) {
  return (
    <button
      className="copybtn"
      onClick={() => copyText(text)}
      title={`Copy ${label ?? "path"}`}
      aria-label={`Copy ${label ?? "path"}`}
    >
      <CopyIcon />
    </button>
  );
}

/// One path with its own copy affordance, so a surface can offer several
/// without a row of buttons at the bottom of the inspector.
export function PathLine({
  text,
  label,
  marker,
  tone,
}: {
  text: string;
  label: string;
  marker?: string;
  tone?: string;
}) {
  return (
    <span className="pathrow">
      <span className="value" style={{ flex: 1, minWidth: 0 }}>
        {marker ? <span style={{ color: tone }}>{marker} </span> : null}
        <span className="micro">{label}</span> {text}
      </span>
      <CopyPath text={text} label={label} />
    </span>
  );
}

/// Group entries by a path, in path order. One path yields one group and
/// several yield one group each, so a list that shares a file or directory
/// reads it once whether or not every entry shares it.
export function groupByPath<T>(
  entries: T[],
  pathOf: (entry: T) => string,
): [string, T[]][] {
  const groups = new Map<string, T[]>();
  for (const entry of entries) {
    const path = pathOf(entry);
    const rows = groups.get(path);
    if (rows) rows.push(entry);
    else groups.set(path, [entry]);
  }
  return [...groups.entries()].sort(([a], [b]) => a.localeCompare(b));
}

/// One path line in a dense list row: the path shortened for the panel, and
/// the copy control at the end of the line, where every other path row puts
/// it. `text` replaces the visible text (a count, a joined list) without
/// changing what is copied.
export function PathRow({
  path,
  label,
  kind = "file",
  text,
  title,
}: {
  path: string;
  label?: string;
  kind?: "file" | "dir";
  text?: string;
  title?: string;
}) {
  return (
    <span className="pathrow">
      <span className="inspectpath" style={{ flex: 1, minWidth: 0 }} title={title ?? path}>
        {text ?? shortPath(path, kind)}
      </span>
      <CopyPath text={path} label={label} />
    </span>
  );
}

/// A redacted value, stated the same way everywhere: the core sent the marker,
/// and this only gives it a name. There is no reveal control: no reveal path
/// exists in this build.
export function RedactionChip({ field }: { field?: string }) {
  return (
    <span
      className="redaction"
      aria-label={field ? `${field}: redacted value` : "redacted value"}
    >
      ⟨redacted⟩
    </span>
  );
}

/// `lines` is true (number from 1) or the 1-based line the excerpt starts at, so
/// a native snippet reads with the file's own numbers.
export function MonoBlock({ text, lines }: { text: string; lines?: boolean | number }) {
  const start = typeof lines === "number" ? lines : 1;
  const [copied, setCopied] = useState(false);
  const hide = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(
    () => () => {
      if (hide.current) clearTimeout(hide.current);
    },
    [],
  );
  return (
    <div className="mono-block">
      <button
        className="copy"
        onClick={() => {
          copyText(text);
          setCopied(true);
          if (hide.current) clearTimeout(hide.current);
          hide.current = setTimeout(() => setCopied(false), 1200);
        }}
      >
        {copied ? "Copied" : "Copy"}
      </button>
      {text.split("\n").map((line, index) => (
        <div key={index}>
          {lines ? <span className="ln">{start + index}</span> : null}
          {line || " "}
        </div>
      ))}
    </div>
  );
}
