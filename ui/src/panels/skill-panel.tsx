import { useState } from "react";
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
  redundantAgents,
  sortedAgents,
} from "../skill-parts";
import type { BuiltInSkill, Selection, Skill, Snapshot, View } from "../types";
import { agentName as agentNameIn } from "../view-shared";
import { FileActions } from "../file-actions";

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
  const agentName = (id: string) => agentNameIn(snapshot.agents, id);
  // A name in the panel goes where its row lives, as the rail would: select it
  // and open the view that holds it.
  const open = (next: Selection, view: View) => {
    onSelect(next);
    onNavigate(view);
  };
  // Hovering a redundant-symlink marker lights the agent it relates to in
  // that file's "Read by" list, so where the master copy is read from
  // is visible without chasing the names by eye. Keys carry the file, so
  // one group's marker never lights another group's chips.
  const [highlighted, setHighlighted] = useState<string[]>([]);
  const highlightKey = (file: string, id: string) => `${file}:${id}`;
  const agentChip = (id: string, file?: string) => (
    <button
      type="button"
      className={
        file && highlighted.includes(highlightKey(file, id))
          ? "agentchip highlighted"
          : "agentchip"
      }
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
                  <span className="micro">Read by</span>
                  {here.map((id) => agentChip(id, group.file))}
                  {offHere.length ? (
                    <span className="micro" style={{ color: "var(--lamp-attention)" }}>
                      off in {offHere.map(agentName).join(", ")}
                    </span>
                  ) : null}
                </span>
              ) : null}
              {!group.broken ? (
                <span className="fileactions-row">
                  <FileActions
                    file={group.file}
                    onShow={() => onViewManifest(group.file)}
                  />
                </span>
              ) : null}
              {group.elsewhere.map((copy) => {
                const kind = copyKind(copy);
                const offHere = offIn([copy]);
                const ids = sortedAgents(copy.agents, agentName);
                // An agent switched off loads neither copy, so it is not
                // loading twice; the rest already reach this file elsewhere
                // in the group, which makes this symlink redundant for them.
                const redundant = redundantAgents(group.copies, copy, agentName).filter(
                  (id) => !(skill.disabled_in ?? []).includes(id),
                );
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
                    {redundant.length ? (
                      <span
                        className="redundant"
                        role="note"
                        tabIndex={0}
                        title={`${redundant.map(agentName).join(", ")} already ${
                          redundant.length === 1 ? "reaches" : "reach"
                        } this file in place; the symlink adds nothing`}
                        onMouseEnter={() =>
                          setHighlighted(
                            redundant.map((id) => highlightKey(group.file, id)),
                          )
                        }
                        onMouseLeave={() => setHighlighted([])}
                        onFocus={() =>
                          setHighlighted(
                            redundant.map((id) => highlightKey(group.file, id)),
                          )
                        }
                        onBlur={() => setHighlighted([])}
                      >
                        redundant symlink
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

/// A skill a vendor ships, on a row with no install of that name: the same
/// questions the skills panel answers — who carries it, where it sits, what is
/// switched off — without copies, an install record or a state, none of which
/// exist for a skill that came with the agent.
///
/// Every vendor that carries the name gets its own block: one skill can be
/// shipped by two agents, and their directories and off-switches differ.
export function BuiltInSkillPanel({
  snapshot,
  builtIns,
  onSelect,
  onNavigate,
  onViewManifest,
}: {
  snapshot: Snapshot;
  builtIns: BuiltInSkill[];
  onSelect: (selection: Selection) => void;
  onNavigate: (view: View) => void;
  onViewManifest: (dir: string) => void;
}) {
  const agentName = (id: string) => agentNameIn(snapshot.agents, id);
  const description = builtIns.find((built) => built.description)?.description;
  const off = builtIns.filter((built) => built.disabled).length;
  return (
    <>
      <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
        <Lamp tone="faint" glyph="◇">
          Built in
        </Lamp>
        <span className="micro">
          ships with {builtIns.length === 1 ? "its agent" : `${builtIns.length} agents`} · not
          installed by you
        </span>
      </div>
      {description ? (
        <div className="field">
          <span className="micro">Description</span>
          <span className="value plain">{description}</span>
        </div>
      ) : null}
      <div className="field">
        <span className="micro">Shipped by</span>
        {builtIns.map((built) => (
          <div className="copyblock" key={`${built.agent}:${built.dir}`}>
            <span
              className="copykind"
              title="A skill the agent ships inside its own installation: an update replaces it."
            >
              <FileIcon />
              <span className="micro">Built in</span>
            </span>
            <span className="copyagents">
              <button
                type="button"
                className="agentchip"
                title={`Open ${agentName(built.agent)}`}
                onClick={() => {
                  onSelect({ kind: "agent", id: built.agent });
                  onNavigate("agents");
                }}
              >
                <AgentMark id={built.agent} size={11} />
                {agentName(built.agent)}
              </button>
              <span className="micro" style={{ color: "var(--ink-faint)" }}>
                {built.lines} lines · {(built.bytes / 1024).toFixed(1)} KB
              </span>
              {built.disabled ? (
                <span className="micro" style={{ color: "var(--lamp-attention)" }}>
                  off in the app
                </span>
              ) : null}
            </span>
            <span className="pathrow">
              <span className="value" style={{ flex: 1, minWidth: 0 }}>
                {built.dir}
              </span>
              <CopyPath text={built.dir} label="built-in directory" />
            </span>
            <span className="fileactions-row">
              <FileActions file={built.dir} onShow={() => onViewManifest(built.dir)} />
            </span>
          </div>
        ))}
      </div>
      {off > 0 ? (
        <div className="field">
          <span className="micro">Switched off</span>
          <span className="value plain">
            {off === builtIns.length
              ? "Every agent that ships it has it switched off in its own settings; the files stay."
              : `${off} of ${builtIns.length} agents have it switched off in their own settings; the files stay.`}
          </span>
        </div>
      ) : null}
      <div className="field">
        <span className="micro">Counted</span>
        <span className="value plain">
          Not in the installed total: it arrives with the agent, so there is no copy here and no
          install record to check.
        </span>
      </div>
    </>
  );
}
