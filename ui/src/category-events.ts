import type { components } from "./api.generated";

export type Category = components["schemas"]["Category"];

/// Dispatched on `window` when a category is created, so the sidebar can show
/// it without reloading the page.
const CATEGORY_ADDED = "category-added";

export function announceCategoryAdded(category: Category) {
  window.dispatchEvent(new CustomEvent<Category>(CATEGORY_ADDED, { detail: category }));
}

export function onCategoryAdded(listener: (category: Category) => void) {
  function handle(event: Event) {
    listener((event as CustomEvent<Category>).detail);
  }

  window.addEventListener(CATEGORY_ADDED, handle);
  return () => window.removeEventListener(CATEGORY_ADDED, handle);
}
