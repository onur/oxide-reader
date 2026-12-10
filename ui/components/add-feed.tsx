"use client";

import { PlusIcon } from "lucide-react";
import { type FormEvent, useEffect, useState } from "react";
import { CategorySelect, FormField } from "@/components/feed-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { FieldGroup } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { SidebarMenuButton, SidebarMenuItem } from "@/components/ui/sidebar";
import { api } from "@/src/api";
import type { components } from "@/src/api.generated";
import { announceFeedAdded } from "@/src/feed-events";

type Category = components["schemas"]["Category"];

/// The default category every feed belongs to; it cannot be deleted.
const UNCATEGORIZED_ID = 0;

function errorMessage(error: { error: string } | undefined, fallback: string) {
  return error?.error ?? fallback;
}

export function AddFeed() {
  const [open, setOpen] = useState(false);
  const [categories, setCategories] = useState<Category[]>([]);
  const [url, setUrl] = useState("");
  const [categoryId, setCategoryId] = useState<number>(UNCATEGORIZED_ID);
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState(false);

  useEffect(() => {
    if (!open) {
      return;
    }

    let cancelled = false;

    api.GET("/api/categories").then(({ data, error }) => {
      if (cancelled) {
        return;
      }
      if (data) {
        setCategories(data);
      } else {
        setError(errorMessage(error, "Could not load categories."));
      }
    });

    return () => {
      cancelled = true;
    };
  }, [open]);

  function openDialog() {
    setUrl("");
    setCategoryId(UNCATEGORIZED_ID);
    setError(null);
    setOpen(true);
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    const trimmed = url.trim();

    if (!trimmed) {
      return;
    }

    setPending(true);
    setError(null);

    const { data, error } = await api.POST("/api/feeds", {
      body: { url: trimmed, category_id: categoryId },
    });
    setPending(false);

    if (error) {
      setError(errorMessage(error, "Could not add the feed."));
      return;
    }

    if (data) {
      announceFeedAdded(data);
    }
    setOpen(false);
  }

  return (
    <SidebarMenuItem>
      <SidebarMenuButton className="text-sidebar-foreground/70" onClick={openDialog}>
        <PlusIcon />
        <span>Add a feed</span>
      </SidebarMenuButton>

      <Dialog
        open={open}
        onOpenChange={(next) => {
          setOpen(next);
          if (!next) {
            setError(null);
          }
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Add a feed</DialogTitle>
          </DialogHeader>
          <form className="grid gap-4" onSubmit={handleSubmit}>
            <FieldGroup className="gap-4">
              <FormField htmlFor="add-feed-url" label="Feed url">
                <Input
                  id="add-feed-url"
                  aria-label="Feed url"
                  value={url}
                  onChange={(event) => setUrl(event.target.value)}
                  placeholder="https://example.com/feed.xml"
                  autoFocus
                />
              </FormField>
              <FormField htmlFor="add-feed-category" label="Category">
                <CategorySelect
                  id="add-feed-category"
                  categories={categories}
                  value={categoryId}
                  onChange={setCategoryId}
                />
              </FormField>
            </FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <DialogFooter>
              <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
              <Button type="submit" disabled={pending || !url.trim() || categories.length === 0}>
                Add
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </SidebarMenuItem>
  );
}
