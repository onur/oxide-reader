"use client";

import { UploadIcon } from "lucide-react";
import { type FormEvent, useState } from "react";
import { FormField } from "@/components/feed-form";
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
import { announceCategoryAdded } from "@/src/category-events";
import { announceFeedAdded } from "@/src/feed-events";

type ImportResult = components["schemas"]["OpmlImportResult"];

function errorMessage(error: { error: string } | undefined, fallback: string) {
  return error?.error ?? fallback;
}

export function ImportOpml() {
  const [open, setOpen] = useState(false);
  const [file, setFile] = useState<File | null>(null);
  const [inputKey, setInputKey] = useState(0);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<ImportResult | null>(null);

  function openDialog() {
    setFile(null);
    setInputKey((key) => key + 1);
    setError(null);
    setResult(null);
    setOpen(true);
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (!file || pending) {
      return;
    }

    setPending(true);
    setError(null);
    setResult(null);
    try {
      const xml = await file.text();
      const { data, error } = await api.POST("/api/opml/import", {
        body: xml,
        headers: { "Content-Type": "application/xml" },
      });
      if (data) {
        for (const category of data.created_categories) {
          announceCategoryAdded(category);
        }
        for (const feed of data.imported) {
          announceFeedAdded(feed);
        }
        setResult(data);
      } else {
        setError(errorMessage(error, "Could not import the OPML file."));
      }
    } catch {
      setError("Could not import the OPML file.");
    } finally {
      setPending(false);
    }
  }

  return (
    <SidebarMenuItem>
      <SidebarMenuButton className="text-sidebar-foreground/70" onClick={openDialog}>
        <UploadIcon />
        <span>Import OPML</span>
      </SidebarMenuButton>

      <Dialog
        open={open}
        onOpenChange={(next) => {
          setOpen(next);
          if (!next) {
            setError(null);
            setResult(null);
          }
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Import OPML</DialogTitle>
          </DialogHeader>
          <form className="grid gap-4" onSubmit={handleSubmit}>
            <FieldGroup className="gap-4">
              <FormField htmlFor="import-opml-file" label="OPML file">
                <Input
                  key={inputKey}
                  id="import-opml-file"
                  aria-label="OPML file"
                  type="file"
                  accept=".opml,.xml"
                  disabled={pending}
                  onChange={(event) => setFile(event.target.files?.[0] ?? null)}
                />
              </FormField>
            </FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            {result ? (
              <div className="grid gap-2 text-sm" data-slot="import-summary">
                <p>
                  Imported {result.imported.length}, skipped {result.skipped.length}, failed{" "}
                  {result.failed.length}.
                </p>
                {result.failed.length > 0 ? (
                  <ul className="grid gap-1">
                    {result.failed.map((failure) => (
                      <li key={failure.url}>
                        <span className="font-medium break-all">{failure.url}</span>
                        <span> — {failure.reason}</span>
                      </li>
                    ))}
                  </ul>
                ) : null}
              </div>
            ) : null}
            <DialogFooter>
              <DialogClose render={<Button type="button" variant="outline" />}>Close</DialogClose>
              <Button type="submit" disabled={pending || !file}>
                {pending ? "Importing…" : "Import"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </SidebarMenuItem>
  );
}
