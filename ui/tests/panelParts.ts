// Mounts parts of the 死活分析 panel without a browser: they run on the few element features they
// use, and the view and the command channel are the test's. Import a part dynamically after this.
import { registerHooks } from "node:module";
import type { CommandResult, TsumegoCommand } from "../src/contract/generated.ts";

const camel = (name: string) => name.slice(5).replace(/-(.)/g, (_, c: string) => c.toUpperCase());

export class Element extends EventTarget {
  tag: string;
  dataset: Record<string, string> = {};
  attributes = new Map<string, string>();
  classes = new Set<string>();
  children: Element[] = [];
  parentElement: Element | null = null;
  style: Record<string, string> = {};
  value = "";
  textContent = "";
  hidden = false;
  constructor(tag = "div") {
    super();
    this.tag = tag;
  }
  get className() { return [...this.classes].join(" "); }
  set className(names: string) { this.classes = new Set(names.split(" ").filter(Boolean)); }
  classList = {
    add: (name: string) => void this.classes.add(name),
    toggle: (name: string, on: boolean) => void (on ? this.classes.add(name) : this.classes.delete(name)),
    remove: (name: string) => void this.classes.delete(name),
    contains: (name: string) => this.classes.has(name),
  };
  get outerHTML() { return ""; }
  setAttribute(name: string, value: string) { this.attributes.set(name, value); }
  set step(value: string) { this.setAttribute("step", value); }
  getAttribute(name: string) {
    if (name === "hidden") return this.hidden ? "" : null;
    return (name.startsWith("data-") ? this.dataset[camel(name)] : this.attributes.get(name)) ?? null;
  }
  removeAttribute(name: string) { this.attributes.delete(name); }
  append(...items: Element[]) { this.put(this.children.length, items); }
  prepend(...items: Element[]) { this.put(0, items); }
  after(...items: Element[]) { this.parentElement?.put(this.parentElement.children.indexOf(this) + 1, items); }
  before(...items: Element[]) { this.parentElement?.put(this.parentElement.children.indexOf(this), items); }
  replaceChildren(...items: Element[]) {
    this.children = [];
    this.put(0, items);
  }
  private put(at: number, items: Element[]) {
    for (const item of items) {
      if (!(item instanceof Element)) continue;
      const from = item.parentElement?.children.indexOf(item) ?? -1;
      if (from >= 0) {
        item.parentElement!.children.splice(from, 1);
        if (item.parentElement === this && from < at) at--;
      }
      item.parentElement = this;
      this.children.splice(at++, 0, item);
    }
  }
  cloneNode() { return new Element(this.tag); }
  contains(other: Element | null): boolean {
    for (let e = other; e; e = e.parentElement) if (e === this) return true;
    return false;
  }
  focus() { document.activeElement = this as never; }
  blur() { if (document.activeElement === this as never) document.activeElement = null as never; }
  click() { this.dispatchEvent(new Event("click")); }
  getClientRects() { return this.closest("[hidden]") ? [] : [{}]; }
  find(name: string): Element | undefined {
    return this.dataset.key === name || this.dataset.name === name ? this : this.children.map((c) => c.find(name)).find(Boolean);
  }
  /** Tags, classes and attributes, with descendants and children: what the panel asks for. */
  matches(selectors: string): boolean {
    return selectors.split(/,\s*/).some((selector) => {
      const steps = selector.trim().split(/\s+/);
      const own = steps.pop()!;
      if (![...own.matchAll(/(^\w+)|\.([\w-]+)|\[([\w-]+)(?:(\^?=)"([^"]*)")?\]/g)].every(([, tag, name, attribute, how, value]) => {
        if (tag) return this.tag === tag;
        if (name) return this.classes.has(name);
        const has = this.getAttribute(attribute);
        return has !== null && (!how || (how === "=" ? has === value : has.startsWith(value)));
      })) return false;
      if (!steps.length) return true;
      if (steps.at(-1) === ">") return !!this.parentElement?.matches(steps.slice(0, -1).join(" "));
      return !!this.parentElement?.closest(steps.join(" "));
    });
  }
  closest(selector: string): Element | null {
    return this.matches(selector) ? this : this.parentElement?.closest(selector) ?? null;
  }
  querySelectorAll(selector: string): Element[] {
    return this.children.flatMap((c) => [...(c.matches(selector) ? [c] : []), ...c.querySelectorAll(selector)]);
  }
  querySelector(selector: string): Element | null { return this.querySelectorAll(selector)[0] ?? null; }
}
class InputElement extends Element {}
class ButtonElement extends Element {}

export const channel = {
  state: { view: null as unknown },
  replacement: null as number | null,
  numberView: undefined as number | undefined,
  dialog: false,
  run: async (_command: { op: TsumegoCommand }, _record?: number | null): Promise<CommandResult | null> => null,
  /** The panel's own window, when a test plays it (tauri's `invoke`, `listen` and `emitTo`). */
  invoke: async (_command: string, _args?: unknown): Promise<unknown> => null,
  listen: (_event: string, _receive: (event: { payload: unknown }) => void): void => {},
  emit: (_event: string, _data: unknown): void => {},
};

const root = Object.assign(new Element("html"), { attributes: [], style: [] });
const page = new Element("body");
for (const id of ["main", "bottombar"]) page.append(Object.assign(new Element(), { id }));
class Observer {
  observe() {}
}
Object.assign(globalThis, {
  document: Object.assign(new EventTarget(), {
    createElement: (tag: string) => (tag === "input" ? new InputElement(tag) : tag === "button" ? new ButtonElement(tag) : new Element(tag)),
    activeElement: null, documentElement: root, hidden: false,
    getElementById: (id: string) => page.children.find((e) => (e as Element & { id: string }).id === id),
  }),
  window: Object.assign(new EventTarget(), { setTimeout: () => 0, clearTimeout: () => {} }),
  Element, HTMLElement: Element, HTMLInputElement: InputElement, HTMLButtonElement: ButtonElement, Node: Element,
  MutationObserver: Observer, ResizeObserver: Observer, CSS: { escape: (text: string) => text },
  channel,
});
const STANDINS: [RegExp, string][] = [
  [/\/app$/, `export const { state } = globalThis.channel;
    let last;
    export const run = (command, record) => last = globalThis.channel.run(command, record);
    export const shownRecord = () => globalThis.channel.replacement ?? state.view?.document.id ?? null;
    export const fromTool = (_view, act) => {
      const before = last;
      act();
      return last === before ? undefined : last.then(() => globalThis.channel.numberView);
    };
    export const registerViewHandler = () => () => {};
    export const pasteRecord = (record = shownRecord()) => run({ type: "PasteRecord", confirmed: false }, record);
    export const saveRecordAs = () => {}; export const saveStamp = () => "";`],
  [/\/api\/core$/, "export const invoke = (command, args) => globalThis.channel.invoke(command, args);"],
  [/\/api\/event$/, `export const listen = async (event, receive) => (globalThis.channel.listen(event, receive), () => {});
    export const emitTo = async (_window, event, data) => globalThis.channel.emit(event, data);`],
  [/\/api\/webviewWindow$/, "export const WebviewWindow = { getByLabel: async () => null };"],
  [/\/icons$/, "export const icon = () => document.createElement('svg');"],
  [/\/paint$/, "export const coordinateLabels = () => ({});"],
  [/\/region$/, "export const studyToolLit = () => false; export const setStudyTool = () => {};"],
  [/\/windowBar$/, "export const windowButton = () => document.createElement('button'); export const closesAtStart = async () => false;"],
  [/\/dialogs$/, `export const dialogOpen = () => globalThis.channel.dialog; export const confirm = async () => true; export const message = async () => {};
    export const openCaptureFrame = () => {}; export const messageNoModal = () => {};`],
  [/\/setup\/dialog$/, "export const openEngineSettings = () => {};"],
  [/\/errorText$/, "export const errorText = String;"],
  [/\/calibration\/view$/, "export const calibrate = async () => null; export const rgbaPicture = () => null;"],
  // Panel-only flows must never reach the native placement dialog.
  [/^\.\/placement$/, 'export { fail as confirmPlacement } from "node:assert/strict";'],
  [/\/calibration\/text$|\.css$/, ""],
  // Its rows are measured by a browser.
  [/\/candidates$/, `const part = () => document.createElement("div");
    export const attend = () => {}; export const candidateBlock = () => ({ el: part(), turn: part(), show() {} });`],
];
registerHooks({
  resolve(specifier, context, next) {
    const standin = STANDINS.find(([name]) => name.test(specifier));
    if (standin) return { url: `data:text/javascript,${encodeURIComponent(standin[1])}`, shortCircuit: true };
    if (specifier.startsWith(".") && !/\.\w+$/.test(specifier)) {
      return next(specifier.endsWith("i18n") ? `${specifier}/index.ts` : `${specifier}.ts`, context);
    }
    return next(specifier, context);
  },
});
