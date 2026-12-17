"use client";

import {
  FolderIcon,
  InboxIcon,
  MoreHorizontalIcon,
  PencilIcon,
  PlusIcon,
  RefreshCwIcon,
  RssIcon,
  StarIcon,
  Trash2Icon,
  TriangleAlertIcon,
} from "lucide-react";
import { type DragEvent, type FormEvent, useState } from "react";
import { AddFeed } from "@/components/add-feed";
import { EditFeedDialog } from "@/components/edit-feed-dialog";
import { ImportOpml } from "@/components/import-opml";
import { Alert, AlertDescription } from "@/components/ui/alert";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
  SidebarGroup,
  SidebarGroupLabel,
  SidebarMenu,
  SidebarMenuAction,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarMenuSub,
  SidebarMenuSubItem,
  useSidebar,
} from "@/components/ui/sidebar";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";
import { api } from "@/src/api";
import { announceFeedDeleted, announceFeedUpdated, type Feed } from "@/src/feed-events";
import { type Category, useLibrary } from "@/src/library";
import type { Selection } from "@/src/selection";

/// The default category every feed belongs to; it cannot be deleted.
const UNCATEGORIZED_ID = 0;

type DialogState = { kind: "add" } | { kind: "rename"; category: Category } | null;

type DropTarget = { id: number; before: boolean } | null;

function errorMessage(error: { error: string } | undefined, fallback: string) {
  return error?.error ?? fallback;
}

export function NavCategories({
  selection,
  onSelect,
}: {
  selection: Selection;
  onSelect: (selection: Selection) => void;
}) {
  const { isMobile, setOpenMobile } = useSidebar();
  const { categories, setCategories, feeds, setFeeds, error, setError, refreshFeed } = useLibrary();
  const [dialog, setDialog] = useState<DialogState>(null);
  const [name, setName] = useState("");
  const [pending, setPending] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<Category | null>(null);
  const [deleteFeedTarget, setDeleteFeedTarget] = useState<Feed | null>(null);
  const [draggedId, setDraggedId] = useState<number | null>(null);
  const [dropTarget, setDropTarget] = useState<DropTarget>(null);
  const [draggedFeedId, setDraggedFeedId] = useState<number | null>(null);
  const [feedDropTarget, setFeedDropTarget] = useState<DropTarget>(null);
  const [feedCategoryTarget, setFeedCategoryTarget] = useState<number | null>(null);
  const [editingFeed, setEditingFeed] = useState<Feed | null>(null);

  function select(next: Selection) {
    onSelect(next);
    if (isMobile) {
      setOpenMobile(false);
    }
  }

  function openAddDialog() {
    setName("");
    setError(null);
    setDialog({ kind: "add" });
  }

  function openRenameDialog(category: Category) {
    setName(category.name);
    setError(null);
    setDialog({ kind: "rename", category });
  }

  function openEditFeedDialog(feed: Feed) {
    setError(null);
    setEditingFeed(feed);
  }

  function handleFeedSaved(updated: Feed) {
    const previous = feeds.find((item) => item.id === updated.id);
    setFeeds((current) => {
      const existing = current.find((item) => item.id === updated.id);
      if (existing && existing.category_id !== updated.category_id) {
        return [...current.filter((item) => item.id !== updated.id), updated];
      }
      return current.map((item) => (item.id === updated.id ? updated : item));
    });
    if (previous?.url !== updated.url) {
      announceFeedUpdated(updated);
    }
    if (selection.kind === "feed" && selection.id === updated.id) {
      const category = categories.find((item) => item.id === updated.category_id);
      onSelect({
        kind: "feed",
        id: updated.id,
        title: updated.title ?? updated.url,
        categoryId: updated.category_id,
        categoryName: category?.name ?? selection.categoryName,
      });
    }
    setEditingFeed(null);
  }

  async function handleDeleteFeed(feed: Feed) {
    setPending(true);
    setError(null);

    try {
      const { error } = await api.DELETE("/api/feeds/{id}", {
        params: { path: { id: feed.id } },
      });

      if (error) {
        setError(errorMessage(error, "Could not delete the feed."));
        return;
      }

      setFeeds((current) => current.filter((item) => item.id !== feed.id));
      announceFeedDeleted(feed);
      if (selection.kind === "feed" && selection.id === feed.id) {
        const category = categories.find((item) => item.id === feed.category_id);
        if (category) {
          onSelect({ kind: "category", id: category.id, name: category.name });
        } else {
          onSelect({ kind: "all" });
        }
      }
    } catch {
      setError("Could not delete the feed.");
    } finally {
      setPending(false);
      setDeleteFeedTarget(null);
    }
  }

  async function handleSave(event: FormEvent) {
    event.preventDefault();
    const trimmed = name.trim();
    const action = dialog;

    if (!trimmed || !action) {
      return;
    }

    setPending(true);
    setError(null);

    if (action.kind === "add") {
      const { data, error } = await api.POST("/api/categories", {
        body: { name: trimmed },
      });
      setPending(false);

      if (data) {
        setCategories((current) => [...current, data]);
        setDialog(null);
      } else {
        setError(errorMessage(error, "Could not add the category."));
      }
      return;
    }

    const { data, error } = await api.PATCH("/api/categories/{id}", {
      params: { path: { id: action.category.id } },
      body: { name: trimmed },
    });
    setPending(false);

    if (data) {
      setCategories((current) =>
        current.map((category) => (category.id === data.id ? data : category)),
      );
      setDialog(null);
    } else {
      setError(errorMessage(error, "Could not rename the category."));
    }
  }

  async function handleDelete(category: Category) {
    setPending(true);
    setError(null);

    try {
      const { error } = await api.DELETE("/api/categories/{id}", {
        params: { path: { id: category.id } },
      });

      if (error) {
        setError(errorMessage(error, "Could not delete the category."));
        return;
      }

      setCategories((current) => current.filter((item) => item.id !== category.id));
      setFeeds((current) =>
        current.map((feed) =>
          feed.category_id === category.id ? { ...feed, category_id: UNCATEGORIZED_ID } : feed,
        ),
      );
    } catch {
      setError("Could not delete the category.");
    } finally {
      setPending(false);
      setDeleteTarget(null);
    }
  }

  async function moveCategory(dragged: number, target: number, before: boolean) {
    const previous = categories;
    const withoutDragged = categories.filter((category) => category.id !== dragged);
    const targetIndex = withoutDragged.findIndex((category) => category.id === target);

    if (targetIndex === -1) {
      return;
    }

    const index = before ? targetIndex : targetIndex + 1;
    const moved = categories.find((category) => category.id === dragged);

    if (!moved) {
      return;
    }

    const reordered = [...withoutDragged];
    reordered.splice(index, 0, moved);

    if (reordered.every((category, position) => category.id === previous[position]?.id)) {
      return;
    }

    setCategories(reordered);
    setError(null);

    const { error } = await api.PATCH("/api/categories/{id}", {
      params: { path: { id: dragged } },
      body: { index },
    });

    if (error) {
      setError(errorMessage(error, "Could not reorder the categories."));
      setCategories(previous);
    }
  }

  async function moveFeed(dragged: number, target: number, before: boolean) {
    const moved = feeds.find((feed) => feed.id === dragged);
    const targetFeed = feeds.find((feed) => feed.id === target);

    if (!moved || !targetFeed) {
      return;
    }

    const categoryId = targetFeed.category_id;
    const categoryFeeds = feeds.filter(
      (feed) => feed.category_id === categoryId && feed.id !== dragged,
    );
    const targetIndex = categoryFeeds.findIndex((feed) => feed.id === target);

    if (targetIndex === -1) {
      return;
    }

    const index = before ? targetIndex : targetIndex + 1;

    if (moved.category_id === categoryId) {
      const reordered = [...categoryFeeds];
      reordered.splice(index, 0, moved);
      const currentFeeds = feeds.filter((feed) => feed.category_id === categoryId);

      if (reordered.every((feed, position) => feed.id === currentFeeds[position]?.id)) {
        return;
      }
    }

    const previous = feeds;
    setFeeds((current) => {
      const without = current.filter((feed) => feed.id !== dragged);
      const targetPosition = without.findIndex((feed) => feed.id === target);
      const next = [...without];
      next.splice(before ? targetPosition : targetPosition + 1, 0, {
        ...moved,
        category_id: categoryId,
      });
      return next;
    });
    setError(null);

    const { error } = await api.PATCH("/api/feeds/{id}", {
      params: { path: { id: dragged } },
      body: moved.category_id === categoryId ? { index } : { category_id: categoryId, index },
    });

    if (error) {
      setError(errorMessage(error, "Could not reorder the feeds."));
      setFeeds(previous);
    }
  }

  async function moveFeedToCategory(dragged: number, categoryId: number) {
    const moved = feeds.find((feed) => feed.id === dragged);

    if (!moved || moved.category_id === categoryId) {
      return;
    }

    const index = feeds.filter((feed) => feed.category_id === categoryId).length;
    const previous = feeds;
    setFeeds((current) => [
      ...current.filter((feed) => feed.id !== dragged),
      { ...moved, category_id: categoryId },
    ]);
    setError(null);

    const { error } = await api.PATCH("/api/feeds/{id}", {
      params: { path: { id: dragged } },
      body: { category_id: categoryId, index },
    });

    if (error) {
      setError(errorMessage(error, "Could not move the feed."));
      setFeeds(previous);
    }
  }

  function handleDragOver(event: DragEvent<HTMLLIElement>, targetId: number) {
    if (draggedId === null || draggedId === targetId) {
      return;
    }

    event.preventDefault();
    event.dataTransfer.dropEffect = "move";

    const rect = event.currentTarget.getBoundingClientRect();
    const before = event.clientY < rect.top + rect.height / 2;
    setDropTarget({ id: targetId, before });
  }

  function handleDrop(event: DragEvent<HTMLLIElement>, targetId: number) {
    event.preventDefault();
    const dragged = draggedId;
    const target = dropTarget;

    setDraggedId(null);
    setDropTarget(null);

    if (dragged === null || dragged === targetId) {
      return;
    }

    void moveCategory(dragged, targetId, target?.before ?? true);
  }

  function handleFeedDragOver(event: DragEvent<HTMLLIElement>, targetId: number) {
    if (draggedFeedId === null) {
      return;
    }

    if (draggedFeedId === targetId) {
      event.stopPropagation();
      return;
    }

    event.preventDefault();
    event.stopPropagation();
    event.dataTransfer.dropEffect = "move";
    setFeedCategoryTarget(null);

    const rect = event.currentTarget.getBoundingClientRect();
    const before = event.clientY < rect.top + rect.height / 2;
    setFeedDropTarget({ id: targetId, before });
  }

  function handleFeedDrop(event: DragEvent<HTMLLIElement>, targetId: number) {
    if (draggedFeedId === null) {
      return;
    }

    event.preventDefault();
    event.stopPropagation();
    const dragged = draggedFeedId;
    const target = feedDropTarget;

    setDraggedFeedId(null);
    setFeedDropTarget(null);
    setFeedCategoryTarget(null);

    if (dragged === targetId) {
      return;
    }

    void moveFeed(dragged, targetId, target?.before ?? true);
  }

  function handleFeedCategoryDragOver(event: DragEvent<HTMLElement>, categoryId: number) {
    if (draggedFeedId === null) {
      return;
    }

    event.preventDefault();
    event.stopPropagation();
    event.dataTransfer.dropEffect = "move";
    setFeedDropTarget(null);
    setFeedCategoryTarget(categoryId);
  }

  function handleFeedCategoryDrop(event: DragEvent<HTMLElement>, categoryId: number) {
    if (draggedFeedId === null) {
      return;
    }

    event.preventDefault();
    event.stopPropagation();
    const dragged = draggedFeedId;

    setDraggedFeedId(null);
    setFeedDropTarget(null);
    setFeedCategoryTarget(null);

    void moveFeedToCategory(dragged, categoryId);
  }

  return (
    <SidebarGroup>
      <SidebarGroupLabel>Categories</SidebarGroupLabel>
      <SidebarMenu>
        <SidebarMenuItem>
          <SidebarMenuButton
            isActive={selection.kind === "all"}
            onClick={() => select({ kind: "all" })}
          >
            <InboxIcon />
            <span>All entries</span>
          </SidebarMenuButton>
        </SidebarMenuItem>
        <SidebarMenuItem>
          <SidebarMenuButton
            isActive={selection.kind === "favorites"}
            onClick={() => select({ kind: "favorites" })}
          >
            <StarIcon />
            <span>Favorites</span>
          </SidebarMenuButton>
        </SidebarMenuItem>
        {categories.map((category) => {
          const categoryFeeds = feeds.filter((feed) => feed.category_id === category.id);

          return (
            <SidebarMenuItem
              key={category.id}
              draggable
              onDragStart={(event) => {
                event.dataTransfer.effectAllowed = "move";
                event.dataTransfer.setData("text/plain", String(category.id));
                setDraggedId(category.id);
              }}
              onDragOver={(event) => {
                if (draggedFeedId === null) {
                  handleDragOver(event, category.id);
                } else {
                  setFeedCategoryTarget(null);
                }
              }}
              onDrop={(event) => {
                if (draggedFeedId === null) {
                  handleDrop(event, category.id);
                }
              }}
              onDragEnd={() => {
                setDraggedId(null);
                setDropTarget(null);
              }}
              className={cn(
                "rounded-xl transition-colors",
                draggedId === category.id && "opacity-50",
                feedCategoryTarget === category.id && "ring-2 ring-primary",
                dropTarget?.id === category.id &&
                  (dropTarget.before ? "border-t-2 border-primary" : "border-b-2 border-primary"),
              )}
            >
              <SidebarMenuButton
                className="cursor-grab active:cursor-grabbing"
                isActive={selection.kind === "category" && selection.id === category.id}
                onClick={() => select({ kind: "category", id: category.id, name: category.name })}
                onDragOver={(event) => {
                  if (draggedFeedId !== null) {
                    handleFeedCategoryDragOver(event, category.id);
                  }
                }}
                onDrop={(event) => {
                  if (draggedFeedId !== null) {
                    handleFeedCategoryDrop(event, category.id);
                  }
                }}
              >
                <FolderIcon />
                <span>{category.name}</span>
              </SidebarMenuButton>
              <DropdownMenu>
                <DropdownMenuTrigger
                  render={<SidebarMenuAction showOnHover className="aria-expanded:bg-muted" />}
                >
                  <MoreHorizontalIcon />
                  <span className="sr-only">More</span>
                </DropdownMenuTrigger>
                <DropdownMenuContent
                  className="w-fit"
                  side={isMobile ? "bottom" : "right"}
                  align={isMobile ? "end" : "start"}
                >
                  <DropdownMenuGroup>
                    <DropdownMenuItem onClick={() => openRenameDialog(category)}>
                      <PencilIcon />
                      <span>Rename</span>
                    </DropdownMenuItem>
                  </DropdownMenuGroup>
                  {category.id === UNCATEGORIZED_ID ? null : (
                    <>
                      <DropdownMenuSeparator />
                      <DropdownMenuGroup>
                        <DropdownMenuItem
                          variant="destructive"
                          onClick={() => setDeleteTarget(category)}
                        >
                          <Trash2Icon />
                          <span>Delete</span>
                        </DropdownMenuItem>
                      </DropdownMenuGroup>
                    </>
                  )}
                </DropdownMenuContent>
              </DropdownMenu>
              {categoryFeeds.length > 0 ? (
                <SidebarMenuSub className="mr-0 pr-0">
                  {categoryFeeds.map((feed) => (
                    <SidebarMenuSubItem
                      key={feed.id}
                      draggable
                      onDragStart={(event) => {
                        event.stopPropagation();
                        event.dataTransfer.effectAllowed = "move";
                        event.dataTransfer.setData("text/plain", String(feed.id));
                        setDraggedFeedId(feed.id);
                      }}
                      onDragOver={(event) => handleFeedDragOver(event, feed.id)}
                      onDrop={(event) => handleFeedDrop(event, feed.id)}
                      onDragEnd={(event) => {
                        event.stopPropagation();
                        setDraggedFeedId(null);
                        setFeedDropTarget(null);
                        setFeedCategoryTarget(null);
                      }}
                      className={cn(
                        "group/menu-item rounded-xl transition-colors",
                        draggedFeedId === feed.id && "opacity-50",
                        feedDropTarget?.id === feed.id &&
                          (feedDropTarget.before
                            ? "border-t-2 border-primary"
                            : "border-b-2 border-primary"),
                      )}
                    >
                      <SidebarMenuButton
                        className={cn(
                          "cursor-grab active:cursor-grabbing",
                          feed.refresh_error_message && "pr-14!",
                        )}
                        isActive={selection.kind === "feed" && selection.id === feed.id}
                        onClick={() =>
                          select({
                            kind: "feed",
                            id: feed.id,
                            title: feed.title ?? feed.url,
                            categoryId: category.id,
                            categoryName: category.name,
                          })
                        }
                      >
                        {feed.favicon && feed.favicon_mime_type ? (
                          <img
                            src={`data:${feed.favicon_mime_type};base64,${feed.favicon}`}
                            alt=""
                            className="size-4 shrink-0 rounded-sm"
                          />
                        ) : (
                          <RssIcon />
                        )}
                        <span>{feed.title ?? feed.url}</span>
                      </SidebarMenuButton>
                      {feed.refresh_error_message ? (
                        <Tooltip>
                          <TooltipTrigger
                            render={
                              <button
                                type="button"
                                aria-label={`Refresh failed: ${feed.refresh_error_message}`}
                                className="absolute top-1.5 right-1 flex size-5 items-center justify-center rounded-xl text-destructive ring-sidebar-ring outline-hidden transition-transform hover:bg-sidebar-accent focus-visible:ring-3 group-data-[collapsible=icon]:top-0.5 group-data-[collapsible=icon]:right-0.5 group-data-[collapsible=icon]:size-3 group-data-[collapsible=icon]:hover:bg-transparent"
                              />
                            }
                          >
                            <TriangleAlertIcon className="size-4 shrink-0 group-data-[collapsible=icon]:hidden" />
                            <span className="hidden size-2 rounded-full bg-destructive group-data-[collapsible=icon]:block" />
                          </TooltipTrigger>
                          <TooltipContent side={isMobile ? "bottom" : "right"}>
                            {feed.refresh_error_message}
                          </TooltipContent>
                        </Tooltip>
                      ) : null}
                      <DropdownMenu>
                        <DropdownMenuTrigger
                          render={
                            <SidebarMenuAction
                              showOnHover
                              className={cn(
                                "aria-expanded:bg-muted",
                                feed.refresh_error_message && "right-8",
                              )}
                              aria-label="Feed actions"
                            />
                          }
                        >
                          <MoreHorizontalIcon />
                        </DropdownMenuTrigger>
                        <DropdownMenuContent
                          className="w-fit"
                          side={isMobile ? "bottom" : "right"}
                          align={isMobile ? "end" : "start"}
                        >
                          <DropdownMenuGroup>
                            <DropdownMenuItem onClick={() => void refreshFeed(feed)}>
                              <RefreshCwIcon />
                              <span>Refresh</span>
                            </DropdownMenuItem>
                            <DropdownMenuItem onClick={() => openEditFeedDialog(feed)}>
                              <PencilIcon />
                              <span>Edit</span>
                            </DropdownMenuItem>
                          </DropdownMenuGroup>
                          <DropdownMenuSeparator />
                          <DropdownMenuGroup>
                            <DropdownMenuItem
                              variant="destructive"
                              onClick={() => setDeleteFeedTarget(feed)}
                            >
                              <Trash2Icon />
                              <span>Delete</span>
                            </DropdownMenuItem>
                          </DropdownMenuGroup>
                        </DropdownMenuContent>
                      </DropdownMenu>
                    </SidebarMenuSubItem>
                  ))}
                </SidebarMenuSub>
              ) : null}
            </SidebarMenuItem>
          );
        })}
        <SidebarMenuItem>
          <SidebarMenuButton className="text-sidebar-foreground/70" onClick={openAddDialog}>
            <PlusIcon />
            <span>Add category</span>
          </SidebarMenuButton>
        </SidebarMenuItem>
        <AddFeed />
        <ImportOpml />
      </SidebarMenu>
      {error ? (
        <Alert variant="destructive" className="mx-2 my-1">
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      ) : null}

      <Dialog
        open={dialog !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDialog(null);
            setError(null);
          }
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {dialog?.kind === "rename" ? "Rename category" : "Add category"}
            </DialogTitle>
          </DialogHeader>
          <form className="grid gap-4" onSubmit={handleSave}>
            <FieldGroup className="gap-4">
              <Field>
                <FieldLabel htmlFor="category-name">Category name</FieldLabel>
                <Input
                  id="category-name"
                  aria-label="Category name"
                  value={name}
                  onChange={(event) => setName(event.target.value)}
                  placeholder="Category name"
                  autoFocus
                />
              </Field>
            </FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <DialogFooter>
              <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
              <Button type="submit" disabled={pending || !name.trim()}>
                {dialog?.kind === "rename" ? "Save" : "Add"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      {editingFeed ? (
        <EditFeedDialog
          key={editingFeed.id}
          feed={editingFeed}
          categories={categories}
          onClose={() => {
            setEditingFeed(null);
            setError(null);
          }}
          onSaved={handleFeedSaved}
        />
      ) : null}

      <AlertDialog
        open={deleteTarget !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDeleteTarget(null);
          }
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete category?</AlertDialogTitle>
            <AlertDialogDescription>
              The category "{deleteTarget?.name}" will be permanently deleted. This action cannot be
              undone.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              type="button"
              variant="destructive"
              disabled={pending}
              onClick={() => {
                if (deleteTarget) {
                  void handleDelete(deleteTarget);
                }
              }}
            >
              Delete
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      <AlertDialog
        open={deleteFeedTarget !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDeleteFeedTarget(null);
          }
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete feed?</AlertDialogTitle>
            <AlertDialogDescription>
              The feed "{deleteFeedTarget?.title ?? deleteFeedTarget?.url}" and its entries will be
              permanently deleted. This action cannot be undone.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              type="button"
              variant="destructive"
              disabled={pending}
              onClick={() => {
                if (deleteFeedTarget) {
                  void handleDeleteFeed(deleteFeedTarget);
                }
              }}
            >
              Delete
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </SidebarGroup>
  );
}
