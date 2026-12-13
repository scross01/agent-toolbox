/// What one toast says, and the plan its Undo would restore. Shared by the
/// first-run shell and the main shell so a failure looks the same in both.
export interface ToastState {
  text: string;
  error: boolean;
  /// Present when the toast reports an applied plan the user can undo.
  undo?: { id: string; label: string };
}

export function Toast({
  toast,
  onDismiss,
  onUndo,
}: {
  toast: ToastState;
  onDismiss: () => void;
  onUndo?: () => void;
}) {
  return (
    <div className={toast.error ? "toast error" : "toast"} role={toast.error ? "alert" : "status"}>
      {toast.error ? (
        <span className="toast-glyph" aria-hidden="true">
          ✕
        </span>
      ) : null}
      <span>{toast.text}</span>
      {toast.undo && onUndo ? (
        <button className="btn" onClick={onUndo}>
          Undo
        </button>
      ) : null}
      <button className="iconbtn" onClick={onDismiss}>
        Dismiss
      </button>
    </div>
  );
}
