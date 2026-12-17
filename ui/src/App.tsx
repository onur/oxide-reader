import { ChevronDownIcon, RefreshCwIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { AppSidebar } from "@/components/app-sidebar";
import { Entries, type ReadFilter } from "@/components/entries";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from "@/components/ui/breadcrumb";
import { Button } from "@/components/ui/button";
import { ButtonGroup } from "@/components/ui/button-group";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Separator } from "@/components/ui/separator";
import { SidebarInset, SidebarProvider, SidebarTrigger } from "@/components/ui/sidebar";
import { TooltipProvider } from "@/components/ui/tooltip";
import { onFeedAdded, onFeedDeleted, onFeedRefreshed, onFeedUpdated } from "@/src/feed-events";
import { useLibrary } from "@/src/library";
import { LibraryProvider } from "@/src/library-provider";
import type { Selection } from "@/src/selection";
import { ThemeProvider } from "@/src/theme-provider";
import {
  reconcileSelection,
  sameSelection,
  storedReadFilter,
  storedSelection,
  storedSidebarOpen,
  storeReadFilter,
  storeSelection,
  storeSidebarOpen,
} from "@/src/ui-state";

const READ_FILTER_OPTIONS: { value: ReadFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "unread", label: "Unread" },
  { value: "read", label: "Read" },
];

/// A fresh key per selection, so the entry list starts closed and reloaded.
function selectionKey(selection: Selection) {
  switch (selection.kind) {
    case "feed":
      return `feed-${selection.id}`;
    case "category":
      return `category-${selection.id}`;
    case "favorites":
      return "favorites";
    default:
      return "all";
  }
}

function Reader() {
  const { categories, feeds, loaded, refreshFeed } = useLibrary();
  const [sidebarOpen, setSidebarOpen] = useState(storedSidebarOpen);
  const [selection, setSelectionState] = useState<Selection>(storedSelection);
  const [readFilter, setReadFilterState] = useState<ReadFilter>(storedReadFilter);
  const [refreshToken, setRefreshToken] = useState(0);
  const activeSelection = loaded ? reconcileSelection(selection, categories, feeds) : selection;

  function setSelection(next: Selection) {
    storeSelection(next);
    setSelectionState(next);
  }

  function setReadFilter(next: ReadFilter) {
    storeReadFilter(next);
    setReadFilterState(next);
  }

  function handleSidebarOpenChange(open: boolean) {
    storeSidebarOpen(open);
    setSidebarOpen(open);
  }

  useEffect(() => {
    if (!loaded) {
      return;
    }
    const reconciled = reconcileSelection(selection, categories, feeds);
    if (!sameSelection(selection, reconciled)) {
      storeSelection(reconciled);
    }
  }, [loaded, categories, feeds, selection]);

  useEffect(() => {
    const refreshEntries = () => setRefreshToken((token) => token + 1);
    const removeAddedListener = onFeedAdded(refreshEntries);
    const removeUpdatedListener = onFeedUpdated(refreshEntries);
    const removeDeletedListener = onFeedDeleted(refreshEntries);
    const removeRefreshedListener = onFeedRefreshed(refreshEntries);
    return () => {
      removeAddedListener();
      removeUpdatedListener();
      removeDeletedListener();
      removeRefreshedListener();
    };
  }, []);

  return (
    <SidebarProvider open={sidebarOpen} onOpenChange={handleSidebarOpenChange}>
      <AppSidebar selection={activeSelection} onSelect={setSelection} />
      <SidebarInset>
        <header className="flex h-16 shrink-0 items-center gap-2 transition-[width,height] ease-linear group-has-data-[collapsible=icon]/sidebar-wrapper:h-12">
          <div className="flex items-center gap-2 px-4">
            <SidebarTrigger className="-ml-1" />
            <Separator orientation="vertical" className="mr-2 data-[orientation=vertical]:h-4" />
            <Breadcrumb>
              <BreadcrumbList>
                {activeSelection.kind === "feed" ? (
                  <>
                    <BreadcrumbItem className="hidden md:block">
                      <BreadcrumbLink
                        href="#"
                        onClick={(event) => {
                          event.preventDefault();
                          setSelection({
                            kind: "category",
                            id: activeSelection.categoryId,
                            name: activeSelection.categoryName,
                          });
                        }}
                      >
                        {activeSelection.categoryName}
                      </BreadcrumbLink>
                    </BreadcrumbItem>
                    <BreadcrumbSeparator className="hidden md:block" />
                    <BreadcrumbItem>
                      <BreadcrumbPage>{activeSelection.title}</BreadcrumbPage>
                    </BreadcrumbItem>
                  </>
                ) : (
                  <BreadcrumbItem>
                    <BreadcrumbPage>
                      {activeSelection.kind === "category"
                        ? activeSelection.name
                        : activeSelection.kind === "favorites"
                          ? "Favorites"
                          : "All entries"}
                    </BreadcrumbPage>
                  </BreadcrumbItem>
                )}
              </BreadcrumbList>
            </Breadcrumb>
          </div>
          <div className="ml-auto flex items-center gap-2 px-4">
            <ButtonGroup aria-label="Entry controls">
              <DropdownMenu modal={false}>
                <DropdownMenuTrigger
                  render={
                    <Button
                      id="read-filter"
                      type="button"
                      size="sm"
                      variant="outline"
                      aria-label="Read state"
                    />
                  }
                >
                  {READ_FILTER_OPTIONS.find((option) => option.value === readFilter)?.label}
                  <ChevronDownIcon data-icon="inline-end" />
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuRadioGroup
                    value={readFilter}
                    onValueChange={(value) => {
                      if (value === "all" || value === "unread" || value === "read") {
                        setReadFilter(value);
                      }
                    }}
                  >
                    {READ_FILTER_OPTIONS.map((option) => (
                      <DropdownMenuRadioItem key={option.value} value={option.value} closeOnClick>
                        {option.label}
                      </DropdownMenuRadioItem>
                    ))}
                  </DropdownMenuRadioGroup>
                </DropdownMenuContent>
              </DropdownMenu>
              <Button
                type="button"
                size="icon-sm"
                variant="outline"
                aria-label="Refresh entries"
                onClick={() => setRefreshToken((token) => token + 1)}
              >
                <RefreshCwIcon data-icon="inline-start" />
              </Button>
            </ButtonGroup>
          </div>
        </header>
        <div className="flex flex-1 flex-col gap-4 p-4 pt-0">
          <div className="min-h-[100vh] flex-1 overflow-hidden rounded-xl bg-muted/50 md:min-h-min">
            <Entries
              key={`${selectionKey(activeSelection)}-${refreshToken}`}
              selection={activeSelection}
              onSelect={setSelection}
              feeds={feeds}
              categories={categories}
              readFilter={readFilter}
              onRefreshFeed={refreshFeed}
            />
          </div>
        </div>
      </SidebarInset>
    </SidebarProvider>
  );
}

function App() {
  return (
    <ThemeProvider>
      <TooltipProvider>
        <LibraryProvider>
          <Reader />
        </LibraryProvider>
      </TooltipProvider>
    </ThemeProvider>
  );
}

export default App;
