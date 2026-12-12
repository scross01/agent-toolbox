import { CopyPath } from "../mono";
import type { Probe, Snapshot } from "../types";

/// What the panel shows when no row is selected: the scan's own provenance.
export function ProvenancePanel({ snapshot }: { snapshot: Snapshot }) {
  // The same path can be probed for several agents; one line per path is the
  // fact, not one line per prober.
  const probes: Probe[] = [
    ...new Map(snapshot.probes.map((probe) => [probe.path, probe])).values(),
  ].sort((a, b) => a.path.localeCompare(b.path));
  return (
    <aside className="inspector" aria-label="Scan provenance">
      <div className="inspector-head">
        <span className="title">Scan provenance</span>
        <span className="micro" style={{ marginLeft: "auto" }}>
          {probes.length} probes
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
            {probes.map((probe: Probe) => (
              <div key={probe.path} className="pathrow" style={{ gap: 8 }}>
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
                <span
                  className="mono"
                  style={{
                    flex: 1,
                    minWidth: 0,
                    color: "var(--ink-muted)",
                    wordBreak: "break-all",
                  }}
                >
                  {probe.path}
                </span>
                <CopyPath text={probe.path} label="probe path" />
              </div>
            ))}
          </div>
        </div>
      </div>
    </aside>
  );
}
