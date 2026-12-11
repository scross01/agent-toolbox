import { useEffect, useState } from "react";
import { loadSkillManifest } from "./api";
import { useFocusTrap } from "./focus";
import { Markdown } from "./markdown";
import { InstallCheckMark } from "./skill-parts";
import { UpstreamCheck } from "./upstream-check";
import type { SkillManifest } from "./types";

/// The SKILL.md viewer: the frontmatter as fields, then the markdown the way a
/// reader expects it. The text comes from the core, so this only draws it.
export function SkillManifestSheet({
  path,
  onClose,
  agentNames,
}: {
  path: string;
  onClose: () => void;
  /// Registry id to the name the app shows. A shipped skill names its agent
  /// where an installed one shows its record.
  agentNames: (id: string) => string;
}) {
  const [manifest, setManifest] = useState<SkillManifest | null>(null);
  const [error, setError] = useState<string | null>(null);
  // The sheet is a modal surface: Tab stays inside and focus returns to the
  // button that opened it.
  const { ref, trap } = useFocusTrap<HTMLDivElement>();

  useEffect(() => {
    let live = true;
    setManifest(null);
    setError(null);
    loadSkillManifest(path)
      .then((next) => {
        if (live) setManifest(next);
      })
      .catch((cause) => {
        if (live) setError(String(cause));
      });
    return () => {
      live = false;
    };
  }, [path]);

  const source = manifest?.installed_from;

  return (
    <div className="veil" onClick={onClose} role="presentation">
      <div
        className="manifest"
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-label="SKILL.md"
        onClick={(event) => event.stopPropagation()}
        onKeyDown={(event) => {
          // Escape closes this sheet only: stopping it here keeps the window
          // listener from also rewinding the view behind it.
          if (event.key === "Escape") {
            event.stopPropagation();
            onClose();
            return;
          }
          trap(event);
        }}
      >
        <div className="manifest-head">
          <span className="micro">SKILL.md</span>
          <span className="value" style={{ marginLeft: 8, flex: 1, minWidth: 0 }}>
            {manifest?.file ?? path}
          </span>
          <button className="iconbtn" onClick={onClose}>
            Close
          </button>
        </div>

        <div className="manifest-body">
          {error ? (
            <p role="alert" className="value plain" style={{ color: "var(--lamp-broken)" }}>
              {error}
            </p>
          ) : null}

          {!error && !manifest ? (
            <p role="status" className="dim">
              Reading SKILL.md…
            </p>
          ) : null}

          {manifest ? (
            <>
              <h2 className="manifest-title">{manifest.name}</h2>
              {source ? (
                <p className="manifest-source">
                  Installed from <b>{source.source}</b>
                  {source.commit ? (
                    <>
                      {" "}
                      at commit <span className="mono">{source.commit.slice(0, 10)}</span>
                    </>
                  ) : null}
                  {source.skill_path ? (
                    <>
                      {" "}
                      · <span className="mono">{source.skill_path}</span>
                    </>
                  ) : null}{" "}
                  <InstallCheckMark check={manifest.install_check} />
                </p>
              ) : manifest.built_in ? (
                <p className="manifest-source">
                  Ships with <b>{agentNames(manifest.built_in.agent)}</b> · it arrived with the
                  agent, so there is no install record to check.
                </p>
              ) : (
                <p className="manifest-source dim">
                  No install record: nothing says where this skill came from.
                </p>
              )}
              {manifest.install_check === "changed" ? (
                <p className="manifest-changed">
                  The files changed after install. They no longer match the install record.
                </p>
              ) : null}
              {manifest.install_check === "unverified" ? (
                <p className="manifest-unverified">
                  The record holds no hash this build can reproduce from the files on disk.
                </p>
              ) : null}
              {/* Either verdict can be checked against the source tree: the
                  record's own hash cannot say which files moved. */}
              {manifest.install_check === "unverified" || manifest.install_check === "changed" ? (
                <UpstreamCheck path={path} />
              ) : null}

              {manifest.fields.length ? (
                <dl className="manifest-fields">
                  {manifest.fields.map((field) => (
                    <div className="manifest-field" key={field.key}>
                      <dt className="micro">{field.key}</dt>
                      <dd>{field.value}</dd>
                    </div>
                  ))}
                </dl>
              ) : null}

              <Markdown text={manifest.body} />
            </>
          ) : null}
        </div>
      </div>
    </div>
  );
}
