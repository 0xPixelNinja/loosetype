import { lineOf } from "./files.mjs";

const TYPES = "feat|fix|docs|refactor|perf|test|build|ci|chore";
const SUBJECT = new RegExp(`^(${TYPES})(\\([a-z0-9-]+\\))?!?: [^\\sA-Z].*[^.\\s]$`);

/** Problems with a commit message, following CONTRIBUTING.md. */
export function commitProblems(message) {
  const lines = message.split("\n").filter((line) => !line.startsWith("#"));
  const subject = lines[0] ?? "";
  if (/^(Merge|Revert) /.test(subject)) return [];
  const problems = [];
  if (!SUBJECT.test(subject)) {
    problems.push(`"${subject}" is not "type(scope): what changed" in lower case, no full stop`);
  }
  if (subject.length > 72) problems.push(`the first line has ${subject.length} characters, 72 at most`);
  if (lines[1]?.trim()) problems.push("the second line must be empty");
  if (/^[a-z]+(\([a-z0-9-]+\))?!:/.test(subject) && !/^BREAKING CHANGE: /m.test(message)) {
    problems.push("a breaking change needs a BREAKING CHANGE: line");
  }
  return problems;
}

const SECRETS = [
  ["private key", /-----BEGIN [A-Z ]*PRIVATE KEY-----/g],
  ["AWS key", /\b(?:AKIA|ASIA)[A-Z0-9]{16}\b/g],
  ["GitHub token", /\b(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{60,})/g],
  ["Hugging Face token", /\bhf_[A-Za-z0-9]{30,}/g],
  ["Google key", /\bAIza[A-Za-z0-9_-]{35}/g],
  ["Slack token", /\bxox[abprs]-[A-Za-z0-9-]{10,}/g],
  ["npm token", /\bnpm_[A-Za-z0-9]{36}/g],
  ["API key", /\bsk[-_][A-Za-z0-9_-]{24,}/g],
  ["Sentry address", /https:\/\/[0-9a-f]{32}@[a-z0-9.-]+\/\d+/g],
  ["minisign key", /\bRWRT[A-Za-z0-9+/]{40,}/g],
  [
    "password or key",
    /(?:password|passwd|secret|api[_-]?key|access[_-]?token|private[_-]?key)["']?\s*[:=]\s*["'][A-Za-z0-9+/=_-]{16,}["']/gi,
  ],
];
const FORBIDDEN =
  /(^|\/)\.env(\.(?!example$)[^/]*)?$|\.(pem|key|p12|pfx|cer|keystore|sqlite|wav|flac|mp3|m4a|ogg|opus|onnx|gguf|exe|msi|dmg|dmp)$/i;
const MAX_BYTES = 1_000_000;

export function secretProblems({ path, bytes }) {
  const problems = [];
  if (FORBIDDEN.test(path)) problems.push(`${path}: this kind of file is not allowed`);
  if (bytes.length > MAX_BYTES) problems.push(`${path}: larger than 1 MB`);
  const text = bytes.toString("latin1");
  for (const [name, pattern] of SECRETS) {
    for (const match of text.matchAll(pattern)) {
      problems.push(`${path}:${lineOf(text, match.index)}: looks like a ${name}`);
    }
  }
  return problems;
}

/** The value of `Private` must not be opened inside a logging or printing macro. */
export function logProblems({ path, bytes }) {
  if (!path.endsWith(".rs") || path === "crates/testkit/tests/marker.rs") return [];
  const text = bytes.toString("utf8");
  const problems = [];
  const call =
    /\b(?:trace|debug|info|warn|error|event|span|println|eprintln|print|eprint|panic)!\s*\(/g;
  for (const match of text.matchAll(call)) {
    let depth = 1;
    let end = match.index + match[0].length;
    while (depth > 0 && end < text.length) {
      if (text[end] === "(") depth += 1;
      if (text[end] === ")") depth -= 1;
      end += 1;
    }
    if (/\.(expose|into_inner|detail)\(\)/.test(text.slice(match.index, end))) {
      problems.push(`${path}:${lineOf(text, match.index)}: private text in a log or message`);
    }
  }
  return problems;
}

const SIDE = "(?:left|right)";
const CSS = new RegExp(
  [
    `(?:^|[\\s;{])(?:margin|padding|border|scroll-margin|scroll-padding|inset)-${SIDE}(?:-[a-z]+)?\\s*:`,
    `(?:^|[\\s;{])${SIDE}\\s*:`,
    `(?:^|[\\s;{])border-(?:top|bottom)-${SIDE}-radius\\s*:`,
    `(?:^|[\\s;{])(?:float|clear|text-align|caption-side)\\s*:\\s*${SIDE}\\b`,
  ].join("|"),
);
const STYLE_PROP = new RegExp(
  `\\b(?:margin|padding|border|scrollMargin|scrollPadding)(?:Left|Right)[A-Za-z]*\\b|\\bborder(?:Top|Bottom)(?:Left|Right)Radius\\b|textAlign:\\s*["']${SIDE}["']|[{,]\\s*${SIDE}:\\s*(?:\\d|["'\`])`,
);

/** Only logical sides, so that every screen mirrors. `physical: why` on the line allows one. */
export function sideProblems({ path, bytes }) {
  const inScreens = path.startsWith("app/ui/") && !path.startsWith("app/ui/generated/");
  const pattern = path.endsWith(".css") ? CSS : /\.tsx?$/.test(path) ? STYLE_PROP : undefined;
  if (!inScreens || !pattern) return [];
  return bytes
    .toString("utf8")
    .split("\n")
    .flatMap((line, index) =>
      pattern.test(line) && !/physical: \S/.test(line)
        ? [`${path}:${index + 1}: use a logical side (inline-start, inline-end)`]
        : [],
    );
}

export function pinProblems({ path, bytes }) {
  const text = bytes.toString("utf8");
  if (path === "Cargo.lock") {
    return text
      .split("[[package]]")
      .filter((entry) => /^name = "tinyasr/m.test(entry))
      .filter((entry) => entry.includes("source = "))
      .map(() => "Cargo.lock: tinyasr must be our copy in third_party, never crates.io");
  }
  if (path.startsWith(".github/")) {
    return [...text.matchAll(/uses:\s*(\S+)/g)]
      .filter(([, action]) => !action.startsWith("./") && !/@[0-9a-f]{40}$/.test(action))
      .map(([, action]) => `${path}: ${action} is not pinned to a commit`);
  }
  if (path === "app/package.json") {
    const { dependencies, devDependencies } = JSON.parse(text);
    return Object.entries({ ...dependencies, ...devDependencies })
      .filter(([, version]) => !/^\d+\.\d+\.\d+$/.test(version))
      .map(([name, version]) => `${path}: ${name} ${version} is not an exact version`);
  }
  return [];
}

/** What an empty part holds: its description, a system condition and an empty `main`. */
const EMPTY_LINE = /^(\/\/!.*|#!\[cfg\(.*\)\]|fn main\(\) \{\}|)$/;
const isEmptyPart = (source) => source.split("\n").every((line) => EMPTY_LINE.test(line));

/** A part that has code must use the shared lints, which refuse unused dependencies. */
export function lintProblems({ path, bytes }, _index, files) {
  const part = path.match(/^((?:crates|workers|tools)\/[^/]+|app\/src-tauri)\/Cargo\.toml$/)?.[1];
  if (!part || /^\[lints\]\r?\nworkspace = true$/m.test(bytes.toString("utf8"))) return [];
  const filled = files.some(
    (file) =>
      file.path.startsWith(`${part}/`) &&
      file.path.endsWith(".rs") &&
      !isEmptyPart(file.bytes.toString("utf8")),
  );
  return filled ? [`${path}: has code, so its lints must be "workspace = true"`] : [];
}
