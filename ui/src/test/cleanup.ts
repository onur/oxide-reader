const cleanups: Array<() => void> = [];

/// Register a function to run after the current test, in reverse order.
export function onCleanup(cleanup: () => void) {
  cleanups.push(cleanup);
}

export function cleanup() {
  while (cleanups.length > 0) {
    cleanups.pop()?.();
  }
}
