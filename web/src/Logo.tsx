export function Logo({ size = 28 }: { size?: number }) {
  return (
    <svg className="logo" width={size} height={size} viewBox="0 0 64 64" aria-hidden="true">
      <path d="M11.5 29.5 32 11l20.5 18.5M16.5 26v25.5h31V26" />
      <circle cx="32" cy="36.5" r="6.5" />
    </svg>
  );
}
