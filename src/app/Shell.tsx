import type { ReactNode } from "react";
import { Sidebar, type Page } from "./Sidebar";

export function Shell({ page, onNavigate, children }: {
  page: Page; onNavigate: (page: Page) => void; children: ReactNode;
}) {
  return <div className="shell" data-theme="auto">
    <Sidebar page={page} onNavigate={onNavigate} />
    <main className="content">{children}</main>
  </div>;
}
