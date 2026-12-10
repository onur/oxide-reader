/// What the main page shows: every entry, the favorites, one category's entries,
/// or one feed's.
export type Selection =
  | { kind: "all" }
  | { kind: "favorites" }
  | { kind: "category"; id: number; name: string }
  | {
      kind: "feed";
      id: number;
      title: string;
      categoryId: number;
      categoryName: string;
    };
