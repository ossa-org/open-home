import type { ReactNode } from "react";

type FileButtonProps = { className?: string; accept: string; disabled?: boolean; onFile: (file: File) => void; children: ReactNode };

/** A button that asks for a file. */
export function FileButton({ className = "push", accept, disabled, onFile, children }: FileButtonProps) {
  return (
    <label className={className} data-disabled={disabled}>
      {children}
      <input
        type="file"
        className="file"
        accept={accept}
        disabled={disabled}
        onChange={(event) => {
          const file = event.target.files?.[0];
          event.target.value = "";
          if (file) {
            onFile(file);
          }
        }}
      />
    </label>
  );
}
