// SPDX-License-Identifier: GPL-3.0-only
import { Clipboard, View } from "nsh";
import { Text } from "../ui/localized";

type Block =
  | { kind: "p"; text: string }
  | { kind: "h"; level: number; text: string }
  | { kind: "li"; text: string }
  | { kind: "quote"; text: string }
  | { kind: "code"; lang: string; text: string }
  | { kind: "table"; rows: string[][] };

const KEYWORDS = new Set([
  "fn", "let", "mut", "pub", "use", "mod", "impl", "struct", "enum", "match", "if", "else", "return",
  "async", "await", "for", "while", "loop", "in", "true", "false", "self", "Self", "crate", "super",
  "const", "static", "type", "where", "trait", "move", "ref", "as", "break", "continue",
  "function", "var", "def", "class", "import", "from", "export", "new", "try", "catch", "throw",
  "and", "or", "not", "None", "null", "undefined", "interface", "extends",
  "strategy", "study", "indicator", "plot", "input",
]);

function parseBlocks(source: string): Block[] {
  const lines = source.replace(/\r\n/g, "\n").split("\n");
  const blocks: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (line.startsWith("```")) {
      const lang = line.slice(3).trim();
      const body: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].startsWith("```")) {
        body.push(lines[i]);
        i += 1;
      }
      blocks.push({ kind: "code", lang, text: body.join("\n") });
      i += 1;
      continue;
    }
    const heading = /^(#{1,3})\s+(.*)$/.exec(line);
    if (heading) {
      blocks.push({ kind: "h", level: heading[1].length, text: heading[2] });
      i += 1;
      continue;
    }
    if (/^\s*[-*]\s+/.test(line)) {
      blocks.push({ kind: "li", text: line.replace(/^\s*[-*]\s+/, "") });
      i += 1;
      continue;
    }
    if (line.startsWith("> ")) {
      blocks.push({ kind: "quote", text: line.slice(2) });
      i += 1;
      continue;
    }
    if (line.trim().startsWith("|") && line.includes("|")) {
      const rows: string[][] = [];
      while (i < lines.length && lines[i].trim().startsWith("|")) {
        const cells = lines[i]
          .split("|")
          .slice(1, -1)
          .map((cell) => cell.trim());
        if (!cells.every((cell) => /^:?-{3,}:?$/.test(cell))) rows.push(cells);
        i += 1;
      }
      if (rows.length) blocks.push({ kind: "table", rows });
      continue;
    }
    if (!line.trim()) {
      i += 1;
      continue;
    }
    const para = [line];
    i += 1;
    while (i < lines.length && lines[i].trim() && !lines[i].startsWith("```") && !/^(#{1,3})\s+/.test(lines[i]) && !/^\s*[-*]\s+/.test(lines[i]) && !lines[i].startsWith("> ") && !lines[i].trim().startsWith("|")) {
      para.push(lines[i]);
      i += 1;
    }
    blocks.push({ kind: "p", text: para.join("\n") });
  }
  return blocks;
}

function Inline(props: { text: string; class?: string }) {
  const parts = props.text.split(/(`[^`]+`|\*\*[^*]+\*\*)/g).filter(Boolean);
  return (
    <Text raw class={props.class ?? "text-[13px] leading-5 text-[#e8eef8]"}>
      {parts.map((part) => {
        if (part.startsWith("`") && part.endsWith("`")) {
          return <Text raw class="text-[12px] text-[#f0d48a]">{part.slice(1, -1)}</Text>;
        }
        if (part.startsWith("**") && part.endsWith("**")) {
          return <Text raw class="font-bold text-[#f4f7fb]">{part.slice(2, -2)}</Text>;
        }
        return part;
      })}
    </Text>
  );
}

function highlightLine(line: string) {
  return line.split(/(\s+|[{}()[\].,;:+\-*/=<>!&|])/g).filter((part) => part.length > 0).map((part) => {
    if (KEYWORDS.has(part)) return <Text raw class="text-[12px] text-[#7eb6ff]">{part}</Text>;
    if (/^["'].*["']$/.test(part)) return <Text raw class="text-[12px] text-[#f0d48a]">{part}</Text>;
    if (/^\d+(\.\d+)?$/.test(part)) return <Text raw class="text-[12px] text-[#9ad7c2]">{part}</Text>;
    if (part.startsWith("//") || part.startsWith("#")) return <Text raw class="text-[12px] text-[#7f8aa0]">{part}</Text>;
    return <Text raw class="text-[12px] text-[#d7e3f4]">{part}</Text>;
  });
}

function CodeBlock(props: { lang: string; text: string }) {
  return (
    <View class="my-1 border border-[#243656] bg-[#071526]">
      <View class="h-7 flex-row items-center justify-between border-b border-[#243656] px-2">
        <Text raw class="text-[11px] text-[#c9a45c]">{props.lang || "code"}</Text>
        <Text
          class="text-[11px] text-[#7eb6ff] hover:text-[#f0d48a]"
          accessibilityLabel="复制代码"
          onPress={() => void Clipboard.writeText(props.text)}
        >
          复制
        </Text>
      </View>
      <View class="px-2 py-2">
        {props.text.split("\n").map((line) => (
          <View class="min-h-[18px] flex-row flex-wrap">{highlightLine(line || " ")}</View>
        ))}
      </View>
    </View>
  );
}

export function MarkdownBody(props: { text: string }) {
  const blocks = parseBlocks(props.text || "");
  if (!blocks.length) return <Text raw class="text-[13px] text-[#8ea0b8]">{props.text}</Text>;
  return (
    <View class="gap-1">
      {blocks.map((block) => {
        if (block.kind === "code") return <CodeBlock lang={block.lang} text={block.text} />;
        if (block.kind === "h") {
          return <Inline text={block.text} class={`${block.level === 1 ? "text-[16px]" : "text-[14px]"} font-bold text-[#f0d48a]`} />;
        }
        if (block.kind === "li") {
          return (
            <View class="flex-row gap-2">
              <Text raw class="text-[13px] text-[#c9a45c]">•</Text>
              <Inline text={block.text} />
            </View>
          );
        }
        if (block.kind === "quote") {
          return (
            <View class="border-l-2 border-[#3d7ccc] pl-2">
              <Inline text={block.text} class="text-[13px] text-[#b7c6da]" />
            </View>
          );
        }
        if (block.kind === "table") {
          return (
            <View class="my-1 border border-[#243656]">
              {block.rows.map((row, rowIndex) => (
                <View class={`flex-row border-b border-[#243656] ${rowIndex === 0 ? "bg-[#122744]" : "bg-[#0b1a33]"}`}>
                  {row.map((cell) => (
                    <View class="min-w-0 flex-1 px-2 py-1">
                      <Inline text={cell} class={`text-[12px] ${rowIndex === 0 ? "font-bold text-[#f0d48a]" : "text-[#e8eef8]"}`} />
                    </View>
                  ))}
                </View>
              ))}
            </View>
          );
        }
        return <Inline text={block.text} />;
      })}
    </View>
  );
}
