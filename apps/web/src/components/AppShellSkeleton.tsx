import type { Translate } from "../app/types.js";

export function AppShellSkeleton({ t }: { t: Translate }) {
  return (
    <main className="app-shell-skeleton" aria-label={t("system.loadingApp")} aria-busy="true">
      <aside className="skeleton-panel skeleton-workspaces" aria-hidden="true">
        <span className="skeleton-line" />
        <span className="skeleton-line" />
      </aside>
      <aside className="skeleton-panel skeleton-rail">
        <span className="skeleton-line skeleton-brand" />
        <span className="skeleton-line skeleton-control" />
        <span className="skeleton-line" />
        <span className="skeleton-line" />
        <span className="skeleton-line skeleton-short" />
      </aside>
      <section className="skeleton-panel skeleton-main">
        <header className="skeleton-header">
          <span className="skeleton-line skeleton-title" />
        </header>
        <div className="skeleton-content">
          <span className="skeleton-line" />
          <span className="skeleton-line" />
          <span className="skeleton-line skeleton-short" />
        </div>
      </section>
      <aside className="skeleton-panel skeleton-members">
        <span className="skeleton-line skeleton-title" />
        <span className="skeleton-line" />
        <span className="skeleton-line skeleton-short" />
      </aside>
      <footer className="skeleton-dock">
        <span className="skeleton-line skeleton-control" />
      </footer>
    </main>
  );
}

/**
 * Placeholder rows for a message list whose history has not arrived. Shown in
 * place of the empty-room copy, which would otherwise claim a busy channel has
 * no messages for as long as the request takes.
 */
export function MessageListSkeleton({ label }: { label: string }) {
  return (
    <div className="skeleton-content message-list-skeleton" role="status" aria-label={label} aria-busy="true">
      <span className="skeleton-line skeleton-title" aria-hidden="true" />
      <span className="skeleton-line" aria-hidden="true" />
      <span className="skeleton-line skeleton-short" aria-hidden="true" />
      <span className="skeleton-line skeleton-title" aria-hidden="true" />
      <span className="skeleton-line" aria-hidden="true" />
    </div>
  );
}
