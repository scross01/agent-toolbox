import type { ReactNode } from "react";

/// A small markdown renderer for a `SKILL.md`. It builds React elements rather
/// than an HTML string, so a skill's own text cannot inject markup. It covers
/// what skills actually use: headings, paragraphs, lists, fenced code, quotes,
/// rules and the inline forms code, bold, italic and links. Anything else stays
/// the text it is.

// Only `*` marks emphasis: `_` is a common character in skill names and file
// names, so an underscore form would italicise words a writer never styled.
function renderInline(text: string, keyPrefix: string): ReactNode[] {
  const out: ReactNode[] = [];
  const pattern = /(`[^`]+`|\*\*[^*]+\*\*|\*[^*\n]+\*|\[[^\]]+\]\([^)\s]+\))/g;
  let last = 0;
  let match: RegExpExecArray | null;
  let index = 0;
  while ((match = pattern.exec(text)) !== null) {
    if (match.index > last) out.push(text.slice(last, match.index));
    const token = match[0];
    const key = `${keyPrefix}-${index}`;
    index += 1;
    if (token.startsWith("`")) {
      out.push(
        <code className="md-code" key={key}>
          {token.slice(1, -1)}
        </code>,
      );
    } else if (token.startsWith("**")) {
      out.push(<strong key={key}>{token.slice(2, -2)}</strong>);
    } else if (token.startsWith("[")) {
      const split = token.indexOf("](");
      const label = token.slice(1, split);
      const href = token.slice(split + 2, -1);
      out.push(
        <a key={key} href={href} target="_blank" rel="noreferrer">
          {label}
        </a>,
      );
    } else {
      out.push(<em key={key}>{token.slice(1, -1)}</em>);
    }
    last = match.index + token.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

const HEADING = /^(#{1,6})\s+(.*)$/;
const BULLET = /^\s*[-*+]\s+(.*)$/;
const ORDERED = /^\s*\d+[.)]\s+(.*)$/;
const RULE = /^\s*([-*_])\1{2,}\s*$/;

function isBlockStart(line: string): boolean {
  return (
    line.trim() === "" ||
    line.startsWith("```") ||
    HEADING.test(line) ||
    BULLET.test(line) ||
    ORDERED.test(line) ||
    RULE.test(line) ||
    line.startsWith(">")
  );
}

export function Markdown({ text }: { text: string }) {
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const blocks: ReactNode[] = [];
  let index = 0;

  while (index < lines.length) {
    const line = lines[index];
    const key = `b${index}`;

    if (line.trim() === "") {
      index += 1;
      continue;
    }

    if (line.startsWith("```")) {
      const language = line.slice(3).trim();
      const body: string[] = [];
      index += 1;
      while (index < lines.length && !lines[index].startsWith("```")) {
        body.push(lines[index]);
        index += 1;
      }
      index += 1;
      blocks.push(
        <pre className="md-pre" key={key}>
          {language ? <span className="md-lang">{language}</span> : null}
          <code>{body.join("\n")}</code>
        </pre>,
      );
      continue;
    }

    const heading = HEADING.exec(line);
    if (heading) {
      const level = Math.min(heading[1].length, 4);
      const Tag = `h${level}` as "h1" | "h2" | "h3" | "h4";
      blocks.push(
        <Tag className={`md-h md-h${level}`} key={key}>
          {renderInline(heading[2], key)}
        </Tag>,
      );
      index += 1;
      continue;
    }

    if (RULE.test(line)) {
      blocks.push(<hr className="md-rule" key={key} />);
      index += 1;
      continue;
    }

    if (line.startsWith(">")) {
      const quote: string[] = [];
      while (index < lines.length && lines[index].startsWith(">")) {
        quote.push(lines[index].replace(/^>\s?/, ""));
        index += 1;
      }
      blocks.push(
        <blockquote className="md-quote" key={key}>
          {renderInline(quote.join(" "), key)}
        </blockquote>,
      );
      continue;
    }

    if (BULLET.test(line) || ORDERED.test(line)) {
      const ordered = ORDERED.test(line);
      const items: string[] = [];
      while (index < lines.length) {
        const candidate = lines[index];
        const item = (ordered ? ORDERED : BULLET).exec(candidate);
        if (item) {
          items.push(item[1]);
          index += 1;
          continue;
        }
        // An indented line continues the item above it.
        if (items.length > 0 && /^\s{2,}\S/.test(candidate)) {
          items[items.length - 1] += ` ${candidate.trim()}`;
          index += 1;
          continue;
        }
        break;
      }
      const ListTag = ordered ? "ol" : "ul";
      blocks.push(
        <ListTag className="md-list" key={key}>
          {items.map((item, itemIndex) => (
            <li key={`${key}-${itemIndex}`}>{renderInline(item, `${key}-${itemIndex}`)}</li>
          ))}
        </ListTag>,
      );
      continue;
    }

    const paragraph: string[] = [];
    while (index < lines.length && !isBlockStart(lines[index])) {
      paragraph.push(lines[index].trim());
      index += 1;
    }
    blocks.push(
      <p className="md-p" key={key}>
        {renderInline(paragraph.join(" "), key)}
      </p>,
    );
  }

  return <div className="md">{blocks}</div>;
}
