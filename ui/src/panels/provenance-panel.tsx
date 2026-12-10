import type { Probe, Snapshot } from "../types";

/// What the panel shows when no row is selected: the scan's own provenance.
export function ProvenancePanel({ snapshot }: { snapshot: Snapshot }) {
  return (
    <aside className="inspector" aria-label="Scan provenance">
      <div className="inspector-head">
        <span className="title">Scan provenance</span>
        <span className="micro" style={{ marginLeft: "auto" }}>
          {snapshot.probes.length} probes
        </span>
      </div>
      <div className="inspector-body">
        <div className="field">
          <span className="micro">Generated</span>
          <span className="value">
            {snapshot.generated_at} · {snapshot.duration_ms}ms
          </span>
        </div>
        <div className="field">
          <span className="micro">Probed paths</span>
          <div style={{ display: "flex", flexDirection: "column", gap: 2, marginTop: "var(--space-1)" }}>
            {snapshot.probes.slice(0, 40).map((probe: Probe) => (
              <div key={probe.path} style={{ display: "flex", gap: 8, alignItems: "baseline" }}>
                <span
                  aria-hidden="true"
                  style={{
                    color:
                      probe.result === "found"
                        ? "var(--lamp-ok)"
                        : probe.result === "absent"
                          ? "var(--ink-faint)"
                          : "var(--lamp-broken)",
                  }}
                >
                  {probe.result === "found" ? "●" : probe.result === "absent" ? "○" : "✕"}
                </span>
                <span className="mono" style={{ color: "var(--ink-muted)", wordBreak: "break-all" }}>
                  {probe.path}
                </span>
              </div>
            ))}
          </div>
        </div>
        <p className="dim" style={{ margin: 0, fontSize: "var(--font-small)" }}>
          Select a row to see the file and line it came from.
        </p>
      </div>
    </aside>
  );
}
