"use client";

import { RssIcon } from "lucide-react";
import type * as React from "react";
import { NavCategories } from "@/components/nav-categories";
import { TeamSwitcher } from "@/components/team-switcher";
import { ThemeToggle } from "@/components/theme-toggle";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  SidebarRail,
} from "@/components/ui/sidebar";
import type { Selection } from "@/src/selection";

const data = {
  team: {
    name: "Oxide Reader",
    logo: <RssIcon />,
    plan: import.meta.env.VITE_APP_VERSION || "dev",
  },
};

export function AppSidebar({
  selection,
  onSelect,
  ...props
}: Omit<React.ComponentProps<typeof Sidebar>, "onSelect"> & {
  selection: Selection;
  onSelect: (selection: Selection) => void;
}) {
  return (
    <Sidebar collapsible="icon" {...props}>
      <SidebarHeader>
        <TeamSwitcher team={data.team} />
      </SidebarHeader>
      <SidebarContent>
        <NavCategories selection={selection} onSelect={onSelect} />
      </SidebarContent>
      <SidebarFooter>
        <ThemeToggle />
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  );
}
