import { vi } from "vitest";

/// Set an input or textarea value the way React expects and dispatch `input`.
export function changeValue(element: HTMLInputElement | HTMLTextAreaElement, value: string) {
  const prototype =
    element instanceof HTMLTextAreaElement
      ? HTMLTextAreaElement.prototype
      : HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(prototype, "value")?.set;
  setter?.call(element, value);
  element.dispatchEvent(new Event("input", { bubbles: true }));
}

/// Create a drag-and-drop event carrying the fields the sidebar handlers read.
export function dragEvent(type: string, clientY = 0) {
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.assign(event, {
    clientY,
    dataTransfer: {
      dropEffect: "none",
      effectAllowed: "none",
      setData: vi.fn(),
    },
  });
  return event;
}
