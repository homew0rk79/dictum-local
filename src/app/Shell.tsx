import type { ReactNode } from "react";
import { Sidebar, type Page } from "./Sidebar";

export function Shell({ page, onNavigate, children, theme }: {
  page: Page; onNavigate: (page: Page) => void; children: ReactNode; theme: "auto" | "light" | "dark";
}) {
  return <div className="shell" data-theme={theme}>
    <Sidebar page={page} onNavigate={onNavigate} />
    <main className="content">{children}</main>
  </div>;
}
