// How a control is named, without any help from the app.
import type { Element as Named, PageSettings, Words } from "./generated.ts";
import { isSecret } from "./secrets.ts";

const CONTROLS =
  "a[href], button, input, select, textarea, summary, label, [contenteditable], [role], [tabindex]";
const LONGEST_NAME = 100;

export const words = (text: string, settings: PageSettings): Words =>
  settings.words === "recorded" ? { is: "recorded", text } : { is: "left-out" };

export const describe = (target: Element, settings: PageSettings): Named => {
  const { nameAttribute } = settings;
  const named = nameAttribute === null ? null : target.closest(`[${nameAttribute}]`);
  const control = target.closest(CONTROLS) ?? target;
  return {
    id: nameAttribute === null ? null : (named?.getAttribute(nameAttribute) ?? null),
    role: roleOf(control),
    name: settings.words === "recorded" ? words(nameOf(control), settings) : { is: "left-out" },
    path: pathOf(target),
  };
};

const roleOf = (element: Element): string => {
  const role = element.getAttribute("role");
  if (role !== null) {
    return role;
  }
  return element instanceof HTMLInputElement ? `input ${element.type}` : element.localName;
};

/** The visible name. The accessibility tree of a mark has the exact ones. */
const nameOf = (element: Element): string => {
  const labelledBy = (element.getAttribute("aria-labelledby") ?? "")
    .split(/\s+/u)
    .map((id) =>
      id === "" ? "" : (document.querySelector(`#${CSS.escape(id)}`)?.textContent ?? ""),
    )
    .join(" ");
  const candidates = [
    labelledBy,
    element.getAttribute("aria-label"),
    labelsOf(element),
    // The text inside a field is what someone typed.
    isField(element) ? null : element.textContent,
    element.getAttribute("placeholder"),
    element.getAttribute("title"),
  ];
  const name = candidates.map((text) => (text ?? "").replaceAll(/\s+/gu, " ").trim()).find(Boolean);
  return (name ?? "").slice(0, LONGEST_NAME);
};

const isField = (element: Element): boolean =>
  element instanceof HTMLInputElement ||
  element instanceof HTMLTextAreaElement ||
  element instanceof HTMLSelectElement ||
  (element instanceof HTMLElement && element.isContentEditable) ||
  isSecret(element);

const labelsOf = (element: Element): string => {
  const labels =
    element instanceof HTMLInputElement ||
    element instanceof HTMLTextAreaElement ||
    element instanceof HTMLSelectElement ||
    element instanceof HTMLButtonElement
      ? [...(element.labels ?? [])]
      : [];
  return labels.map((label) => label.textContent).join(" ");
};

/** A CSS selector. ` >>> ` goes into an open shadow tree. */
const pathOf = (element: Element): string => {
  const steps: string[] = [];
  let current = element;
  for (;;) {
    const { parentElement, localName } = current;
    const parent = current.parentNode;
    const sameKind = [...(parent?.children ?? [])].filter((child) => child.localName === localName);
    const step =
      sameKind.length > 1
        ? `${localName}:nth-of-type(${sameKind.indexOf(current) + 1})`
        : localName;
    if (parentElement !== null) {
      steps.unshift(" > ", step);
      current = parentElement;
    } else if (parent instanceof ShadowRoot) {
      steps.unshift(" >>> ", step);
      current = parent.host;
    } else {
      return [step, ...steps].join("");
    }
  }
};
