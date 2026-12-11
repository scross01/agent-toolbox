import { useEffect, useRef } from "react";

const FOCUSABLE =
  "button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex='-1'])";

/// Keep Tab inside a dialog, and give focus back to whatever opened it. A dialog
/// that declares `aria-modal` without this lets the keyboard wander behind it
/// and drops focus to `<body>` when it closes. A disabled control is skipped: it
/// cannot take focus, so counting it as the first or last node breaks the loop.
export function useFocusTrap<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    const container = ref.current;
    // A dialog that already placed focus (the palette focuses its own input)
    // keeps it; otherwise focus starts inside.
    if (container && !container.contains(document.activeElement)) {
      const first = container.querySelector<HTMLElement>(FOCUSABLE);
      if (first) {
        first.focus();
      } else {
        container.tabIndex = -1;
        container.focus();
      }
    }
    return () => {
      opener?.focus?.();
    };
  }, []);
  const trap = (event: React.KeyboardEvent) => {
    if (event.key !== "Tab") return;
    const nodes = ref.current?.querySelectorAll<HTMLElement>(FOCUSABLE);
    if (!nodes || nodes.length === 0) return;
    const first = nodes[0];
    const last = nodes[nodes.length - 1];
    const active = document.activeElement;
    if (event.shiftKey && (active === first || active === ref.current)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && active === last) {
      event.preventDefault();
      first.focus();
    }
  };
  return { ref, trap };
}
