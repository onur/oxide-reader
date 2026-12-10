"use client";

import { type FormEvent, useState } from "react";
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
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { api } from "@/src/api";
import type { components } from "@/src/api.generated";
import type { Feed } from "@/src/feed-events";
import type { Category } from "@/src/library";

/// Minutes between refreshes when a feed has no interval of its own.
const DEFAULT_REFRESH_INTERVAL = 60;

const REFRESH_INTERVAL_VALUES = [15, 30, 60, 120, 240, 480, 720, 1440];

function refreshIntervalLabel(minutes: number) {
  if (minutes <= 0) {
    return "Every minute";
  }
  if (minutes % 1440 === 0) {
    const days = minutes / 1440;
    return days === 1 ? "Every day" : `Every ${days} days`;
  }
  if (minutes % 60 === 0) {
    const hours = minutes / 60;
    return hours === 1 ? "Every hour" : `Every ${hours} hours`;
  }
  return minutes === 1 ? "Every minute" : `Every ${minutes} minutes`;
}

function refreshIntervalOptions(current: number) {
  const values = REFRESH_INTERVAL_VALUES.includes(current)
    ? REFRESH_INTERVAL_VALUES
    : [...REFRESH_INTERVAL_VALUES, current].sort((left, right) => left - right);
  return values.map((value) => ({ value, label: refreshIntervalLabel(value) }));
}

type FeedDraft = {
  title: string;
  description: string;
  url: string;
  siteUrl: string;
  categoryId: number;
  refreshInterval: number;
  userAgent: string;
};

function draftFromFeed(feed: Feed): FeedDraft {
  return {
    title: feed.title ?? "",
    description: feed.description ?? "",
    url: feed.url,
    siteUrl: feed.site_url ?? "",
    categoryId: feed.category_id,
    refreshInterval:
      feed.refresh_interval && feed.refresh_interval > 0
        ? feed.refresh_interval
        : DEFAULT_REFRESH_INTERVAL,
    userAgent: feed.user_agent ?? "",
  };
}

export function EditFeedDialog({
  feed,
  categories,
  onClose,
  onSaved,
}: {
  feed: Feed;
  categories: Category[];
  onClose: () => void;
  onSaved: (feed: Feed) => void;
}) {
  const [initial] = useState<FeedDraft>(() => draftFromFeed(feed));
  const [draft, setDraft] = useState<FeedDraft>(initial);
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState(false);
  const intervalOptions = refreshIntervalOptions(draft.refreshInterval);

  function updateDraft(patch: Partial<FeedDraft>) {
    setDraft((current) => ({ ...current, ...patch }));
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    const url = draft.url.trim();

    if (!url) {
      return;
    }

    const body: components["schemas"]["UpdateFeed"] = {};
    if (url !== initial.url) {
      body.url = url;
    }
    const title = draft.title.trim();
    if (title !== initial.title) {
      body.title = title || null;
    }
    const description = draft.description.trim();
    if (description !== initial.description) {
      body.description = description || null;
    }
    const siteUrl = draft.siteUrl.trim();
    if (siteUrl !== initial.siteUrl) {
      body.site_url = siteUrl || null;
    }
    if (draft.categoryId !== initial.categoryId) {
      body.category_id = draft.categoryId;
    }
    if (draft.refreshInterval !== initial.refreshInterval) {
      body.refresh_interval = draft.refreshInterval;
    }
    const userAgent = draft.userAgent.trim();
    if (userAgent !== initial.userAgent) {
      body.user_agent = userAgent || null;
    }

    if (Object.keys(body).length === 0) {
      onClose();
      return;
    }

    setPending(true);
    setError(null);

    try {
      const { data, error } = await api.PATCH("/api/feeds/{id}", {
        params: { path: { id: feed.id } },
        body,
      });
      if (!data) {
        setError(error?.error ?? "Could not update the feed.");
        setPending(false);
        return;
      }
      onSaved(data);
    } catch {
      setError("Could not update the feed.");
      setPending(false);
    }
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) {
          setError(null);
          onClose();
        }
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Edit feed</DialogTitle>
        </DialogHeader>
        <form className="grid gap-4" onSubmit={handleSubmit}>
          <FieldGroup className="gap-4">
            <FormField htmlFor="edit-feed-name" label="Feed name">
              <Input
                id="edit-feed-name"
                aria-label="Feed name"
                value={draft.title}
                onChange={(event) => updateDraft({ title: event.target.value })}
                placeholder="Feed name"
              />
            </FormField>
            <FormField htmlFor="edit-feed-description" label="Feed description">
              <Textarea
                id="edit-feed-description"
                aria-label="Feed description"
                value={draft.description}
                onChange={(event) => updateDraft({ description: event.target.value })}
                placeholder="Description"
              />
            </FormField>
            <FormField htmlFor="edit-feed-url" label="Feed url">
              <Input
                id="edit-feed-url"
                aria-label="Feed url"
                value={draft.url}
                onChange={(event) => updateDraft({ url: event.target.value })}
                placeholder="https://example.com/feed.xml"
              />
            </FormField>
            <FormField htmlFor="edit-feed-site-url" label="Site url">
              <Input
                id="edit-feed-site-url"
                aria-label="Site url"
                value={draft.siteUrl}
                onChange={(event) => updateDraft({ siteUrl: event.target.value })}
                placeholder="https://example.com"
              />
            </FormField>
            <FormField htmlFor="edit-feed-category" label="Category">
              <CategorySelect
                id="edit-feed-category"
                categories={categories}
                value={draft.categoryId}
                onChange={(categoryId) => updateDraft({ categoryId })}
              />
            </FormField>
            <FormField htmlFor="edit-feed-refresh-interval" label="Refresh interval">
              <Select
                items={intervalOptions}
                value={draft.refreshInterval}
                onValueChange={(value) => {
                  if (value !== null) {
                    updateDraft({ refreshInterval: value });
                  }
                }}
              >
                <SelectTrigger
                  id="edit-feed-refresh-interval"
                  aria-label="Refresh interval"
                  className="w-full"
                >
                  <SelectValue placeholder="Refresh interval" />
                </SelectTrigger>
                <SelectContent>
                  <SelectGroup>
                    {intervalOptions.map((option) => (
                      <SelectItem key={option.value} value={option.value}>
                        {option.label}
                      </SelectItem>
                    ))}
                  </SelectGroup>
                </SelectContent>
              </Select>
            </FormField>
            <FormField htmlFor="edit-feed-user-agent" label="User agent">
              <Input
                id="edit-feed-user-agent"
                aria-label="User agent"
                value={draft.userAgent}
                onChange={(event) => updateDraft({ userAgent: event.target.value })}
                placeholder="User agent"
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
            <Button type="submit" disabled={pending || !draft.url.trim()}>
              Save
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
