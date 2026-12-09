import type { ReactNode } from "react";

/// The one empty state every view uses: a title, a sentence, and an optional
/// action. It lives here rather than beside the diff sheet because five views
/// need it and none of them is about diffs.
export function EmptyState({
  title,
  children,
  action,
}: {
  title: string;
  children: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="empty">
      <span className="title">{title}</span>
      <p>{children}</p>
      {action}
    </div>
  );
}
