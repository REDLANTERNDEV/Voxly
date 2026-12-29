import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import * as shared from "../src/index.js";

/**
 * `examples/` is read twice. Here the TypeScript compiler checks it against the
 * shared types, and `apps/native/contract` checks the desktop app's Rust types
 * against it. Neither side keeps a list of what to check: the compiler is asked
 * which events, fields and union members exist, and one that no example shows
 * is a failure that names it.
 */

type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

interface Examples {
  events: {
    serverToClient: Record<string, Json[]>;
    clientToServer: Record<string, { sent?: Json[]; answered?: Json[] }>;
  };
  requests: Record<string, { body?: Json[]; answer?: Json[] }>;
  rules: Record<string, { given: Json[]; answer: Json }[]>;
  /** What the desktop app has no copy of, and why. */
  elsewhere: { events: Record<string, string>; exports: Record<string, string[]> };
}

/** One place on the wire: its type, written in TypeScript, and every example of it. */
interface Place {
  label: string;
  type: string;
  values: Json[];
}

const read = (path: string) => readFileSync(fileURLToPath(new URL(`../../${path}`, import.meta.url)), "utf8");
const source = read("src/index.ts");
const load = (): Examples => ({
  events: JSON.parse(read("examples/events.json")),
  requests: JSON.parse(read("examples/requests.json")),
  rules: JSON.parse(read("examples/rules.json")),
  elsewhere: JSON.parse(read("examples/not-in-desktop.json"))
});

/** The compiler's own library files, which every compilation shares. */
const libraries = new Map<string, ts.SourceFile | undefined>();

/** Type-checks `check` as a file beside `index`. */
function compile(index: string, check: string) {
  const files: Record<string, string> = { "/index.ts": index, "/check.ts": check };
  const options: ts.CompilerOptions = {
    strict: true,
    noEmit: true,
    target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler,
    types: []
  };
  const host = ts.createCompilerHost(options);
  const { fileExists, readFile, getSourceFile } = host;
  host.fileExists = (path) => path in files || fileExists.call(host, path);
  host.readFile = (path) => files[path] ?? readFile.call(host, path);
  host.getSourceFile = (path, target) => {
    if (path in files) return ts.createSourceFile(path, files[path], target, true);
    if (!libraries.has(path)) libraries.set(path, getSourceFile.call(host, path, target));
    return libraries.get(path);
  };
  const program = ts.createProgram(["/check.ts"], options, host);
  return { program, checker: program.getTypeChecker(), file: (path: string) => program.getSourceFile(path)! };
}

const prelude = `
import type * as Shared from "./index";
type Handler = (...arguments_: never[]) => unknown;
/** An event's one argument that is not its acknowledgement; never, for an event that carries nothing. */
type Sent<Event extends Handler> = Exclude<Parameters<Event>[0], Handler | undefined>;
type Answered<Event extends Handler> = Parameters<Extract<Parameters<Event>[number], Handler>>[0];
`;

/** Members of an exported interface, by the name on the wire. */
function members(checker: ts.TypeChecker, index: ts.SourceFile, name: string) {
  const symbol = checker.getExportsOfModule(checker.getSymbolAtLocation(index)!).find((one) => one.name === name);
  assert.ok(symbol, `index.ts no longer exports ${name}`);
  return checker.getDeclaredTypeOfSymbol(symbol).getProperties();
}

/**
 * How an event is sent: what goes with it, and whether an answer is asked for.
 * The desktop app sends and receives one argument at most.
 */
function howSent(checker: ts.TypeChecker, event: ts.Symbol, answered: boolean) {
  const [signature] = checker.getTypeOfSymbol(event).getCallSignatures();
  const parameters = signature.getParameters().map((parameter) => {
    const type = checker.getNonNullableType(checker.getTypeOfSymbol(parameter));
    const declared = parameter.valueDeclaration as ts.ParameterDeclaration;
    return { acknowledges: type.getCallSignatures().length > 0, optional: checker.isOptionalParameter(declared) };
  });
  const carried = parameters.filter(({ acknowledges }) => !acknowledges);
  const acknowledged = carried.length < parameters.length;
  const name = `event "${event.name}"`;
  return [
    ...(carried.length > 1 ? [`${name} carries ${carried.length} arguments`] : []),
    ...(carried.some(({ optional }) => optional) ? [`${name} may be sent without its argument`] : []),
    ...(acknowledged && !answered ? [`${name} is acknowledged, and its example has no "answered"`] : []),
    ...(answered && !acknowledged ? [`${name} is not acknowledged, and its example has "answered"`] : [])
  ];
}

/** Both lists must hold the same names. */
function compareNames(what: string, inSource: string[], inExamples: string[]) {
  return [
    ...inSource.filter((name) => !inExamples.includes(name)).map((name) => `${what} "${name}" has no example`),
    ...inExamples
      .filter((name) => !inSource.includes(name))
      .map((name) => `${what} "${name}" has an example but is not in index.ts`)
  ];
}

/** A union member in as few words as tell it apart: `{ kind: "role" }`, not the whole object. */
function named(checker: ts.TypeChecker, type: ts.Type) {
  const literal = (one: ts.Type): boolean =>
    one.isUnion() ? one.types.every(literal) : Boolean(one.flags & ts.TypeFlags.Literal);
  const properties = checker.isArrayType(type) ? [] : checker.getPropertiesOfType(type);
  const tags = properties
    .map((property) => ({ name: property.name, type: checker.getTypeOfSymbol(property) }))
    .filter((property) => type.flags & (ts.TypeFlags.Object | ts.TypeFlags.Intersection) && literal(property.type))
    .map((property) => `${property.name}: ${checker.typeToString(property.type)}`);
  return tags.length > 0 ? `{ ${tags.join("; ")} }` : checker.typeToString(type);
}

const isBoolean = (type: ts.Type) => Boolean(type.flags & ts.TypeFlags.BooleanLike);

/** Whether `value` could be of `type`, to tell which member of a union an example shows. */
function fits(checker: ts.TypeChecker, type: ts.Type, value: Json | undefined): boolean {
  if (type.isUnion()) return type.types.some((one) => fits(checker, one, value));
  if (type.flags & ts.TypeFlags.Unknown) return true;
  if (type.flags & (ts.TypeFlags.Undefined | ts.TypeFlags.Void)) return value === undefined;
  if (type.flags & ts.TypeFlags.Null) return value === null;
  if (type.isStringLiteral() || type.isNumberLiteral()) return value === type.value;
  if (type.flags & ts.TypeFlags.BooleanLiteral) return String(value) === checker.typeToString(type);
  if (type.flags & ts.TypeFlags.String) return typeof value === "string";
  if (type.flags & ts.TypeFlags.Number) return typeof value === "number";
  if (type.flags & ts.TypeFlags.Boolean) return typeof value === "boolean";
  if (checker.isArrayType(type)) {
    const [element] = checker.getTypeArguments(type as ts.TypeReference);
    return Array.isArray(value) && value.every((one) => fits(checker, element, one));
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const properties = checker.getPropertiesOfType(type);
  const open = checker.getIndexInfosOfType(type).length > 0;
  return (
    properties.every((property) => fits(checker, checker.getTypeOfSymbol(property), value[property.name])) &&
    (open || Object.keys(value).every((key) => properties.some((property) => property.name === key)))
  );
}

/**
 * Everything a type allows that no example shows. A property counts where it is
 * declared, so one example of a `ChatMessage` serves every event that carries one.
 */
function uncovered(checker: ts.TypeChecker, places: { label: string; type: ts.Type; values: Json[] }[]) {
  const shown = new Map<string, { label: string; met: boolean }>();
  const need = (key: string, label: string, met: boolean) => {
    const known = shown.get(key);
    if (known) known.met ||= met;
    else shown.set(key, { label, met });
  };

  const visit = (type: ts.Type, values: Json[], key: string, label: string): void => {
    if (type.isUnion()) {
      // `boolean` is a union of its two values, and showing either will do.
      const both = type.types.filter(isBoolean).length === 2;
      if (both)
        need(
          `${key}|boolean`,
          `${label} is never boolean`,
          values.some((value) => typeof value === "boolean")
        );
      for (const one of type.types.filter((one) => !both || !isBoolean(one))) {
        // Whether an optional property is ever left out was asked where it is declared.
        if (one.flags & ts.TypeFlags.Undefined) continue;
        const own = values.filter((value) => fits(checker, one, value));
        const name = named(checker, one);
        need(`${key}|${name}`, `${label} is never ${name}`, own.length > 0);
        if (own.length > 0) visit(one, own, key, label);
      }
      return;
    }
    if (checker.isArrayType(type)) {
      const [element] = checker.getTypeArguments(type as ts.TypeReference);
      const elements = values.flatMap((value) => (Array.isArray(value) ? value : []));
      need(`${key}[]`, `${label} is always empty`, elements.length > 0);
      if (elements.length > 0) visit(element, elements, `${key}[]`, `${label}[]`);
      return;
    }
    if (type.flags & (ts.TypeFlags.Unknown | ts.TypeFlags.Any))
      need(`${key}|open`, `${label} is ${checker.typeToString(type)}, which no example can show`, false);
    if (!(type.flags & (ts.TypeFlags.Object | ts.TypeFlags.Intersection))) return;
    // To the server a signal is opaque. What the peers put in it is shown as `PeerSignal`.
    if (checker.getIndexInfosOfType(type).length > 0 && type.aliasSymbol?.name !== "RtcSignal")
      need(`${key}|open`, `${label} allows any other field, which no example can show`, false);
    const objects = values as { [key: string]: Json }[];
    for (const property of checker.getPropertiesOfType(type)) {
      const [declared] = property.declarations ?? [];
      assert.ok(declared, `${label}.${property.name} has no declaration`);
      const owner = declared.parent;
      const at = `${ts.isInterfaceDeclaration(owner) ? owner.name.text : label}.${property.name}`;
      const id = `${declared.getSourceFile().fileName}:${declared.pos}`;
      const own = objects.filter((value) => property.name in value).map((value) => value[property.name]);
      need(`${id}|present`, `${at} is in no example`, own.length > 0);
      if (property.flags & ts.SymbolFlags.Optional)
        need(`${id}|absent`, `${at} is optional, and no example leaves it out`, own.length < objects.length);
      if (own.length > 0) visit(checker.getTypeOfSymbol(property), own, id, at);
    }
  };

  for (const { label, type, values } of places) {
    need(label, `${label} has no example`, values.length > 0);
    visit(type, values, label, label);
  }
  return [...shown.values()].filter(({ met }) => !met).map(({ label }) => label);
}

/** Every name reached from what the desktop app shares, by reading declarations. */
function reached(index: ts.SourceFile, rules: string[], skippedEvents: string[]) {
  const declarations = new Map<string, ts.Node>();
  for (const statement of index.statements) {
    if (ts.isInterfaceDeclaration(statement) || ts.isTypeAliasDeclaration(statement))
      declarations.set(statement.name.text, statement);
    else if (ts.isFunctionDeclaration(statement) && statement.name) declarations.set(statement.name.text, statement);
  }
  const found = new Set<string>();
  const follow = (node: ts.Node) => {
    if (ts.isPropertySignature(node) && ts.isStringLiteral(node.name) && skippedEvents.includes(node.name.text)) return;
    if (ts.isIdentifier(node) && !found.has(node.text) && declarations.has(node.text)) enter(node.text);
    ts.forEachChild(node, follow);
  };
  const enter = (name: string) => {
    found.add(name);
    const declaration = declarations.get(name);
    if (declaration) ts.forEachChild(declaration, follow);
  };
  for (const root of ["ServerToClientEvents", "ClientToServerEvents", "DesktopRequests", "PeerSignal", ...rules])
    enter(root);
  return found;
}

/** Everything about which `index.ts` and the examples disagree, in words that name it. */
function drift(index: string, { events, requests, rules, elsewhere }: Examples) {
  const skipped = Object.keys(elsewhere.events);
  const quote = JSON.stringify;
  const event = (map: string, name: string) => `Shared.${map}[${quote(name)}]`;
  const places: Place[] = [
    ...Object.entries(events.serverToClient).map(([name, values]) => ({
      label: name,
      type: `Sent<${event("ServerToClientEvents", name)}>`,
      values
    })),
    ...Object.entries(events.clientToServer).flatMap(([name, { sent, answered }]) => [
      { label: name, type: `Sent<${event("ClientToServerEvents", name)}>`, values: sent ?? [] },
      { label: `${name} answer`, type: `Answered<${event("ClientToServerEvents", name)}>`, values: answered ?? [] }
    ]),
    ...Object.entries(requests).flatMap(([route, { body, answer }]) => [
      ...(body
        ? [{ label: `${route} body`, type: `Shared.DesktopRequests[${quote(route)}]["body"]`, values: body }]
        : []),
      { label: `${route} answer`, type: `Shared.DesktopRequests[${quote(route)}]["answer"]`, values: answer ?? [] }
    ]),
    ...Object.entries(rules).flatMap(([name, cases]) => [
      ...cases[0].given.map((_, position) => ({
        label: `${name} argument ${position + 1}`,
        type: `Parameters<typeof Shared.${name}>[${position}]`,
        values: cases.map(({ given }) => given[position])
      })),
      { label: `${name} answer`, type: `ReturnType<typeof Shared.${name}>`, values: cases.map(({ answer }) => answer) }
    ]),
    {
      label: "rtc:signal signal",
      type: "Shared.PeerSignal",
      values: [
        ...(events.serverToClient["rtc:signal"] ?? []),
        ...(events.clientToServer["rtc:signal"]?.sent ?? [])
      ].map((payload) => (payload as { signal: Json }).signal)
    }
  ];

  // One declaration a line, so that a complaint's line says which example it is about.
  const lines = prelude.split("\n");
  const owners = new Map<number, string>();
  places.forEach(({ label, type, values }, place) => {
    lines.push(`declare const place${place}: ${type};`);
    values.forEach((value, number) => {
      owners.set(lines.length, `${label}, example ${number + 1}`);
      lines.push(`export const example${place}_${number}: ${type} = ${quote(value)};`);
    });
  });
  const { program, checker, file } = compile(index, lines.join("\n"));
  const [shape, check] = [file("/index.ts"), file("/check.ts")];

  const names = (map: string) => members(checker, shape, map).map((member) => member.name);
  const wire = [...names("ServerToClientEvents"), ...names("ClientToServerEvents")];
  const listed = (map: string, examples: object) =>
    compareNames(
      "event",
      names(map).filter((name) => !skipped.includes(name)),
      Object.keys(examples)
    );
  const missing = [
    ...listed("ServerToClientEvents", events.serverToClient),
    ...listed("ClientToServerEvents", events.clientToServer),
    ...skipped.filter((name) => !wire.includes(name)).map((name) => `event "${name}" is not in index.ts any more`),
    ...compareNames("route", names("DesktopRequests"), Object.keys(requests)),
    ...members(checker, shape, "DesktopRequests")
      .filter((route) => checker.getTypeOfSymbol(route).getProperty("body") && !requests[route.name]?.body)
      .map((route) => `route "${route.name}" has no example of its body`)
  ];
  const sent = (map: string, answered: (name: string) => boolean) =>
    members(checker, shape, map)
      .filter(({ name }) => !skipped.includes(name))
      .flatMap((one) => howSent(checker, one, answered(one.name)));
  const functions = checker.getExportsOfModule(checker.getSymbolAtLocation(shape)!);
  if (missing.length === 0)
    missing.push(
      ...sent("ServerToClientEvents", () => false),
      ...sent("ClientToServerEvents", (name) => "answered" in events.clientToServer[name]),
      ...Object.entries(rules).flatMap(([name, cases]) => {
        const rule = functions.find((one) => one.name === name);
        const [signature] = rule ? checker.getTypeOfSymbol(rule).getCallSignatures() : [];
        if (!signature) return [`rule "${name}" is not in index.ts any more`];
        const takes = signature.getParameters().length;
        return cases.every(({ given }) => given.length === takes)
          ? []
          : [`rule "${name}" takes ${takes} arguments, and a case gives another number`];
      })
    );
  // Types of what does not exist only repeat the same news.
  if (missing.length > 0) return missing;

  const wrong = ts.getPreEmitDiagnostics(program).map((one) => {
    const line = one.file && one.start !== undefined ? one.file.getLineAndCharacterOfPosition(one.start).line : -1;
    const owner = (one.file === check && owners.get(line)) || one.file?.fileName;
    const message = ts.flattenDiagnosticMessageText(one.messageText, " ").replace(/'"([^"]*)"'/g, "'$1'");
    return `${owner}: ${message}`;
  });

  const typed = check.statements
    .filter(ts.isVariableStatement)
    .flatMap((statement) => [...statement.declarationList.declarations])
    .filter((one) => one.name.getText().startsWith("place"))
    .map((one, place) => ({ ...places[place], type: checker.getTypeAtLocation(one.name) }))
    // An event that carries nothing, or is not acknowledged, has nothing to show.
    .filter(({ type }) => !(type.flags & (ts.TypeFlags.Never | ts.TypeFlags.Undefined)));

  // Constants are left out: they are limits and lists, not shapes on the wire.
  const everything = checker
    .getExportsOfModule(checker.getSymbolAtLocation(shape)!)
    .filter((one) => one.flags & (ts.SymbolFlags.Type | ts.SymbolFlags.Function))
    .map((one) => one.name);
  const copied = reached(shape, Object.keys(rules), skipped);
  const left = Object.values(elsewhere.exports).flat();
  const unplaced = [
    ...everything
      .filter((name) => !copied.has(name) && !left.includes(name))
      .map((name) => `"${name}" is exported, and neither has an example nor is listed in not-in-desktop.json`),
    ...left
      .filter((name) => !everything.includes(name) || copied.has(name))
      .map((name) => `"${name}" does not belong in not-in-desktop.json any more`)
  ];
  return [...wrong, ...uncovered(checker, typed), ...unplaced];
}

describe("examples of the wire", () => {
  it("shows every event, field and union member the desktop app shares, and nothing else", () => {
    assert.deepEqual(drift(source, load()), []);
  });
});

describe("the rules every peer applies alike", () => {
  const table = load().rules;
  for (const [name, cases] of Object.entries(table)) {
    it(`${name} answers as the table says`, () => {
      const rule = shared[name as keyof typeof shared] as unknown as (...given: Json[]) => Json;
      for (const { given, answer } of cases) assert.deepEqual(rule(...given), answer, JSON.stringify(given));
    });
  }
});

describe("a change on this side only", () => {
  /** What the check says once `from` reads `to` in `index.ts`. */
  const after = (from: string, to: string) => {
    assert.ok(source.includes(from), `index.ts no longer contains ${from}`);
    return drift(source.replace(from, to), load()).join("\n");
  };

  it("names a field that is gone, renamed or new", () => {
    assert.match(after("viewerInVoiceRoom: boolean;", ""), /voice:snapshot, example 1: .*'viewerInVoiceRoom'/);
    assert.match(after("callLengthMs?:", "callLength?:"), /voice:snapshot, example 1: .*'callLengthMs'/);
    assert.match(after("viewerInVoiceRoom: boolean;", "$& muted: boolean;"), /voice:snapshot, .*'muted'/);
    assert.match(after("callLengthMs?: number;", "$& topic?: string;"), /VoiceSnapshot\.topic is in no example/);
    assert.match(
      after("nickname: string;\n  role: UserRole;\n  bannedAt", "role: UserRole;\n  bannedAt"),
      /'nickname'/
    );
  });

  it("names a field whose presence or emptiness changed", () => {
    assert.match(after("mediaInstanceId?: string;", "mediaInstanceId: string;"), /'mediaInstanceId'/);
    assert.match(after("pinnedAt: string | null;", "pinnedAt?: string | null;"), /ChatMessage\.pinnedAt is optional/);
    assert.match(
      after("name: string;\n  kind: RoomKind;", "name: string | null;\n  kind: RoomKind;"),
      /name is never null/
    );
  });

  it("names an event that is gone, renamed or new", () => {
    const renamed = after('"voice:forceLeave":', '"voice:removed":');
    assert.match(renamed, /event "voice:removed" has no example/);
    assert.match(renamed, /event "voice:forceLeave" has an example but is not in index\.ts/);
    assert.match(after('"voice:leave": (roomId: string) => void;', ""), /event "voice:leave" has an example but/);
    assert.match(
      after('"voice:leave": (roomId: string) => void;', '$& "voice:raiseHand": () => void;'),
      /event "voice:raiseHand" has no example/
    );
    assert.match(after('"music:publish":', '"music:tell":'), /event "music:publish" is not in index\.ts any more/);
  });

  it("names an event whose arguments or acknowledgement changed", () => {
    const move = '"voice:moveTo": (payload: { roomId: string }) => void;';
    const leave = '"voice:leave": (roomId: string) => void;';
    assert.match(
      after(move, '"voice:moveTo": (payload: { roomId: string }, ack: (done: { ok: true }) => void) => void;'),
      /event "voice:moveTo" is acknowledged/
    );
    assert.match(
      after(leave, '"voice:leave": (roomId: string, reason: string) => void;'),
      /event "voice:leave" carries 2 arguments/
    );
    assert.match(
      after(leave, '"voice:leave": (roomId?: string) => void;'),
      /event "voice:leave" may be sent without its argument/
    );
    assert.match(
      after(leave, '"voice:leave": (roomId: string, ack: () => void) => void;'),
      /event "voice:leave" is acknowledged, and its example has no "answered"/
    );
    assert.match(
      after('"connection:probe": (ack: () => void) => void;', '"connection:probe": () => void;'),
      /event "connection:probe" is not acknowledged, and its example has "answered"/
    );
  });

  it("names a type that grew wider, and a rule that asks for more", () => {
    assert.match(after("callLengthMs?: number;", "callLengthMs?: number | boolean;"), /callLengthMs is never boolean/);
    assert.match(after("callLengthMs?: number;", "callLengthMs?: unknown;"), /callLengthMs is unknown/);
    assert.match(after("callLengthMs?: number;", "$& [more: string]: unknown;"), /snapshot allows any other field/);
    assert.match(
      after("signalingState: VoiceSignalingState,", "$& attempt: number,"),
      /rule "shouldIgnoreIncomingOffer" takes 5 arguments/
    );
  });

  it("names a union member that is gone or new", () => {
    assert.match(after('| "room_deleted"', ""), /voice:forceLeave, example 5: .*'room_deleted'/);
    assert.match(after('| "room_deleted"', '$& | "room_full"'), /reason is never "room_full"/);
    assert.match(after('{ kind: "leave" }', '{ kind: "leave" } | { kind: "shuffle" }'), /never \{ kind: "shuffle" \}/);
    assert.match(after('error: "not_in_voice_room" |', 'error: "afk" | "not_in_voice_room" |'), /never "afk"/);
    assert.match(
      after("| RtcIceRestartRequest;", '| RtcIceRestartRequest | { type: "mute-request" };'),
      /never \{ type: "mute-request" \}/
    );
    assert.match(after("[15, 30, 60, 120, 240]", "[15, 30, 60, 120, 240, 480]"), /afkTimeoutMinutes is never 480/);
  });

  it("names a route, a type or a rule nobody has decided about", () => {
    assert.match(after('"GET /api/me":', '"GET /api/you":'), /route "GET \/api\/you" has no example/);
    assert.match(
      after("export interface MemberProfile", "export interface Poll { id: string }\n$&"),
      /"Poll" is exported/
    );
    assert.match(
      after("export function validMentionRanges", "export function shouldRing() { return true; }\n$&"),
      /"shouldRing" is exported/
    );
    assert.match(after("export interface MemberProfile", "interface MemberProfile"), /"MemberProfile" does not belong/);
  });
});

it("states the contract version this source has", () => {
  const statements = load().requests["GET /api/config"].answer as { contractVersion?: number }[];
  assert.deepEqual(
    statements.map((statement) => statement.contractVersion),
    // The others show an Installation that states none.
    [shared.contractVersion, undefined, undefined]
  );
});
