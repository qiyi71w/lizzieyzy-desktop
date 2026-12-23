// Mounts parts of the 死活分析 panel without a browser: they run on the few element features they
// use, and the view and the command channel are the test's. Import a part dynamically after this.
import { registerHooks } from "node:module";
import type { CommandResult, TsumegoCommand } from "../src/contract/generated.ts";

export class Element extends EventTarget {
  dataset: Record<string, string> = {};
  attributes = new Map<string, string>();
  classes = new Set<string>();
  children: Element[] = [];
  className = "";
  value = "";
  textContent = "";
  hidden = false;
  classList = {
    add: (name: string) => void this.classes.add(name),
    toggle: (name: string, on: boolean) => void (on ? this.classes.add(name) : this.classes.delete(name)),
    remove: (name: string) => void this.classes.delete(name),
    contains: (name: string) => this.classes.has(name),
  };
  setAttribute(name: string, value: string) { this.attributes.set(name, value); }
  getAttribute(name: string) { return this.attributes.get(name) ?? null; }
  removeAttribute(name: string) { this.attributes.delete(name); }
  append(...items: Element[]) { this.children.push(...items); }
  replaceChildren(...items: Element[]) { this.children = items; }
  find(name: string): Element | undefined {
    return this.dataset.key === name || this.dataset.name === name ? this : this.children.map((c) => c.find?.(name)).find(Boolean);
  }
}

export const channel = {
  state: { view: null as unknown },
  run: async (_command: { op: TsumegoCommand }): Promise<CommandResult | null> => null,
};
Object.assign(globalThis, { document: { createElement: () => new Element(), activeElement: null }, channel });
const STANDINS: [RegExp, string][] = [
  [/\/app$/, "export const { state } = globalThis.channel; export const run = (c) => globalThis.channel.run(c);"],
  [/\/icons$/, "export const icon = () => document.createElement('svg');"],
  [/\/paint$/, "export const coordinateLabels = () => ({});"],
  [/\/region$/, "export const studyToolLit = () => false; export const setStudyTool = () => {};"],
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
