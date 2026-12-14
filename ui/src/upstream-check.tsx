import { useState } from "react";
import { DIFFERENCE_WORD } from "./format";
import { verifySkill } from "./api";
import { copyText } from "./mono";
import type { InstallVerification } from "./types";

/// A read-only check of one installed skill against the upstream GitHub tree its
/// install record names. It runs only on a click: an inventory scan never fetches
/// from GitHub, and this button writes nothing.
export function UpstreamCheck({ path }: { path: string }) {
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<InstallVerification | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setResult(null);
    verifySkill(path)
      .then((next) => setResult(next))
      .catch((cause) => setError(String(cause)))
      .finally(() => setBusy(false));
  };

  return (
    <span className="upstreamcheck">
      <button
        className="btn"
        onClick={run}
        disabled={busy}
        title="Reads the upstream folder tree from GitHub and compares it with the copy on disk. No file is changed."
      >
        {busy ? "Checking…" : "Check upstream"}
      </button>
      {error ? (
        <>
          <span className="checkresult" role="alert" style={{ color: "var(--lamp-broken)" }}>
            {error}
          </span>
          <button className="btn" onClick={() => copyText(error)}>
            Copy report
          </button>
        </>
      ) : null}
      {result ? (
        <span role="status">
          <CheckResult check={result} />
        </span>
      ) : null}
    </span>
  );
}

function CheckResult({ check }: { check: InstallVerification }) {
  if (check.state === "unknown") {
    return (
      <span className="checkresult">
        Not checked: {check.reason ?? "GitHub gave no reason"}
      </span>
    );
  }
  if (check.state === "match") {
    const formatting = check.changed.length;
    return (
      <span className="checkresult" style={{ color: "var(--lamp-ok)" }}>
        Match · {check.compared} {check.compared === 1 ? "file" : "files"}
        {formatting
          ? ` · ${formatting} differs only in formatting`
          : ""}
      </span>
    );
  }
  // Every difference, with its kind, so a reader knows what to look at.
  const unchecked = check.unchecked ?? [];
  const differences = [
    ...check.changed.map(
      (difference) =>
        `${difference.path} (${difference.kinds.map((kind) => DIFFERENCE_WORD[kind]).join(", ")})`,
    ),
    ...check.missing.map((path) => `${path} (missing here)`),
    ...check.extra.map((path) => `${path} (not in the source)`),
    ...unchecked.map((path) => `${path} (line endings or whitespace not checked)`),
  ];
  return (
    <span className="checkresult" style={{ color: "var(--lamp-attention)" }}>
      Changed · {check.differing} {check.differing === 1 ? "file differs" : "files differ"}
      <span className="mono" style={{ display: "block", whiteSpace: "normal" }}>
        {differences.slice(0, 6).join(", ")}
        {differences.length > 6 ? ` +${differences.length - 6} more` : ""}
      </span>
    </span>
  );
}


