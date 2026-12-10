import { AgentMark } from "../agent-mark";
import { CopyPath } from "../mono";
import { FileIcon, LinkIcon, TrashIcon, UnlinkIcon } from "../icons";
import { Lamp, SkillStateLamp } from "../lamps";
import { UpstreamCheck } from "../upstream-check";
import {
  InstallMark,
  copyKind,
  copyRemoval,
  groupCopies,
  sortedAgents,
} from "../skill-parts";
import type { Selection, Skill, Snapshot, View } from "../types";
import { REVEAL_LABEL, desktopInvoke, openOnDisk } from "./desktop";

/// One skill: where its files are, who reads them, and what the install record
/// says about them.
export function SkillPanel({
  snapshot,
  skill,
  onDelete,
  onUnlink,
  onSelect,
  onNavigate,
  onViewManifest,
}: {
  snapshot: Snapshot;
  skill: Skill;
  onDelete: (path: string) => void;
  onUnlink: (path: string) => void;
  onSelect: (selection: Selection) => void;
  onNavigate: (view: View) => void;
  onViewManifest: (dir: string) => void;
}) {
  const agentName = (id: string) => snapshot.agents.find((entry) => entry.id === id)?.name ?? id;
  // A name in the panel goes where its row lives, as the rail would: select it
  // and open the view that holds it.
  const open = (next: Selection, view: View) => {
    onSelect(next);
    onNavigate(view);
  };
  const agentChip = (id: string) => (
    <button
      type="button"
      className="agentchip"
      key={id}
      title={`Open ${agentName(id)}`}
      onClick={() => open({ kind: "agent", id }, "agents")}
    >
      <AgentMark id={id} size={11} />
      {agentName(id)}
    </button>
  );
  // One block per file, with the links that reach it nested under it.
  const skillGroups = groupCopies(skill.copies ?? [], agentName);
  // The first file group with content: a broken link has no SKILL.md to show.
  const viewGroup = skillGroups.find((group) => !group.broken);
  // A group names its directory; the editor opens the file inside it.
  const viewFile = viewGroup ? `${viewGroup.file}/SKILL.md` : null;
  // The copy the upstream check compares against the tree: the hub copy first,
  // else the first copy. Keying the check by it remounts it per skill, so
  // switching skills clears a previous check's result.
  const upstreamPath =
    (skill.copies ?? []).find(
      (copy) => copy.place === "hub" && !copy.is_symlink,
    )?.dir ?? skill.copies?.[0]?.dir ?? "";

  return (
    <>
      <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
        <SkillStateLamp skill={skill} />
        <span className="micro">
          {skillGroups.length} {skillGroups.length === 1 ? "file" : "files"} ·{" "}
          {skill.copies.length} {skill.copies.length === 1 ? "copy" : "copies"}
        </span>
      </div>
      {skill.description ? (
        <div className="field">
          <span className="micro">Description</span>
          <span className="value plain">{skill.description}</span>
        </div>
      ) : null}
      {/* Under the description, where a reader decides what to do next:
          the file itself is the first answer, not the last. */}
      <div className="actions">
        {desktopInvoke ? (
          <>
            <button
              className="btn"
              disabled={!viewGroup}
              title={
                viewGroup
                  ? `Show ${viewGroup.file} in the file manager`
                  : "No copy of this skill is on disk."
              }
              onClick={() => viewGroup && openOnDisk("reveal", viewGroup.file)}
            >
              {REVEAL_LABEL}
            </button>
            <button
              className="btn"
              disabled={!viewFile}
              title={viewFile ? `Open ${viewFile}` : "No copy of this skill is on disk."}
              onClick={() => viewFile && openOnDisk("edit", viewFile)}
            >
              Edit in file
            </button>
          </>
        ) : null}
        <button
          className="btn"
          disabled={!viewGroup}
          title={
            viewGroup
              ? `Read ${viewGroup.file}/SKILL.md`
              : "Every copy of this skill is a broken link, so there is no file to read."
          }
          onClick={() => {
            if (viewGroup) onViewManifest(viewGroup.file);
          }}
        >
          View SKILL.md
        </button>
      </div>
      <div
        className="field"
        title={
          !skill.installed_from
            ? "No install record: a hand copy or a plugin install writes none."
            : skill.install_check === "changed"
              ? "The files changed after install: they no longer match the hash in the install record."
              : skill.install_check === "unverified"
                ? "The record holds no hash this build can reproduce from the files on disk, so their content is unchecked."
                : "The source named in the installer's lock file, and the files match its hash."
        }
      >
        <span className="micro">Installed from</span>
        {skill.installed_from ? (
          <span
            className="value"
            style={{ display: "inline-flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}
          >
            {skill.installed_from.source}
            {skill.installed_from.commit ? (
              <span style={{ color: "var(--ink-faint)" }}>
                {" · "}
                {skill.installed_from.commit.slice(0, 10)}
              </span>
            ) : null}
            <InstallMark skill={skill} />
          </span>
        ) : (
          <span className="value" style={{ color: "var(--ink-faint)" }}>
            —
          </span>
        )}
        {/* Either verdict can be checked against the source tree: the
            record's own hash cannot say which files moved. */}
        {skill.install_check === "unverified" || skill.install_check === "changed" ? (
          <UpstreamCheck key={upstreamPath} path={upstreamPath} />
        ) : null}
      </div>
      <div className="field">
        <span className="micro">Copies</span>
        {skillGroups.map((group) => {
          // The reading agents of every copy that leads to this file, in
          // agent-name order, so one line names who loads it and who has
          // it switched off.
          const readsIn = (list: typeof group.copies) =>
            sortedAgents(
              list.flatMap((copy) => copy.agents),
              agentName,
            );
          const offIn = (list: typeof group.copies) =>
            readsIn(list).filter((id) => (skill.disabled_in ?? []).includes(id));
          const here = group.inPlace.length ? readsIn(group.inPlace) : [];
          const offHere = group.inPlace.length ? offIn(group.inPlace) : [];
          // A delete takes the file and every link in the group, so it is
          // offered only when each of them can be removed here.
          const canDelete =
            !group.broken && group.copies.every((copy) => copy.removable);
          const deleteHint = group.broken
            ? "There is no file to delete: every copy is a link that does not resolve."
            : canDelete
              ? `Delete ${group.file} and every symlink that points at it`
              : "Cannot remove this file here: a copy sits outside the agent's config or the shared hub.";
          return (
            <div key={group.file} className="copyblock">
              <span
                className="copykind"
                title={
                  group.common
                    ? "The shared ~/.agents copy: the links below point here."
                    : group.broken
                      ? "The link target does not exist."
                      : "A real directory in one agent's own config."
                }
              >
                <FileIcon />
                <span className="micro">
                  {group.common ? "Shared" : group.broken ? "Missing" : "File"}
                </span>
              </span>
              <span className="pathrow">
                <span className="value" style={{ flex: 1, minWidth: 0 }}>
                  {group.file}
                </span>
                <CopyPath text={group.file} label="file path" />
                <button
                  className="copybtn danger"
                  disabled={!canDelete}
                  title={deleteHint}
                  aria-label={deleteHint}
                  onClick={() => onDelete(group.file)}
                >
                  <TrashIcon />
                </button>
              </span>
              {here.length ? (
                <span className="copyagents">
                  <span className="micro">In place for</span>
                  {here.map((id) => agentChip(id))}
                  {offHere.length ? (
                    <span className="micro" style={{ color: "var(--lamp-attention)" }}>
                      off in {offHere.map(agentName).join(", ")}
                    </span>
                  ) : null}
                </span>
              ) : null}
              {group.elsewhere.map((copy) => {
                const kind = copyKind(copy);
                const offHere = offIn([copy]);
                const ids = sortedAgents(copy.agents, agentName);
                const unlinkHint = copyRemoval(copy).hint;
                return (
                  <span key={copy.dir} className="copylink">
                    <span className="copyagents" title={kind.note}>
                      <LinkIcon />
                      {ids.length ? (
                        ids.map((id) => agentChip(id))
                      ) : (
                        <span className="micro">No agent reads it</span>
                      )}
                      {offHere.length ? (
                        <span
                          className="micro"
                          style={{ color: "var(--lamp-attention)" }}
                        >
                          off in {offHere.map(agentName).join(", ")}
                        </span>
                      ) : null}
                    </span>
                    <span className="pathrow">
                      <span className="value" style={{ flex: 1, minWidth: 0 }}>
                        {copy.dir}
                      </span>
                      <CopyPath text={copy.dir} label="copy path" />
                      <button
                        className="copybtn"
                        aria-disabled={!copy.removable}
                        title={unlinkHint}
                        aria-label={unlinkHint}
                        onClick={() => {
                          if (copy.removable) onUnlink(copy.dir);
                        }}
                      >
                        <UnlinkIcon />
                      </button>
                    </span>
                    {!copy.valid ? (
                      <span className="micro" style={{ color: "var(--lamp-broken)" }}>
                        invalid
                      </span>
                    ) : null}
                    {copy.problem && !copy.valid ? (
                      <Lamp tone="broken" glyph="✕">
                        {copy.problem}
                      </Lamp>
                    ) : null}
                    {copy.mismatch && copy.valid ? (
                      <span className="mismatch" title={copy.problem}>
                        name ≠ dir
                      </span>
                    ) : null}
                  </span>
                );
              })}
            </div>
          );
        })}
      </div>
      <div className="field">
        <span className="micro">Size</span>
        <span className="value">
          {skill.lines} lines · {(skill.bytes / 1024).toFixed(1)} KB
        </span>
      </div>
    </>
  );
}
