type SkeletonProps = { problem?: string; rows?: number; isTall?: boolean };

/** Rows in the shape of what is being read. When it cannot be read, the reason takes their place. */
export function Skeleton({ problem, rows = 1, isTall = false }: SkeletonProps) {
  if (problem) {
    return <p className="line line-empty">{problem}</p>;
  }
  return Array.from({ length: rows }, (_, at) => (
    <div key={at} className="line skeleton" data-tall={isTall} aria-hidden="true">
      <span className="line-text">
        <i />
        {isTall && <i />}
      </span>
      <i />
    </div>
  ));
}

/** Links in the shape of the ones in the sidebar. */
export function SkeletonLinks({ count }: { count: number }) {
  return Array.from({ length: count }, (_, at) => (
    <div key={at} className="sidebar-link skeleton" aria-hidden="true">
      <i className="sidebar-icon" />
      <i className="sidebar-name" />
    </div>
  ));
}
