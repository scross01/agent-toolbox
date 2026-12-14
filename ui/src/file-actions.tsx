import { useState } from "react";
import { REVEAL_LABEL, desktopAvailable, openOnDisk } from "./panels/desktop";

// The three file actions, one per copy of the skill. Show is available in any
// build; Reveal and Edit are desktop-only. They sit as three buttons on their
// own line, so a long path never shares the row with them.
export function FileActions({ file, onShow }: { file: string; onShow: () => void }) {
  const [openError, setOpenError] = useState<string | null>(null);
  const open = (command: "reveal" | "edit") => {
    // A new attempt supersedes the last failure, so a successful retry
    // does not leave a stale error on screen.
    setOpenError(null);
    return openOnDisk(command, command === "edit" ? `${file}/SKILL.md` : file).catch(
      (error) => {
        setOpenError(error instanceof Error ? error.message : String(error));
      },
    );
  };
  return (
    <span className="fileactions">
      <button
        type="button"
        className="btn"
        onClick={onShow}
        title={`Read ${file}/SKILL.md`}
      >
        Show
      </button>
      {desktopAvailable ? (
        <>
          <button
            type="button"
            className="btn"
            onClick={() => void open("reveal")}
            title={`Show ${file} in the file manager`}
          >
            {REVEAL_LABEL}
          </button>
          <button
            type="button"
            className="btn"
            onClick={() => void open("edit")}
            title={`Open ${file}/SKILL.md`}
          >
            Edit in file
          </button>
        </>
      ) : null}
      {openError ? (
        <span className="value" role="alert" style={{ color: "var(--lamp-attention)" }}>
          {openError}
        </span>
      ) : null}
    </span>
  );
}
