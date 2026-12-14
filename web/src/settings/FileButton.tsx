import type { ReactNode } from "react";
import { push } from "../styles";

type FileButtonProps = { className?: string; accept: string; disabled?: boolean; onFile: (file: File) => void; children: ReactNode };

/** A button that asks for a file. */
export function FileButton({ className = push(), accept, disabled, onFile, children }: FileButtonProps) {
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

/** A button that asks for the package of a plugin. */
export function PackageButton(props: Pick<FileButtonProps, "disabled" | "onFile" | "children">) {
  return <FileButton className="line line-action" accept=".gz,.tgz,application/gzip" {...props} />;
}
