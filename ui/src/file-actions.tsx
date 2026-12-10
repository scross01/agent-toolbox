import { useEffect, useRef, useState } from "react";
import { REVEAL_LABEL, desktopInvoke, openOnDisk } from "./panels/desktop";

function ChevronDown() {
  return (
    <svg
      width="10"
      height="10"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d="m4 6.5 4 3.5 4-3.5" />
    </svg>
  );
}

const MENU_ITEM = 28;
const MENU_PAD = 8;
const MENU_WIDTH = 176;

// The three file actions, one per copy of the skill. Show is the quick action,
// so it is always visible; the caret exposes the desktop actions (Reveal and
// Edit) without putting three controls on every copy row. The menu opens as a
// fixed overlay so the inspector's scrolling pane cannot clip it.
export function FileActions({ file, onShow }: { file: string; onShow: () => void }) {
  const [open, setOpen] = useState(false);
  const [anchor, setAnchor] = useState<{ top: number; left: number } | null>(null);
  const root = useRef<HTMLSpanElement>(null);
  const items = useRef<(HTMLButtonElement | null)[]>([]);

  const actions: { label: string; run: () => void }[] = [
    { label: "Show", run: () => run(onShow) },
    ...(desktopInvoke
      ? [
          {
            label: REVEAL_LABEL,
            run: () => run(() => void openOnDisk("reveal", file).catch(() => {})),
          },
          {
            label: "Edit in file",
            run: () =>
              run(() => void openOnDisk("edit", `${file}/SKILL.md`).catch(() => {})),
          },
        ]
      : []),
  ];

  function run(action: () => void) {
    setOpen(false);
    action();
  }

  // Close when anything outside the control is pressed, or when the pane
  // scrolls or resizes and the fixed anchor would stop tracking.
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      if (root.current?.contains(event.target as Node)) return;
      setOpen(false);
    };
    const close = () => setOpen(false);
    document.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  }, [open]);

  // The first item takes focus when the menu opens.
  useEffect(() => {
    if (open) items.current[0]?.focus();
  }, [open]);

  const toggle = () => {
    if (open) {
      setOpen(false);
      return;
    }
    const rect = root.current?.getBoundingClientRect();
    if (rect) {
      const height = actions.length * MENU_ITEM + MENU_PAD;
      const left = Math.min(
        Math.max(8, rect.right - MENU_WIDTH),
        window.innerWidth - MENU_WIDTH - 8,
      );
      const below = rect.bottom + 4;
      const opensUp = below + height > window.innerHeight - 8;
      setAnchor({
        top: opensUp ? rect.top - height - 4 : below,
        left,
      });
    }
    setOpen(true);
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.key === "Escape") {
      event.preventDefault();
      setOpen(false);
      root.current?.querySelector<HTMLButtonElement>(".fileactions-caret")?.focus();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const index = items.current.indexOf(document.activeElement as HTMLButtonElement);
      const next =
        event.key === "ArrowDown"
          ? (index + 1) % actions.length
          : (index - 1 + actions.length) % actions.length;
      items.current[next]?.focus();
    }
  };

  return (
    <span ref={root} className="fileactions">
      <button
        type="button"
        className="btn fileactions-main"
        onClick={onShow}
        title={`Read ${file}/SKILL.md`}
      >
        Show
      </button>
      {desktopInvoke ? (
        <>
          <button
            type="button"
            className="fileactions-caret"
            aria-haspopup="menu"
            aria-expanded={open}
            aria-label="More actions for this file"
            onClick={toggle}
          >
            <ChevronDown />
          </button>
          {open && anchor ? (
            <div
              className="filemenu"
              role="menu"
              style={{ top: anchor.top, left: anchor.left }}
              onKeyDown={onKeyDown}
            >
              {actions.map((action, index) => (
                <button
                  key={action.label}
                  ref={(el) => {
                    items.current[index] = el;
                  }}
                  type="button"
                  role="menuitem"
                  className="filemenu-item"
                  onClick={action.run}
                >
                  {action.label}
                </button>
              ))}
            </div>
          ) : null}
        </>
      ) : null}
    </span>
  );
}
