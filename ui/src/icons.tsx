/// Small line icons used inside a row, where a word would be wider than the
/// mark it explains. Each one inherits the row's colour, so the delete bin can
/// be red through CSS alone.

function Svg({ children }: { children: React.ReactNode }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      {children}
    </svg>
  );
}

/// A skill's file: the real directory that holds `SKILL.md`.
export function FileIcon() {
  return (
    <Svg>
      <path d="M4 1.8h5l3 3v9.4H4z" />
      <path d="M9 1.8v3h3" />
    </Svg>
  );
}

/// A link to that file.
export function LinkIcon() {
  return (
    <Svg>
      <path d="M6.5 9.5 9.5 6.5" />
      <path d="M7.6 4.6 9 3.2a2.4 2.4 0 0 1 3.4 3.4l-1.4 1.4" />
      <path d="M8.4 11.4 7 12.8a2.4 2.4 0 0 1-3.4-3.4l1.4-1.4" />
    </Svg>
  );
}

/// A power switch: enable or disable a server without removing it.
export function PowerIcon() {
  return (
    <Svg>
      <path d="M8 2.2v5" />
      <path d="M5.3 3.9a4.4 4.4 0 1 0 5.4 0" />
    </Svg>
  );
}

/// A link cut in two: remove the link, keep the file.
export function UnlinkIcon() {
  return (
    <Svg>
      <path d="M6.6 9.4 5.2 10.8a2.3 2.3 0 0 1-3.3-3.3l1.4-1.4" />
      <path d="M9.4 6.6l1.4-1.4a2.3 2.3 0 0 1 3.3 3.3l-1.4 1.4" />
      <path d="M6.2 2.6v1.2M9.8 12.2v1.2M2.6 9.8H1.4M14.6 6.2h-1.2" />
    </Svg>
  );
}

/// A bin: remove the file and every link to it.
export function TrashIcon() {
  return (
    <Svg>
      <path d="M2.6 4.2h10.8" />
      <path d="M6 4.2V2.8h4v1.4" />
      <path d="M3.9 4.2l.7 9.2h6.8l.7-9.2" />
      <path d="M6.6 6.6v4.4M9.4 6.6v4.4" />
    </Svg>
  );
}

/// The clipboard: copy a value.
export function CopyIcon() {
  return (
    <Svg>
      <rect x="5.5" y="5.5" width="8" height="8" rx="1.4" />
      <path d="M10.5 3.5H3.9c-.8 0-1.4.6-1.4 1.4v6.6" />
    </Svg>
  );
}
