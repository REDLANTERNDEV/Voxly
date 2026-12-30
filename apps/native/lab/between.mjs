/**
 * Stands between a real server and everybody who uses it, on this computer alone. Browsers
 * pass through untouched. What Voxly Preview sends and gets can be cut off, held back, or
 * led over routes that can be lost.
 */
import { createSocket } from "node:dgram";
import { createServer, request as ask } from "node:http";
import { connect } from "node:net";
import WebSocket, { WebSocketServer } from "ws";

/** A route as an offer, an answer or a signal of its own names it. */
const ROUTE = /(candidate:\S+ \d+ )(\S+)( \d+ )(\S+) (\d+)( typ (\w+))/i;
/** The realtime connection of Voxly Preview is the only one that says nothing of its program. */
const isNative = ({ headers }) => !headers["user-agent"] || headers["user-agent"].includes("VoxlyPreview");

export class Between {
  #back;
  #sockets = new Set();
  #routes = new Set();
  #held;
  #isCut = false;
  #leads;

  /** With `leads`, voice goes over routes of its own, so that they can be lost. */
  constructor({ front, back, leads = false }) {
    this.#back = back;
    this.#leads = leads;
    this.server = createServer((request, response) => this.#pass(request, response));
    this.server.on("upgrade", (request, socket, head) => this.#open(request, socket, head));
    this.ready = new Promise((done) => this.server.listen(front, "127.0.0.1", done));
  }

  #pass(request, response) {
    if (this.#isCut && isNative(request)) return void request.socket.destroy();
    const { headers, method, url } = request;
    const passed = ask({ port: this.#back, host: "127.0.0.1", method, path: url, headers }, (answer) => {
      response.writeHead(answer.statusCode, answer.headers);
      answer.pipe(response);
    });
    passed.on("error", () => response.destroy());
    request.pipe(passed);
  }

  #open(request, socket, head) {
    if (!isNative(request)) return this.#pipe(request, socket, head);
    if (this.#isCut) return void socket.destroy();
    const { origin, cookie } = request.headers;
    const server = new WebSocket(`ws://127.0.0.1:${this.#back}${request.url}`, {
      headers: { origin, cookie },
      perMessageDeflate: false
    });
    server.on("error", (error) => {
      if (process.env.VERBOSE) console.log("  between:", error.message);
      socket.destroy();
    });
    server.once("open", () => {
      new WebSocketServer({ noServer: true }).handleUpgrade(request, socket, head, (native) => {
        this.#sockets.add(native);
        const link = (from, to, way) => {
          from.on("message", (data) => this.#message(String(data), to, way));
          from.on("error", () => to.terminate());
          from.on("close", () => {
            this.#sockets.delete(native);
            to.terminate();
          });
        };
        link(server, native, "in");
        link(native, server, "out");
      });
    });
  }

  #pipe(request, socket, head) {
    const lines = [`${request.method} ${request.url} HTTP/1.1`];
    const { rawHeaders } = request;
    for (let index = 0; index < rawHeaders.length; index += 2) {
      lines.push(`${rawHeaders[index]}: ${rawHeaders[index + 1]}`);
    }
    const passed = connect(this.#back, "127.0.0.1", () => passed.write(`${lines.join("\r\n")}\r\n\r\n`));
    const end = () => {
      socket.destroy();
      passed.destroy();
    };
    for (const side of [socket, passed]) side.on("error", end).on("close", end);
    if (head.length) passed.write(head);
    socket.pipe(passed).pipe(socket);
  }

  async #message(text, to, way) {
    const event = /^42\d*(\["rtc:signal",.*)$/s.exec(text);
    if (!event) return void to.send(text);
    const payload = JSON.parse(event[1]);
    const { signal } = payload[1];
    if (this.#held) {
      this.#held.push({ way, type: signal.type, text, to });
      return;
    }
    if (this.#leads && !this.#lead(signal)) return;
    const start = text.slice(0, text.length - event[1].length);
    if (to.readyState === WebSocket.OPEN) to.send(start + JSON.stringify(payload));
  }

  /** Whether anything of the signal is left. */
  #lead(signal) {
    if (signal.sdp) {
      const lines = signal.sdp.split("\r\n").map((line) => (ROUTE.test(line) ? this.#rename(line) : line));
      signal.sdp = lines.filter((line) => line !== undefined).join("\r\n");
    }
    const route = signal.candidate?.candidate;
    if (!route) return true;
    signal.candidate.candidate = this.#rename(route);
    return signal.candidate.candidate !== undefined;
  }

  /** The same route over this program, or nothing for one that would go around it. */
  #rename(line) {
    const [, start, protocol, priority, address, port, type, kind] = ROUTE.exec(line);
    if (protocol.toLowerCase() !== "udp" || kind !== "host" || !/^[\d.]+$/.test(address)) return undefined;
    const front = freshPort();
    this.#route(front, address, Number(port));
    return line.replace(ROUTE, `${start}${protocol}${priority}127.0.0.1 ${front}${type}`);
  }

  #route(front, address, port) {
    const route = { isCut: false, sockets: [] };
    this.#routes.add(route);
    const socket = createSocket("udp4");
    route.sockets.push(socket);
    const backs = new Map();
    socket.on("error", () => {});
    socket.on("message", (packet, from) => {
      if (route.isCut) return;
      const key = `${from.address}:${from.port}`;
      let back = backs.get(key);
      if (!back) {
        back = createSocket("udp4");
        back.on("error", () => {});
        back.on("message", (answer) => route.isCut || socket.send(answer, from.port, from.address));
        backs.set(key, back);
        route.sockets.push(back);
      }
      back.send(packet, port, address);
    });
    socket.bind(front, "127.0.0.1");
  }

  /** Every way there is now leads nowhere. New ones do. */
  loseRoutes() {
    for (const route of this.#routes) route.isCut = true;
  }

  /** Voxly Preview reaches no server. Everybody else does. */
  cut() {
    this.#isCut = true;
    for (const socket of this.#sockets) socket.terminate();
  }

  mend() {
    this.#isCut = false;
  }

  hold() {
    this.#held = [];
  }

  /** Lets everything go in its order, and says what it was. */
  release() {
    const held = this.#held;
    this.#held = undefined;
    for (const { text, to, way } of held) void this.#message(text, to, way);
    return held.map(({ way, type }) => `${way} ${type}`);
  }

  get held() {
    return this.#held.map(({ way, type }) => `${way} ${type}`);
  }

  close() {
    for (const { sockets } of this.#routes) for (const socket of sockets) socket.close();
    this.server.closeAllConnections();
    this.server.close();
  }
}

let last = 20_000 + Math.floor(Math.random() * 20_000);
/** A port has to be named before the socket has it. One that is taken is a route that fails. */
const freshPort = () => ++last;
