import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { onCleanup } from "./cleanup";

/// Render a component into a container attached to the document body.
///
/// The returned `unmount` helper is idempotent, and the render is also cleaned
/// up automatically after the test by the global `afterEach` hook.
export async function render(ui: ReactNode) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);

  await act(async () => {
    root.render(ui);
  });

  let unmounted = false;
  function unmount() {
    if (unmounted) {
      return;
    }
    unmounted = true;
    act(() => {
      root.unmount();
    });
    container.remove();
  }

  onCleanup(unmount);

  return { container, unmount };
}
